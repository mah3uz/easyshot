use super::windows::{FolderPicker, Wiring};
use es_app::toast::{IconName, Toast, show_toast};
use es_backend::{Backend, Caps};
use es_desktop::{FilePicker, OpenFilter, OpenRequest, SaveRequest};
use es_editor::session::io::{ChooseRequest, ExportChooser};
use es_shell::home::OpenPicker;
use es_store::naming::{exists, unique_path};
use gpui::{App, PathPromptOptions, Task};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// Asks the desktop's file chooser portal where to export; without one, the save folder.
pub struct PortalChooser(pub Arc<Backend>);

impl ExportChooser for PortalChooser {
    fn choose(
        &self,
        request: ChooseRequest,
        cx: &mut App,
    ) -> Task<Result<Option<PathBuf>, String>> {
        choose_with(self.0.files().as_deref(), request, cx)
    }
}

fn choose_with(
    files: Option<&dyn FilePicker>,
    request: ChooseRequest,
    cx: &mut App,
) -> Task<Result<Option<PathBuf>, String>> {
    let Some(files) = files else {
        let path = unique_path(&request.suggested_name, &request.folder, "-", exists);
        show_toast(
            Toast::new("toast-exported-without-chooser", IconName::Info)
                .arg("path", path.display().to_string()),
            cx,
        );
        return Task::ready(Ok(Some(path)));
    };
    let asked = files.save(SaveRequest {
        title: request.title,
        suggested_name: request.suggested_name,
        dir: Some(request.folder),
    });
    cx.background_executor()
        .spawn(async move { asked.await.map_err(|e| e.to_string()) })
}

/// Test mode never opens a real dialog.
pub struct Declining;

impl ExportChooser for Declining {
    fn choose(&self, _: ChooseRequest, _: &mut App) -> Task<Result<Option<PathBuf>, String>> {
        Task::ready(Ok(None))
    }
}

impl es_editor::inspector::background::WallpaperChooser for Declining {
    fn choose(&self, _: &mut App) -> Task<Option<PathBuf>> {
        Task::ready(None)
    }
}

pub fn folder_picker() -> FolderPicker {
    Rc::new(|cx| {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(es_app::strings::loader().get("picker-folder-title").into()),
        });
        cx.spawn(async move |_| match picked.await {
            Ok(Ok(Some(mut dirs))) => dirs.pop(),
            _ => None,
        })
    })
}

/// The first three are the pictures and the GIF, which the Studio does not open.
const OPEN_MIME_TYPES: [&str; 7] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "video/mp4",
    "video/webm",
    "video/x-matroska",
    "video/quicktime",
];

pub fn install(w: &Wiring, backend: &Arc<Backend>) {
    let picker =
        |title, filter, mime_types| open_picker(backend.clone(), title, filter, mime_types);
    w.set_open_picker(picker(
        "picker-open-title",
        "picker-open-filter",
        &OPEN_MIME_TYPES,
    ));
    #[cfg(feature = "studio")]
    w.studios.picker.replace(Some(picker(
        "picker-video-title",
        "picker-video-filter",
        &OPEN_MIME_TYPES[3..],
    )));
}

fn open_picker(
    backend: Arc<Backend>,
    title: &'static str,
    filter: &'static str,
    mime_types: &'static [&'static str],
) -> OpenPicker {
    Rc::new(move |cx| {
        let strings = es_app::strings::loader();
        let Some(files) = backend.files() else {
            return Task::ready(None);
        };
        let asked = files.open(OpenRequest {
            title: strings.get(title),
            multiple: false,
            dir: None,
            filter: Some(OpenFilter {
                label: strings.get(filter),
                mime_types: mime_types.iter().map(|m| (*m).to_owned()).collect(),
            }),
        });
        cx.background_executor()
            .spawn(async move { asked.await.ok()?.into_iter().next() })
    })
}

/// Home offers Open… only while a file chooser is there to ask.
pub fn for_home(w: &Wiring) -> Option<OpenPicker> {
    offered(w, &w.open_picker)
}

pub fn offered(w: &Wiring, picker: &RefCell<Option<OpenPicker>>) -> Option<OpenPicker> {
    let picker = picker.borrow().clone()?;
    (w.caps)().contains(Caps::FILE_PICKER).then_some(picker)
}

pub fn declining_folder_picker() -> FolderPicker {
    Rc::new(|_| Task::ready(None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_app::toast::{MemorySink, install_toasts};
    use es_store::ExportFormat;
    use futures::future::BoxFuture;
    use gpui::TestAppContext;
    use std::path::Path;

    struct Chosen(PathBuf);

    impl FilePicker for Chosen {
        fn save(&self, _: SaveRequest) -> BoxFuture<'static, es_desktop::Result<Option<PathBuf>>> {
            let path = self.0.clone();
            Box::pin(async move { Ok(Some(path)) })
        }
        fn open(&self, _: OpenRequest) -> BoxFuture<'static, es_desktop::Result<Vec<PathBuf>>> {
            Box::pin(async { Ok(Vec::new()) })
        }
    }

    fn request(folder: &Path) -> ChooseRequest {
        ChooseRequest {
            title: "Export".into(),
            folder: folder.to_path_buf(),
            suggested_name: "shot.png".into(),
            format: ExportFormat::Png,
        }
    }

    fn choose(
        files: Option<&dyn FilePicker>,
        folder: &Path,
        cx: &mut TestAppContext,
    ) -> Result<Option<PathBuf>, String> {
        let task = cx.update(|cx| choose_with(files, request(folder), cx));
        cx.foreground_executor().block_test(task)
    }

    #[gpui::test]
    fn without_a_file_chooser_export_goes_to_the_save_folder(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            choose(None, dir.path(), cx),
            Ok(Some(dir.path().join("shot.png")))
        );
        std::fs::write(dir.path().join("shot.png"), b"x").unwrap();
        assert_eq!(
            choose(None, dir.path(), cx),
            Ok(Some(dir.path().join("shot-1.png")))
        );
    }

    fn toasts(cx: &mut TestAppContext) -> Arc<MemorySink> {
        let sink = MemorySink::new();
        let notifier = Arc::new(es_desktop::RecordingNotifier::new(false));
        cx.update(|cx| install_toasts(sink.clone(), notifier, cx));
        sink
    }

    #[gpui::test]
    fn an_export_with_no_chooser_to_ask_says_where_the_file_went(cx: &mut TestAppContext) {
        let sink = toasts(cx);
        let dir = tempfile::tempdir().unwrap();
        choose(None, dir.path(), cx).unwrap();
        let shown = sink.shown();
        assert_eq!(shown.len(), 1);
        let message = shown[0].message.clone().unwrap_or_default();
        let path = dir.path().join("shot.png").display().to_string();
        assert!(message.contains(&path), "{message}");
    }

    #[gpui::test]
    fn with_a_file_chooser_its_answer_is_used(cx: &mut TestAppContext) {
        let sink = toasts(cx);
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = PathBuf::from("/elsewhere/out.png");
        let picker = Chosen(elsewhere.clone());
        assert_eq!(choose(Some(&picker), dir.path(), cx), Ok(Some(elsewhere)));
        assert!(sink.shown().is_empty(), "the chooser already told the user");
    }
}
