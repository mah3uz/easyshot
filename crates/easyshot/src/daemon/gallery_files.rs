use super::windows::Wiring;
use es_app::history::Bin;
use es_app::platform_ui::ClipboardSink;
use es_app::toast::{IconName, Toast};
use es_model::platform::ClipItem;
use es_protocol::Route;
use es_shell::gallery::{Gallery, GalleryEvent};
use gpui::{App, Entity, Task};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

pub fn bin() -> Bin {
    Arc::new(|file| es_desktop::move_to_trash(file).map_err(|e| e.to_string()))
}

type Say = Rc<dyn Fn(Toast, &mut App)>;

fn say_in(gallery: &Entity<Gallery>) -> Say {
    let gallery = gallery.downgrade();
    Rc::new(move |toast, cx| Gallery::tell(&gallery, toast, cx))
}

pub fn on_event(w: &Rc<Wiring>, gallery: &Entity<Gallery>, event: &GalleryEvent, cx: &mut App) {
    match event {
        GalleryEvent::Open(file) if es_store::media::is_video(file) => {
            w.dispatch(Route::Open(file.clone()), cx)
        }
        GalleryEvent::Open(file) => cx.open_with_system(file),
        GalleryEvent::Edit(file) => {
            if let Err(e) = w.open_editor_for(file, cx) {
                tracing::warn!(error = %e, "edit from the gallery");
            }
        }
        #[cfg(feature = "studio")]
        GalleryEvent::OpenStudio(video) => super::windows::studio::open(video, cx),
        #[cfg(not(feature = "studio"))]
        GalleryEvent::OpenStudio(_) => {
            super::coming_soon::coming_soon(super::coming_soon::Feature::VideoStudio, cx)
        }
        GalleryEvent::OpenUrl(url) => cx.open_url(url),
        GalleryEvent::CopyFiles(files) => copy(w, gallery, files, cx),
        GalleryEvent::SaveCopies(files) => save_copies(w, gallery, files, cx),
    }
}

fn copy(w: &Wiring, gallery: &Entity<Gallery>, files: &[PathBuf], cx: &mut App) {
    copy_to(w.clipboard.clone(), files.to_vec(), say_in(gallery), cx);
}

fn save_copies(w: &Wiring, gallery: &Entity<Gallery>, files: &[(PathBuf, String)], cx: &mut App) {
    save_to((w.folder)(cx), files.to_vec(), say_in(gallery), cx);
}

fn copy_to(clipboard: Rc<dyn ClipboardSink>, files: Vec<PathBuf>, say: Say, cx: &mut App) {
    if files.is_empty() {
        return;
    }
    let image = match files.as_slice() {
        [file]
            if file
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png")) =>
        {
            Some(file.clone())
        }
        _ => None,
    };
    cx.spawn(async move |cx| {
        let count = files.len();
        let mut items = vec![
            ClipItem::UriList(files.clone()),
            ClipItem::GnomeCopiedFiles(files),
        ];
        if let Some(file) = image {
            let read = cx
                .background_executor()
                .spawn(async move { std::fs::read(file) });
            match read.await {
                Ok(png) => items.insert(0, ClipItem::Png(png.into())),
                Err(e) => {
                    tracing::warn!(error = %e, "copy from the gallery");
                    cx.update(|cx| say(Toast::error("toast-copy-failed"), cx));
                    return;
                }
            }
        }
        let copied = cx.update(|cx| clipboard.copy(items, cx)).await;
        cx.update(|cx| match copied {
            Ok(()) if count == 1 => say(Toast::new("toast-copied", IconName::Copy), cx),
            Ok(()) => say(
                Toast::new("toast-copied-files", IconName::Copy).arg("count", count.to_string()),
                cx,
            ),
            Err(e) => {
                tracing::warn!(error = %e, "copy from the gallery");
                say(Toast::error("toast-copy-failed"), cx);
            }
        });
    })
    .detach();
}

fn save_to(picked: Task<Option<PathBuf>>, files: Vec<(PathBuf, String)>, say: Say, cx: &mut App) {
    if files.is_empty() {
        return;
    }
    cx.spawn(async move |cx| {
        let Some(dir) = picked.await else {
            return;
        };
        let total = files.len();
        let failed = cx
            .background_executor()
            .spawn(async move {
                files
                    .iter()
                    .filter(|(file, name)| {
                        es_store::copy::copy_new(file, &dir, name)
                            .inspect_err(|e| tracing::warn!(error = %e, "copy not saved"))
                            .is_err()
                    })
                    .count()
            })
            .await;
        let toast = match (failed, total) {
            (0, 1) => Toast::new("toast-file-saved", IconName::Check),
            (0, _) => {
                Toast::new("toast-files-saved", IconName::Check).arg("count", total.to_string())
            }
            (1, _) => Toast::error("toast-file-save-failed"),
            _ => Toast::error("toast-files-save-failed").arg("count", failed.to_string()),
        };
        cx.update(|cx| say(toast, cx));
    })
    .detach();
}

#[cfg(test)]
#[path = "gallery_files_tests.rs"]
mod tests;
