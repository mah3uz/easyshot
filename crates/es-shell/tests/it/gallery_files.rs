#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::gallery_support::shares::{record, shared_rig};
use crate::gallery_support::*;
use es_app::toast::{MemorySink, Toast, ToastRequest, install_toasts};
use es_desktop::RecordingNotifier;
use es_model::ShareSource;
use es_shell::gallery::{Category, GalleryEvent, MediaKind, Section, SortOrder, Step, ViewMode};
use es_ui::motion::TOAST_IN;
use es_ui::tokens::ThemeMode;
use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point};
use gpui::{point, px};
use gpui_component::WindowExt;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// Sorted by name, so no date headers sit between the rows.
fn small() -> Rig {
    let mut rig = rig_with(20, 2, ThemeMode::Dark, 1080., 740.);
    rig.update(|g, cx| g.set_sort(SortOrder::Name, cx));
    rig.draw();
    rig
}

/// Where a message goes when the gallery cannot show it.
fn desktop(rig: &mut Rig) -> Arc<MemorySink> {
    let sink = MemorySink::new();
    let shown = sink.clone();
    rig.app
        .cx
        .update(|cx| install_toasts(shown, Arc::new(RecordingNotifier::new(true)), cx));
    sink
}

fn toast(rig: &mut Rig) -> Option<ToastRequest> {
    let gallery = rig.gallery.clone();
    rig.app.cx.update(|cx| gallery.read(cx).toast().cloned())
}

fn undo(rig: &mut Rig) {
    let undo = toast(rig).unwrap().undo.unwrap().1;
    rig.app.cx.update(|cx| undo.run(cx));
}

fn events(rig: &mut Rig) -> Rc<RefCell<Vec<GalleryEvent>>> {
    let seen: Rc<RefCell<Vec<GalleryEvent>>> = Rc::default();
    let (sink, gallery) = (seen.clone(), rig.gallery.clone());
    rig.app.cx.update(|cx| {
        cx.subscribe(&gallery, move |_, e: &GalleryEvent, _| {
            sink.borrow_mut().push(e.clone())
        })
        .detach();
    });
    seen
}

fn dialog_open(rig: &mut Rig) -> bool {
    let handle = rig.app.window.into();
    rig.app
        .cx
        .update_window(handle, |_, window, cx| window.has_active_dialog(cx))
        .unwrap()
}

fn picked(rig: &mut Rig) -> Vec<usize> {
    rig.read(|g| {
        let ids = g.selected_ids();
        let shown = g.shown().iter().enumerate();
        shown
            .filter(|(_, i)| ids.contains(&i.id))
            .map(|(at, _)| at)
            .collect()
    })
}

/// The middle of the picture of grid item `i` in the default window.
fn at(i: usize) -> Point<Pixels> {
    let cell = (870. - 48. - 64.) / 5.;
    let (row, column) = ((i / 5) as f32, (i % 5) as f32);
    point(
        px(210. + 24. + column * (cell + 16.) + cell / 2.),
        px(52. + 24. + row * 180. + 58.),
    )
}

fn down(rig: &mut Rig, position: Point<Pixels>, modifiers: Modifiers) {
    rig.mouse(MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count: 1,
        first_mouse: false,
    });
}

fn up(rig: &mut Rig, position: Point<Pixels>, modifiers: Modifiers) {
    rig.mouse(MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count: 1,
    });
}

fn click(rig: &mut Rig, i: usize, modifiers: Modifiers) {
    down(rig, at(i), modifiers);
    up(rig, at(i), modifiers);
}

fn drag(rig: &mut Rig, from: Point<Pixels>, to: Point<Pixels>) {
    down(rig, from, Modifiers::default());
    for position in [from + point(px(6.), px(6.)), to] {
        rig.mouse(MouseMoveEvent {
            position,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        });
    }
}

#[test]
fn click_ctrl_click_and_shift_click_pick_as_in_a_file_manager() {
    let mut rig = small();
    click(&mut rig, 1, Modifiers::default());
    assert_eq!(picked(&mut rig), [1]);
    click(&mut rig, 3, Modifiers::control());
    assert_eq!(picked(&mut rig), [1, 3]);
    click(&mut rig, 5, Modifiers::shift());
    assert_eq!(picked(&mut rig), [3, 4, 5]);
    click(&mut rig, 4, Modifiers::control());
    assert_eq!(picked(&mut rig), [3, 5]);
    click(&mut rig, 0, Modifiers::default());
    assert_eq!(picked(&mut rig), [0]);
}

#[test]
fn a_box_dragged_from_the_margin_picks_what_it_covers_and_a_click_there_clears() {
    let mut rig = small();
    let margin = point(px(216.), px(80.));
    drag(&mut rig, margin, at(6));
    assert_eq!(picked(&mut rig), [0, 1, 5, 6]);
    up(&mut rig, at(6), Modifiers::default());
    assert_eq!(
        picked(&mut rig),
        [0, 1, 5, 6],
        "letting go over an item is not a click on it"
    );
    down(&mut rig, margin, Modifiers::default());
    up(&mut rig, margin, Modifiers::default());
    assert!(picked(&mut rig).is_empty());
    rig.press("right");
    assert_eq!(
        picked(&mut rig),
        [0],
        "the keyboard starts over, so no item keeps its ring"
    );
}

#[test]
fn dragging_a_picture_draws_no_box_and_takes_the_whole_selection() {
    let mut rig = small();
    click(&mut rig, 0, Modifiers::default());
    click(&mut rig, 1, Modifiers::control());
    drag(&mut rig, at(1), at(8));
    assert_eq!(picked(&mut rig), [0, 1]);
    up(&mut rig, at(8), Modifiers::default());

    drag(&mut rig, at(4), at(8));
    assert_eq!(
        picked(&mut rig),
        [4],
        "an item outside the selection is dragged alone"
    );
}

#[test]
fn keys_extend_select_all_and_clear() {
    let mut rig = small();
    for key in ["right", "shift-right", "shift-down"] {
        rig.press(key);
    }
    assert_eq!(picked(&mut rig), (0..=6).collect::<Vec<_>>());
    rig.press("ctrl-a");
    assert_eq!(picked(&mut rig).len(), 22);
    click(&mut rig, 6, Modifiers::default());
    rig.press("escape");
    assert!(picked(&mut rig).is_empty());
    rig.press("right");
    assert_eq!(picked(&mut rig), [0], "Escape forgets the keyboard's place");

    rig.press("ctrl-space");
    assert!(picked(&mut rig).is_empty());
    rig.press("ctrl-right");
    rig.press("escape");
    rig.press("right");
    assert_eq!(picked(&mut rig), [0], "with nothing picked too");

    rig.press("home");
    rig.press("ctrl-right");
    rig.press("ctrl-right");
    rig.press("ctrl-space");
    assert_eq!(picked(&mut rig), [0, 2], "Ctrl+arrows pass over an item");
}

#[test]
fn a_search_lets_go_of_what_it_hides_so_delete_cannot_reach_it() {
    let mut rig = small();
    rig.press("ctrl-a");
    let handle = rig.app.window.into();
    let gallery = rig.gallery.clone();
    let mut search = |text: &str| {
        rig.app
            .cx
            .update_window(handle, |_, window, cx| {
                gallery.update(cx, |g, cx| g.set_query(text, window, cx))
            })
            .unwrap();
        rig.app.settle();
    };
    search("invoice");
    search("");
    let names: Vec<String> = rig.read(|g| {
        let ids = g.selected_ids();
        let shown = g.shown().iter().filter(|i| ids.contains(&i.id));
        shown.map(|i| i.name.clone()).collect()
    });
    assert_eq!(names, ["Invoice 003", "Invoice 013"]);
}

#[test]
fn deleting_one_needs_no_question_and_undo_brings_all_its_files_back() {
    let mut rig = small();
    let sink = desktop(&mut rig);
    let item = rig.read(|g| {
        let item = g.shown().iter().find(|i| i.name == name_of(0));
        item.cloned().unwrap()
    });
    let files = es_shell::gallery::files::capture_files(&item.file);
    assert_eq!(files.len(), 3);
    rig.update(|g, cx| g.select(Some(item.id), cx));
    rig.press("delete");
    assert!(!dialog_open(&mut rig));
    rig.wait_until_gone(&[item.id]);
    assert!(files.iter().all(|f| !f.exists()));
    assert!(
        picked(&mut rig).is_empty(),
        "a second Delete must not take the next item"
    );

    assert!(
        sink.shown().is_empty(),
        "the message is in the gallery only"
    );
    undo(&mut rig);
    let gallery = rig.gallery.clone();
    rig.app.until("the capture is back", |cx| {
        gallery.read(cx).shown().iter().any(|i| i.id == item.id)
    });
    assert!(files.iter().all(|f| f.exists()));
}

#[test]
fn deleting_several_asks_once_and_gives_one_undo_for_all() {
    let mut rig = small();
    let sink = desktop(&mut rig);
    let ids: Vec<Uuid> = rig.read(|g| g.shown()[..4].iter().map(|i| i.id).collect());
    let all = rig.read(|g| g.shown().len());
    for key in [
        "home",
        "shift-right",
        "shift-right",
        "shift-right",
        "delete",
    ] {
        rig.press(key);
    }
    assert!(dialog_open(&mut rig));
    assert_eq!(rig.read(|g| g.shown().len()), all);
    rig.press("enter");
    rig.wait_until_gone(&ids);
    assert!(sink.shown().is_empty());
    let title = toast(&mut rig).unwrap().title;
    assert_eq!(title, "Moved 4 items to the Trash");
    undo(&mut rig);
    let gallery = rig.gallery.clone();
    rig.app.until("every capture is back", |cx| {
        gallery.read(cx).shown().len() == all
    });
}

#[test]
fn an_item_that_cannot_go_stays_whole_and_selected_while_the_rest_go() {
    let mut rig = small();
    let (stuck, other) = rig.read(|g| {
        let find = |n: usize| g.shown().iter().find(|i| i.name == name_of(n)).cloned();
        (find(5).unwrap(), find(1).unwrap())
    });
    let files = es_shell::gallery::files::capture_files(&stuck.file);
    assert_eq!(files.len(), 3);
    rig.files.stuck.lock().unwrap().push(files[2].clone());
    rig.trash_and_wait_for(&[stuck.id, other.id], &[other.id]);
    assert!(
        files.iter().all(|f| f.exists()),
        "what had moved comes back"
    );
    assert_eq!(rig.read(|g| g.selected_ids()), [stuck.id]);
    let error = rig.read(|g| g.error().map(str::to_owned)).unwrap();
    assert!(
        error.contains("1 item") && error.contains("read-only"),
        "{error}"
    );
}

#[test]
fn delete_all_takes_what_the_view_shows_and_nothing_else() {
    let mut rig = small();
    rig.update(|g, cx| g.set_category(Category::Videos, cx));
    let videos: Vec<Uuid> = rig.read(|g| g.shown().iter().map(|i| i.id).collect());
    let handle = rig.app.window.into();
    let gallery = rig.gallery.clone();
    rig.app
        .cx
        .update_window(handle, |_, window, cx| {
            gallery.update(cx, |g, cx| g.ask_delete_all(window, cx))
        })
        .unwrap();
    rig.app.settle();
    assert!(dialog_open(&mut rig));
    rig.press("enter");
    rig.wait_until_gone(&videos);
    assert_eq!(rig.read(|g| g.count(Category::Videos)), 0);
    assert_eq!(rig.read(|g| g.count(Category::Screenshots)), 20);
}

#[test]
fn copy_and_save_hand_over_the_selection_under_the_names_shown() {
    let mut rig = small();
    let seen = events(&mut rig);
    let shown = rig.read(|g| g.shown()[..2].to_vec());
    rig.update(|g, cx| g.rename(shown[0].id, "  Receipt / May ", cx));
    rig.update(|g, cx| g.select(Some(shown[0].id), cx));
    rig.update(|g, cx| g.toggle(shown[1].id, cx));
    let order: Vec<PathBuf> = rig.read(|g| {
        let ids = g.selected_ids();
        let find = |id: &Uuid| g.shown().iter().find(|i| i.id == *id).unwrap();
        ids.iter().map(|id| find(id).file.clone()).collect()
    });
    rig.press("ctrl-c");
    rig.update(|g, cx| g.save_selected(cx));
    let seen = seen.borrow();
    assert_eq!(seen[0], GalleryEvent::CopyFiles(order));
    let GalleryEvent::SaveCopies(saved) = &seen[1] else {
        panic!("{seen:?}");
    };
    assert!(saved.contains(&(shown[0].file.clone(), "Receipt / May.png".into())));
    assert!(shown[0].file.is_file(), "the file keeps its own name");
}

#[test]
fn f2_renames_a_screenshot_and_not_a_video() {
    let mut rig = small();
    let of = |rig: &mut Rig, kind| {
        rig.read(|g| g.shown().iter().find(|i| i.kind == kind).cloned().unwrap())
    };
    let video = of(&mut rig, MediaKind::Video);
    rig.update(|g, cx| g.select(Some(video.id), cx));
    rig.press("f2");
    assert!(!dialog_open(&mut rig));

    let shot = of(&mut rig, MediaKind::Screenshot);
    rig.update(|g, cx| g.select(Some(shot.id), cx));
    rig.press("f2");
    assert!(dialog_open(&mut rig));
    rig.press("enter");
    rig.draw();
    assert!(!dialog_open(&mut rig), "Enter in the field confirms");
}

#[test]
fn space_previews_and_the_arrows_move_the_preview_and_selection_together() {
    let mut rig = small();
    let ids: Vec<Uuid> = rig.read(|g| g.shown()[..3].iter().map(|i| i.id).collect());
    rig.press("home");
    rig.press("space");
    assert_eq!(rig.read(|g| g.previewed()), Some(ids[0]));
    rig.press("right");
    assert_eq!(rig.read(|g| g.previewed()), Some(ids[1]));
    assert_eq!(rig.read(|g| g.selected()), Some(ids[1]));
    rig.press("delete");
    rig.wait_until_gone(&[ids[1]]);
    assert_eq!(rig.read(|g| g.previewed()), Some(ids[2]));
    rig.press("escape");
    assert_eq!(rig.read(|g| g.previewed()), None);
    assert_eq!(rig.read(|g| g.selected()), Some(ids[2]));
}

#[test]
fn the_view_and_the_order_are_remembered() {
    let mut rig = small();
    rig.update(|g, cx| g.set_view(ViewMode::List, cx));
    rig.update(|g, cx| g.set_sort(SortOrder::LargestFirst, cx));
    let settings = rig.settings.clone();
    rig.app
        .cx
        .update(|cx| settings.update(cx, |s, cx| s.flush(cx)));
    let Rig { _dir, paths, .. } = rig;
    let mut again = rig_in(_dir, paths, ThemeMode::Dark, 1080., 740.);
    assert_eq!(again.read(|g| g.view_mode()), ViewMode::List);
    let sizes: Vec<u64> = again.read(|g| g.shown().iter().map(|i| i.bytes).collect());
    assert!(sizes[0] > 0 && sizes.is_sorted_by(|a, b| a >= b));
}

#[test]
fn a_message_covers_no_clicks_beside_it_and_goes_to_the_desktop_once_the_gallery_closed() {
    let mut rig = small();
    let sink = desktop(&mut rig);
    let gallery = rig.gallery.downgrade();
    let say = |rig: &mut Rig| {
        let copied = Toast::new("toast-copied", es_app::toast::IconName::Copy);
        rig.app
            .cx
            .update(|cx| es_shell::gallery::Gallery::tell(&gallery, copied, cx));
        rig.draw();
    };
    say(&mut rig);
    assert!(toast(&mut rig).is_some());
    rig.app.cx.advance_clock(TOAST_IN.duration);
    rig.draw();
    rig.picture("gallery-toast");
    click(&mut rig, 6, Modifiers::default());
    assert_eq!(picked(&mut rig), [6]);

    let gone = gpui::WeakEntity::new_invalid();
    rig.app.cx.update(|cx| {
        let copied = Toast::new("toast-copied", es_app::toast::IconName::Copy);
        es_shell::gallery::Gallery::tell(&gone, copied, cx)
    });
    assert_eq!(sink.shown().len(), 1);
}

#[test]
fn a_message_leaves_by_itself_and_the_next_one_still_shows() {
    let mut rig = small();
    let gallery = rig.gallery.downgrade();
    for _ in 0..2 {
        let copied = Toast::new("toast-copied", es_app::toast::IconName::Copy);
        let shown_for = copied.duration;
        rig.app
            .cx
            .update(|cx| es_shell::gallery::Gallery::tell(&gallery, copied, cx));
        rig.draw();
        assert!(toast(&mut rig).is_some());
        for _ in 0..40 {
            rig.app.cx.advance_clock(shown_for / 20);
            rig.app.settle();
        }
        assert!(toast(&mut rig).is_none(), "the message timed out");
    }
}

#[test]
fn a_click_on_undo_brings_the_item_back_and_closes_the_message() {
    let mut rig = small();
    let before = rig.read(|g| g.shown().len());
    click(&mut rig, 0, Modifiers::default());
    rig.press("delete");
    let gallery = rig.gallery.clone();
    rig.app.until("the message", |cx| {
        gallery.read(cx).toast().is_some_and(|t| t.undo.is_some())
    });
    rig.app.cx.advance_clock(TOAST_IN.duration);
    rig.draw();
    let button = point(px(1030.), px(659.));
    down(&mut rig, button, Modifiers::default());
    up(&mut rig, button, Modifiers::default());
    rig.app.until("the item is back", |cx| {
        gallery.read(cx).shown().len() == before && gallery.read(cx).toast().is_none()
    });
}

fn add_capture(library: &Path) -> PathBuf {
    let file = library.join("From elsewhere.png");
    image::RgbaImage::new(8, 8).save(&file).unwrap();
    file
}

#[test]
fn refresh_finds_a_picture_another_program_put_in_the_library() {
    let mut rig = small();
    let file = add_capture(&rig.paths.library_dir());
    rig.update(|g, cx| g.refresh(cx));
    assert!(rig.read(|g| g.shown().iter().any(|i| i.file == file)));
}

#[test]
fn every_selected_link_is_deleted_and_expired_ones_only_leave_the_list() {
    let hour = Duration::hours(1);
    let now = OffsetDateTime::now_utc();
    let mut shared = shared_rig(8, ThemeMode::Dark, |_, entries| {
        let link = |i: usize| {
            let expires = if i == 7 { now - hour } else { now + hour };
            let source = ShareSource::Capture(entries[i].id);
            record(&format!("link-{i}"), source, Some(expires))
        };
        (0..8).map(link).collect()
    });
    let rig = &mut shared.rig;
    rig.update(|g, cx| g.set_section(Section::Cloud, Category::All, cx));
    rig.update(|g, cx| g.select_all(cx));
    rig.press("delete");
    assert!(dialog_open(rig));
    assert!(shared.service.deleted.lock().unwrap().is_empty());
    rig.press("enter");
    let gallery = rig.gallery.clone();
    rig.app.until("every link is gone", |cx| {
        gallery.read(cx).shown().is_empty()
    });
    let mut deleted = shared.service.deleted.lock().unwrap().clone();
    deleted.sort();
    let live: Vec<String> = (0..7).map(|i| format!("link-{i}")).collect();
    assert_eq!(deleted, live);
    assert_eq!(rig.read(|g| g.count(Category::Screenshots)), 8);
}

#[test]
fn pictures_of_a_selection() {
    let mut rig = small();
    rig.wait_for_thumbnails(15);
    rig.press("home");
    for _ in 0..6 {
        rig.update(|g, cx| g.step(Step::Right, cx));
    }
    rig.press("shift-right");
    rig.press("shift-right");
    rig.picture("gallery-selection-grid");
    rig.update(|g, cx| g.set_view(ViewMode::List, cx));
    rig.update(|g, cx| g.set_sort(SortOrder::NewestFirst, cx));
    rig.picture("gallery-selection-list");
    rig.press("home");
    rig.press("space");
    let gallery = rig.gallery.clone();
    rig.app
        .until("the preview", |cx| gallery.read(cx).preview_ready());
    rig.picture("gallery-preview");
}
