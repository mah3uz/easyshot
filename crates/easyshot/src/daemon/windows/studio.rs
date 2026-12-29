use super::{Wiring, canonical, opened};
use es_app::errors::{Error, Result};
use es_app::toast::{Toast, show_toast};
use es_app::windows::{WindowHandle, WindowKey, WindowKind};
use es_engine::player::Output;
use es_model::platform::ClipItem;
use es_shell::gallery::Gallery;
use es_shell::home::OpenPicker;
use es_shell::studio_start::StudioStart;
use es_studio_ui::window::MIN_SIZE;
use es_studio_ui::{FrameEvent, Frames, State, StudioWindow};
use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Entity, Global, Task, WeakEntity,
    WindowBounds, WindowDecorations, WindowOptions, point, px, size,
};
use gpui_component::{Root, TitleBar};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;

#[derive(Default)]
pub(in crate::daemon) struct Studios {
    open: RefCell<Vec<Studio>>,
    opening: RefCell<HashSet<PathBuf>>,
    pub(in crate::daemon) picker: RefCell<Option<OpenPicker>>,
    pub(super) start: RefCell<Option<WeakEntity<StudioStart>>>,
}

impl Studios {
    pub(in crate::daemon) fn open_windows(&self) -> Vec<Studio> {
        let mut open = self.open.borrow_mut();
        open.retain(|s| s.view.upgrade().is_some());
        open.clone()
    }

    fn is_open(&self, project: &Path, cx: &App) -> bool {
        let project = canonical(project);
        let opening = self.opening.borrow();
        let mut opening = opening.iter().map(|video| canonical(video));
        let views = self.open.borrow();
        let mut views = views.iter().filter_map(|s| s.view.upgrade());
        opening.any(|video| video.starts_with(&project))
            || views.any(|v| canonical(v.read(cx).session().read(cx).dir()) == project)
    }

    fn say_made_from(&self, dir: &Path, cx: &mut App) {
        for view in self.open_windows().iter().filter_map(|s| s.view.upgrade()) {
            if view.read(cx).session().read(cx).dir() == dir {
                view.update(cx, |view, cx| view.opened_by_export(cx));
            }
        }
    }

    #[cfg(test)]
    pub(in crate::daemon) fn start(&self) -> Option<Entity<StudioStart>> {
        self.start.borrow().as_ref()?.upgrade()
    }

    #[cfg(test)]
    pub(in crate::daemon) fn views(&self) -> Vec<Entity<StudioWindow>> {
        let open = self.open_windows();
        open.iter().filter_map(|s| s.view.upgrade()).collect()
    }
}

#[derive(Clone)]
pub(in crate::daemon) struct Studio {
    window: AnyWindowHandle,
    view: WeakEntity<StudioWindow>,
}

impl WindowHandle for Studio {
    fn is_open(&self, cx: &App) -> bool {
        self.window.is_open(cx)
    }
    fn focus(&self, cx: &mut App) {
        self.window.focus(cx)
    }
    // Never removes the window itself: that would drop unsaved edits and a running player.
    fn close(&self, cx: &mut App) {
        let _ = self.window.update(cx, |_, window, cx| {
            self.view.update(cx, |v, cx| v.close(window, cx))
        });
    }
}

pub(in crate::daemon) struct OpenProject {
    pub dir: PathBuf,
    pub view: WeakEntity<StudioWindow>,
    pub is_ready: bool,
}

pub(in crate::daemon) fn open_projects(cx: &App) -> Vec<OpenProject> {
    let wiring = cx.try_global::<Installed>().and_then(|i| i.0.upgrade());
    let open = wiring.map(|w| w.studios.open_windows()).unwrap_or_default();
    let of = |studio: Studio| {
        let view = studio.view.upgrade()?;
        let session = view.read(cx).session().read(cx);
        Some(OpenProject {
            dir: session.dir().to_path_buf(),
            view: studio.view,
            is_ready: *session.state() == State::Ready,
        })
    };
    open.into_iter().filter_map(of).collect()
}

struct Installed(Weak<Wiring>);

impl Global for Installed {}

pub(super) fn install(w: &Rc<Wiring>, cx: &mut App) {
    cx.set_global(Installed(Rc::downgrade(w)));
    let w = w.clone();
    let start = w.clone();
    w.windows.register(
        WindowKind::StudioStart,
        Rc::new(move |_, cx| super::studio_start::open(&start, cx)),
    );
    w.windows.clone().register(
        WindowKind::Studio,
        Rc::new(move |key, cx| open_window(&w, key, cx)),
    );
}

pub(super) fn connect(w: &Rc<Wiring>, gallery: &Entity<Gallery>, cx: &mut App) {
    let w = Rc::downgrade(w);
    let is_open =
        move |project: &Path, cx: &App| w.upgrade().is_some_and(|w| w.studios.is_open(project, cx));
    gallery.update(cx, |g, cx| g.connect_studio(Rc::new(is_open), cx));
}

pub(in crate::daemon) fn open(video: &Path, cx: &mut App) {
    opening(video, cx).detach();
}

/// Whether this call opened it; a failure has been told to the user.
pub(super) fn opening(video: &Path, cx: &mut App) -> Task<bool> {
    let Some(w) = cx.try_global::<Installed>().and_then(|i| i.0.upgrade()) else {
        tracing::warn!("the Studio is not installed");
        return Task::ready(false);
    };
    let video = video.to_owned();
    // An import takes a moment; a second press must not make a second project.
    if !w.studios.opening.borrow_mut().insert(video.clone()) {
        return Task::ready(false);
    }
    let recordings = w.paths.recordings_dir();
    let found = cx.background_executor().spawn({
        let video = video.clone();
        async move { es_project::project_for(&recordings, &video) }
    });
    cx.spawn(async move |cx| {
        let found = found.await;
        cx.update(|cx| {
            w.studios.opening.borrow_mut().remove(&video);
            if found.is_ok() {
                w.history.update(cx, |h, cx| h.videos_changed(cx));
            }
            let opened = found.map_err(|e| e.to_string()).and_then(|found| {
                w.windows
                    .open(WindowKind::Studio, WindowKey::Path(found.dir.clone()), cx)
                    .map_err(|e| e.to_string())?;
                if found.made_it {
                    w.studios.say_made_from(&found.dir, cx);
                }
                Ok(())
            });
            if let Err(error) = &opened {
                tracing::warn!(%error, video = %video.display(), "open in the Studio");
                say_failed(cx);
            }
            opened.is_ok()
        })
    })
}

pub(super) fn say_failed(cx: &mut App) {
    show_toast(Toast::error("toast-studio-failed"), cx);
}

fn open_window(w: &Rc<Wiring>, key: &WindowKey, cx: &mut App) -> Result<Rc<dyn WindowHandle>> {
    let WindowKey::Path(dir) = key else {
        return Err(Error::Unsupported);
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(1440.), px(900.)),
        ))),
        window_min_size: Some(MIN_SIZE),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some(es_protocol::STUDIO_APP_ID.into()),
        ..TitleBar::window_options()
    };
    let output = if cfg!(test) || crate::daemon::test_mode_requested() {
        Output::Silent
    } else {
        Output::Speakers
    };
    let (dir, paths) = (dir.clone(), w.paths.clone());
    let slot = Rc::new(RefCell::new(None::<Entity<StudioWindow>>));
    let kept = slot.clone();
    let window = opened(cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| StudioWindow::open(dir, paths, output, window, cx));
        *kept.borrow_mut() = Some(view.clone());
        cx.new(|cx| Root::new(view, window, cx))
    }))?;
    let Some(view) = slot.borrow_mut().take() else {
        return Err(Error::Internal("the Studio window has no view".into()));
    };
    take_frames(w, &view.read(cx).frames().clone(), cx);
    crate::daemon::share::studio(&view.read(cx).export().clone(), cx);
    let studio = Studio {
        window: window.into(),
        view: view.downgrade(),
    };
    w.studios.open_windows();
    w.studios.open.borrow_mut().push(studio.clone());
    Ok(Rc::new(studio))
}

fn take_frames(w: &Rc<Wiring>, frames: &Entity<Frames>, cx: &mut App) {
    let w = Rc::downgrade(w);
    cx.subscribe(frames, move |frames, event: &FrameEvent, cx| {
        let Some(w) = w.upgrade() else { return };
        match event {
            FrameEvent::Copy(png) => copy_frame(&w, frames.downgrade(), png.clone(), cx),
            FrameEvent::Edit { name, png } => {
                edit_frame(w, frames.downgrade(), name.clone(), png.clone(), cx)
            }
        }
    })
    .detach();
}

fn copy_frame(w: &Wiring, frames: WeakEntity<Frames>, png: Arc<[u8]>, cx: &mut App) {
    let copied = w.clipboard.copy(vec![ClipItem::Png(png)], cx);
    cx.spawn(async move |cx| {
        let copied = copied.await;
        if let Err(error) = &copied {
            tracing::warn!(%error, "copy a frame");
        }
        let _ = frames.update(cx, |f, cx| f.copied(copied.is_ok(), cx));
    })
    .detach();
}

/// Kept in the library as a capture is, then opened in the image editor.
fn edit_frame(
    w: Rc<Wiring>,
    frames: WeakEntity<Frames>,
    name: String,
    png: Arc<[u8]>,
    cx: &mut App,
) {
    let paths = w.paths.clone();
    let kept = cx.background_executor().spawn(async move {
        let file = es_store::commit_new(&paths, &name, &png, None).map_err(|e| e.to_string())?;
        es_store::library::entry_for_file(&file)
            .ok_or_else(|| format!("unreadable capture {}", file.display()))
    });
    cx.spawn(async move |cx| {
        let kept = kept.await;
        cx.update(|cx| {
            let opened = kept.and_then(|entry| {
                let file = entry.file.clone();
                if let Err(error) = w.history.update(cx, |h, cx| h.add(entry, cx)) {
                    tracing::warn!(%error, "history");
                }
                w.open_editor_for(&file, cx).map_err(|e| e.to_string())
            });
            if let Err(error) = opened {
                tracing::warn!(%error, "open a frame in the editor");
                let _ = frames.update(cx, |f, cx| f.not_opened(cx));
            }
        });
    })
    .detach();
}

/// False as soon as one stays open; those already asked are removed, their players having stopped.
pub(in crate::daemon) async fn close_all(studios: Vec<Studio>, cx: &mut AsyncApp) -> bool {
    for studio in studios {
        let Ok(closing) = studio.view.update(cx, |v, cx| v.request_close(cx)) else {
            continue;
        };
        if !closing.await {
            return false;
        }
        let _ = studio
            .window
            .update(cx, |_, window, _| window.remove_window());
    }
    true
}
