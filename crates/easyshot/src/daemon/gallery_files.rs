use super::windows::Wiring;
use es_app::history::Bin;
use es_app::platform_ui::ClipboardSink;
use es_app::toast::{IconName, Toast, show_toast};
use es_model::platform::ClipItem;
use gpui::{App, Task};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// Where captures over the history limit go.
pub fn bin() -> Bin {
    Arc::new(|file| es_desktop::move_to_trash(file).map_err(|e| e.to_string()))
}

pub fn copy(w: &Wiring, files: &[PathBuf], cx: &mut App) {
    copy_to(w.clipboard.clone(), files.to_vec(), cx);
}

pub fn save_copies(w: &Wiring, files: &[(PathBuf, String)], cx: &mut App) {
    save_to((w.folder)(cx), files.to_vec(), cx);
}

fn copy_to(clipboard: Rc<dyn ClipboardSink>, files: Vec<PathBuf>, cx: &mut App) {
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
                    cx.update(|cx| show_toast(Toast::error("toast-copy-failed"), cx));
                    return;
                }
            }
        }
        let copied = cx.update(|cx| clipboard.copy(items, cx)).await;
        cx.update(|cx| match copied {
            Ok(()) if count == 1 => show_toast(Toast::new("toast-copied", IconName::Copy), cx),
            Ok(()) => show_toast(
                Toast::new("toast-copied-files", IconName::Copy).arg("count", count.to_string()),
                cx,
            ),
            Err(e) => {
                tracing::warn!(error = %e, "copy from the gallery");
                show_toast(Toast::error("toast-copy-failed"), cx);
            }
        });
    })
    .detach();
}

fn save_to(picked: Task<Option<PathBuf>>, files: Vec<(PathBuf, String)>, cx: &mut App) {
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
        cx.update(|cx| show_toast(toast, cx));
    })
    .detach();
}

#[cfg(test)]
#[path = "gallery_files_tests.rs"]
mod tests;
