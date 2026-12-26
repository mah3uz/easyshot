use super::*;
use es_app::toast::{MemorySink, install_toasts, show_toast};
use gpui::TestAppContext;
use std::cell::RefCell;
use std::fs;
use std::path::Path;

fn toasts(cx: &mut TestAppContext) -> Arc<MemorySink> {
    let sink = MemorySink::new();
    let notifier = Arc::new(es_desktop::RecordingNotifier::new(false));
    cx.update(|cx| install_toasts(sink.clone(), notifier, cx));
    sink
}

fn titles(sink: &MemorySink) -> Vec<String> {
    sink.shown().into_iter().map(|t| t.title).collect()
}

fn save(picked: Option<&Path>, files: Vec<(PathBuf, String)>, cx: &mut TestAppContext) {
    let picked = Task::ready(picked.map(Path::to_path_buf));
    cx.update(|cx| save_to(picked, files, Rc::new(show_toast), cx));
    cx.run_until_parked();
}

fn source(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let file = dir.join(name);
    fs::write(&file, bytes).expect("source file");
    file
}

#[gpui::test]
fn two_items_with_the_same_name_both_survive(cx: &mut TestAppContext) {
    let sink = toasts(cx);
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let files = vec![
        (source(from.path(), "a", b"first"), "shot.png".to_owned()),
        (source(from.path(), "b", b"second"), "shot.png".to_owned()),
    ];
    save(Some(to.path()), files, cx);
    assert_eq!(fs::read(to.path().join("shot.png")).unwrap(), b"first");
    assert_eq!(fs::read(to.path().join("shot-1.png")).unwrap(), b"second");
    assert_eq!(titles(&sink), ["Saved 2 files"]);
}

#[gpui::test]
fn one_missing_source_does_not_stop_the_others(cx: &mut TestAppContext) {
    let sink = toasts(cx);
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let files = vec![
        (from.path().join("gone"), "gone.png".to_owned()),
        (source(from.path(), "b", b"here"), "here.png".to_owned()),
    ];
    save(Some(to.path()), files, cx);
    assert_eq!(fs::read(to.path().join("here.png")).unwrap(), b"here");
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 1);
    assert_eq!(titles(&sink), ["Couldn’t save 1 file"]);
}

#[gpui::test]
fn cancelling_the_folder_choice_writes_and_says_nothing(cx: &mut TestAppContext) {
    let sink = toasts(cx);
    let from = tempfile::tempdir().unwrap();
    let files = vec![(source(from.path(), "a", b"x"), "shot.png".to_owned())];
    save(None, files, cx);
    assert_eq!(fs::read_dir(from.path()).unwrap().count(), 1);
    assert!(sink.shown().is_empty());
}

#[derive(Default)]
struct Clipboard(RefCell<Vec<Vec<ClipItem>>>);

impl ClipboardSink for Clipboard {
    fn copy(&self, items: Vec<ClipItem>, _: &mut App) -> Task<es_app::errors::Result<()>> {
        self.0.borrow_mut().push(items);
        Task::ready(Ok(()))
    }
}

#[gpui::test]
fn only_a_single_png_is_also_offered_as_an_image(cx: &mut TestAppContext) {
    toasts(cx);
    let dir = tempfile::tempdir().unwrap();
    let png = source(dir.path(), "a.png", b"png");
    let clipboard = Rc::new(Clipboard::default());
    for files in [vec![png.clone()], vec![png.clone(), png.clone()]] {
        cx.update(|cx| copy_to(clipboard.clone(), files, Rc::new(show_toast), cx));
        cx.run_until_parked();
    }
    let copies = clipboard.0.borrow();
    let images: Vec<bool> = copies
        .iter()
        .map(|items| items.iter().any(|i| matches!(i, ClipItem::Png(_))))
        .collect();
    assert_eq!(images, [true, false]);
    assert!(copies[1].contains(&ClipItem::UriList(vec![png.clone(), png])));
}
