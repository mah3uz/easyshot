use crate::keys::{Command, Run};
use crate::playback::Playback;
use crate::strings::fl;
use crate::window::clock;
use crate::{StudioEvent, StudioSession};
use es_engine::still::{Error, Picture, Still};
use es_model::studio::{EditDocument, ExportSize, Source, SourceTime, Ticks, UnitRect};
use es_studio::ops::{Batch, CoverSet, Moment};
use es_studio::{TimeMap, frame_size};
use es_ui::components::{IconButton, Menu, MenuEntry, OpenMenu};
use es_ui::icons::IconName;
use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement,
    Pixels, Point, Render, SharedString, Styled, Subscription, Task, Window, div, px,
};
use image::ImageEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const SAID_FOR: Duration = Duration::from_secs(4);

/// What the window cannot do itself with a frame's picture.
#[derive(Debug, Clone)]
pub enum FrameEvent {
    Copy(Arc<[u8]>),
    Edit { name: String, png: Arc<[u8]> },
}

#[derive(Debug, Clone, Copy)]
enum Wanted {
    Copy,
    Edit,
}

struct Request {
    wanted: Wanted,
    frame: i64,
    doc: Arc<EditDocument>,
}

pub struct Frames {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    keys_from: FocusHandle,
    /// Good only for the document it was made from.
    kept: Option<(Arc<EditDocument>, Still)>,
    drawing: Option<Task<()>>,
    waiting: Option<Request>,
    cancel: Arc<AtomicBool>,
    said: Option<SharedString>,
    fading: Option<Task<()>>,
    menu: Option<OpenMenu>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<FrameEvent> for Frames {}

impl Drop for Frames {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Frames {
    pub(crate) fn new(
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        keys_from: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| {
                if let StudioEvent::DocumentChanged(_) = event {
                    let old = this.kept.take();
                    drop_apart(old, cx);
                }
            }),
            cx.on_release(|this: &mut Self, cx| drop_apart(this.kept.take(), cx)),
        ];
        Frames {
            session,
            playback,
            keys_from,
            kept: None,
            drawing: None,
            waiting: None,
            cancel: Arc::default(),
            said: None,
            fading: None,
            menu: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn said(&self) -> Option<&SharedString> {
        self.said.as_ref()
    }

    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) {
        self.request(Wanted::Copy, cx);
    }

    pub fn open_in_editor(&mut self, cx: &mut Context<Self>) {
        self.request(Wanted::Edit, cx);
    }

    pub fn copied(&mut self, ok: bool, cx: &mut Context<Self>) {
        let words = if ok {
            fl!("studio-frame-copied")
        } else {
            fl!("studio-frame-not-copied")
        };
        self.say(words, ok, cx);
    }

    pub fn not_opened(&mut self, cx: &mut Context<Self>) {
        self.say(fl!("studio-frame-not-opened"), false, cx);
    }

    pub(crate) fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        self.waiting = None;
        self.drawing = None;
    }

    fn say(&mut self, words: String, passes: bool, cx: &mut Context<Self>) {
        self.said = Some(words.into());
        self.fading = passes.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAID_FOR).await;
                let _ = this.update(cx, |this, cx| {
                    this.said = None;
                    cx.notify();
                });
            })
        });
        cx.notify();
    }

    fn request(&mut self, wanted: Wanted, cx: &mut Context<Self>) {
        let playback = self.playback.read(cx);
        let document = self.session.read(cx).document();
        let Some(doc) = document.filter(|_| playback.has_video()).cloned() else {
            return;
        };
        self.waiting = Some(Request {
            wanted,
            frame: playback.frame(),
            doc,
        });
        self.said = None;
        self.fading = None;
        cx.notify();
        self.draw_next(cx);
    }

    fn draw_next(&mut self, cx: &mut Context<Self>) {
        if self.drawing.is_some() {
            return;
        }
        let Some(Request { wanted, frame, doc }) = self.waiting.take() else {
            return;
        };
        let still = match self.kept.take() {
            Some((of, still)) if Arc::ptr_eq(&of, &doc) => Some(still),
            old => {
                drop_apart(old, cx);
                None
            }
        };
        let folder = self.session.read(cx).dir().to_path_buf();
        let cancel = self.cancel.clone();
        let of = doc.clone();
        let work = cx.background_spawn(async move { draw(still, &of, &folder, frame, &cancel) });
        self.drawing = Some(cx.spawn(async move |this, cx| {
            let (still, made) = work.await;
            let _ = this.update(cx, |this, cx| {
                this.drawing = None;
                let current = this.session.read(cx).document();
                if current.is_some_and(|now| Arc::ptr_eq(now, &doc)) {
                    this.kept = Some((doc.clone(), still));
                } else {
                    drop_apart(Some((doc.clone(), still)), cx);
                }
                this.drawn(wanted, frame, &doc, made, cx);
                this.draw_next(cx);
            });
        }));
    }

    fn drawn(
        &mut self,
        wanted: Wanted,
        frame: i64,
        doc: &EditDocument,
        made: Result<Vec<u8>, Error>,
        cx: &mut Context<Self>,
    ) {
        let png: Arc<[u8]> = match made {
            Ok(png) => png.into(),
            Err(Error::Cancelled) => return,
            Err(error) => {
                tracing::warn!(%error, "no picture of the frame");
                return self.say(sentence(&error), false, cx);
            }
        };
        match wanted {
            Wanted::Copy => cx.emit(FrameEvent::Copy(png)),
            Wanted::Edit => {
                let at = clock(doc.fps.frame_start(frame)).replace(':', ".");
                let name = format!("{} {at}.png", self.session.read(cx).name());
                cx.emit(FrameEvent::Edit { name, png });
            }
        }
    }

    fn moment(&self, cx: &gpui::App) -> Option<SourceTime> {
        let doc = self.session.read(cx).document()?;
        let playback = self.playback.read(cx);
        let (_, moment) = TimeMap::new(doc).source_at(playback.frame())?;
        Some(SourceTime {
            at: on_the_grid(doc, moment.at),
            ..moment
        })
    }

    pub fn on_cover(&self, cx: &gpui::App) -> bool {
        let cover = self.session.read(cx).document().and_then(|d| d.cover_frame);
        cover.is_some() && cover == self.moment(cx)
    }

    /// `None` with no cover, and when its part of the video is cut away.
    fn cover_at(&self, cx: &gpui::App) -> Option<i64> {
        let doc = self.session.read(cx).document()?;
        TimeMap::new(doc).frames_of(doc.cover_frame?).next()
    }

    pub fn use_as_cover(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.moment(cx) else {
            return;
        };
        let time = Some(Moment {
            source: at.source.into(),
            at: at.at,
        });
        self.set_cover(time, fl!("studio-step-cover"), cx);
    }

    pub fn remove_cover(&mut self, cx: &mut Context<Self>) {
        self.set_cover(None, fl!("studio-step-no-cover"), cx);
    }

    fn set_cover(&mut self, time: Option<Moment>, label: String, cx: &mut Context<Self>) {
        let batch = Batch {
            label: Some(label),
            ..Batch::new([CoverSet { time }.into()])
        };
        let applied = self.session.update(cx, |s, cx| s.apply(&batch, cx));
        if let Err(error) = applied {
            self.say(error.to_string(), false, cx);
        }
    }

    pub fn go_to_cover(&mut self, cx: &mut Context<Self>) {
        if let Some(frame) = self.cover_at(cx) {
            self.playback.update(cx, |p, cx| {
                p.pause(cx);
                p.seek(frame, es_engine::player::Seek::Exact, cx);
            });
        }
    }

    pub fn open_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let can_edit = matches!(session.state(), crate::State::Ready);
        let has_cover = session.document().is_some_and(|d| d.cover_frame.is_some());
        let is_shown = self.cover_at(cx).is_some();
        let on_cover = self.on_cover(cx);
        type Act = fn(&mut Frames, &mut Context<Frames>);
        let row = |label: String, act: Act| {
            MenuEntry::new(label).on_click(cx.listener(move |this, _, _, cx| act(this, cx)))
        };
        let copy = row(fl!("studio-frame-copy"), Frames::copy)
            .icon(IconName::Copy)
            .key(Run(Command::CopyFrame));
        let edit = row(fl!("studio-frame-edit"), Frames::open_in_editor).icon(IconName::Pencil);
        let cover = row(fl!("studio-frame-cover"), Frames::use_as_cover)
            .icon(IconName::Image)
            .disabled(!can_edit || on_cover);
        let go = row(fl!("studio-frame-go-to-cover"), Frames::go_to_cover)
            .icon(IconName::SkipForward)
            .disabled(!is_shown);
        let remove = MenuEntry::removing(fl!("studio-frame-remove-cover"))
            .disabled(!can_edit || !has_cover)
            .on_click(cx.listener(|this, _, _, cx| this.remove_cover(cx)));
        let menu = Menu::new()
            .items([copy, edit])
            .separator()
            .items([cover, go, remove]);
        let back = self.keys_from.clone();
        let closed = |this: &mut Self| this.menu = None;
        self.menu = Some(OpenMenu::new(menu, at, back, closed, window, cx));
    }
}

impl Render for Frames {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let button = IconButton::new("frame-menu", IconName::Image, fl!("studio-frame-menu"))
            .size(px(28.), px(16.))
            .disabled(!self.playback.read(cx).has_video())
            .on_click(move |event: &ClickEvent, window, cx| {
                let at = event.position();
                this.update(cx, |this, cx| this.open_menu(at, window, cx));
            });
        let menu = self.menu.as_ref().map(OpenMenu::element);
        div().flex_none().child(button).children(menu)
    }
}

/// The source's time at or before `at` that an edit would keep, so that the export finds this frame.
fn on_the_grid(doc: &EditDocument, at: Ticks) -> Ticks {
    let frame = doc.fps.nearest_frame(at);
    let after = doc.fps.frame_start(frame).0 > at.0 + 1;
    doc.fps.frame_start(frame - i64::from(after))
}

fn size(doc: &EditDocument) -> (u32, u32) {
    let crop = doc.crop.unwrap_or(UnitRect::FULL);
    let short = |s: &Source| (f64::from(s.width) * crop.w).min(f64::from(s.height) * crop.h);
    let sharpest = doc.sources.iter().map(short).fold(0.0, f64::max);
    let largest = ExportSize::P2160.short_side();
    frame_size(doc, (sharpest.round() as u32).clamp(2, largest))
}

fn draw(
    still: Option<Still>,
    doc: &EditDocument,
    folder: &Path,
    frame: i64,
    cancel: &AtomicBool,
) -> (Still, Result<Vec<u8>, Error>) {
    let mut still = still.unwrap_or_else(|| {
        let records = es_project::records(folder, doc);
        Still::new(doc, &records, folder, size(doc))
    });
    let made = still.draw(frame, cancel).and_then(|made| png(&made));
    (still, made)
}

fn png(picture: &Picture) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            &picture.rgba,
            picture.width,
            picture.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| Error::Io(std::io::Error::other(e)))?;
    Ok(out)
}

fn sentence(error: &Error) -> String {
    let named = |path: &Path| {
        let name = path.file_name().unwrap_or(path.as_os_str());
        name.to_string_lossy().into_owned()
    };
    match error {
        Error::Missing(path) => fl!("studio-file-missing", name = named(path)),
        Error::Source { path, why } => {
            let (name, reason) = (named(path), why.to_string());
            fl!("studio-file-unplayable", name = name, reason = reason)
        }
        error => fl!("studio-frame-failed", reason = error.to_string()),
    }
}

fn drop_apart(still: Option<(Arc<EditDocument>, Still)>, cx: &mut gpui::App) {
    if let Some(still) = still {
        cx.background_executor()
            .spawn(async move { drop(still) })
            .detach();
    }
}
