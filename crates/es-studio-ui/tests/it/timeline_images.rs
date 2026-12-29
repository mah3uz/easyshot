#![allow(clippy::single_range_in_vec_init)]

use crate::inspector::{tall, undo_steps};
use crate::recording::Recording;
use crate::sources::{beside, clips, ffmpeg, missing, named, until_missing, video};
use crate::sources_sounds::{refusals, tone};
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, beside as along, frame, long, on_clip, seek, selected};
use crate::timeline_marks::{frames, refused, undo_label};
use crate::timeline_menus::{on_empty, on_track, opened, pick, under_the_tracks};
use crate::timeline_sounds::{document, shown as sounds};
use es_model::studio::{ImageId, ImagePiece, ImagePlace, Ticks};
use es_studio::ops::{ImageAdd, ImageSet, Op};
use es_studio_ui::inspector::Tab;
use es_studio_ui::sources::What;
use es_studio_ui::timeline::Spot;
use es_studio_ui::window::Fix;
use es_studio_ui::{AUTOSAVE_DELAY, Item};
use gpui::{FileDropEvent, Pixels, Point};
use std::fs;
use std::ops::Range;
use std::path::PathBuf;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn image(recording: &Recording, name: &str, size: &str) -> PathBuf {
    let path = beside(recording, name);
    let picture = format!("gradients=s={size}:seed={},format=rgb24", name.len());
    ffmpeg(&["-f", "lavfi", "-i", &picture, "-frames:v", "1"], &path);
    path
}

pub fn shows(path: PathBuf, at: i64, length: i64) -> Op {
    ImageAdd {
        path,
        at: frames(at),
        width: Some(160),
        height: Some(90),
        length: Some(frames(length)),
        place: None,
        r#as: None,
    }
    .into()
}

pub fn images(studio: &mut Studio) -> Vec<ImagePiece> {
    document(studio).images
}

fn ids(studio: &mut Studio) -> Vec<ImageId> {
    images(studio).iter().map(|i| i.id).collect()
}

fn on_rows(studio: &mut Studio) -> Vec<(usize, String, Range<i64>)> {
    studio.timeline(|t, _| {
        let images = t.images().iter();
        let images = images.map(|i| (i.level, i.name(), i.frames.clone()));
        images.collect()
    })
}

fn places(studio: &mut Studio) -> Vec<Range<i64>> {
    on_rows(studio).into_iter().map(|(.., at)| at).collect()
}

pub fn on_image(studio: &mut Studio, item: usize, frame: i64) -> Point<Pixels> {
    let item = Item::Image(ids(studio)[item]);
    let place = studio.timeline(|t, cx| t.piece_place(item, frame, cx));
    place.unwrap_or_else(|| panic!("{item:?} is not shown"))
}

fn drag(studio: &mut Studio, item: usize, inside: f32, from: i64, to: i64) {
    let from = along(on_image(studio, item, from), inside);
    let to = along(on_image(studio, item, to), inside);
    studio.press(from);
    studio.hold(to, ALT);
    studio.release(to);
}

fn drop_at(studio: &mut Studio, frame: i64, files: &[PathBuf]) -> i64 {
    let position = studio.timeline(|t, _| t.clip_place(frame));
    studio.move_to(position, false);
    studio.hold_files(position, files);
    let line = studio.timeline(|t, cx| t.arriving(cx));
    studio.files(FileDropEvent::Submit { position });
    studio.until_added();
    line.unwrap()
}

#[test]
fn chosen_images_come_in_one_after_the_other_as_one_step_and_the_first_is_seen() {
    needs_gpu!("chosen_images_come_in_one_after_the_other_as_one_step_and_the_first_is_seen");
    let recording = long(8);
    let drawing = beside(&recording, "drawing.svg");
    fs::write(&drawing, "<svg xmlns='http://www.w3.org/2000/svg' width='60' height='20'><rect width='60' height='20' fill='lime'/></svg>").unwrap();
    let broken = beside(&recording, "broken.png");
    let whole = fs::read(image(&recording, "logo.png", "160x90")).unwrap();
    fs::write(&broken, &whole[..whole.len() / 2]).unwrap();
    let chosen = [
        beside(&recording, "logo.png"),
        drawing,
        broken,
        tone(&recording, "bell.wav", 1.),
        image(&recording, "tall.jpg", "100x400"),
    ];
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 30);
    studio.answer_with(&chosen);
    studio.update(|this, window, cx| {
        let timeline = this.timeline().clone();
        timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
    });
    studio.pick("Image…");
    studio.until_added();
    assert_eq!(places(&mut studio), [30..120, 120..210, 210..300]);
    let added = images(&mut studio);
    assert_eq!((added[1].width, added[1].height), (60, 20));
    assert_eq!((added[2].width, added[2].height), (100, 400));
    let items: Vec<Item> = added.iter().map(|i| Item::Image(i.id)).collect();
    assert_eq!(selected(&mut studio), items);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Add 3 Images"));
    assert_eq!(undo_steps(&mut studio), 1);
    assert_eq!(frame(&mut studio), 36, "it has faded in");
    let refused = refusals(&mut studio);
    let expected = [
        "broken.png is damaged.",
        "bell.wav can't be used. Choose a PNG, JPEG, WebP or SVG image.",
    ];
    assert_eq!(refused, expected);
    studio.key("ctrl-z");
    assert_eq!(images(&mut studio), []);
    studio.end();
}

#[test]
fn a_dropped_image_falls_where_the_pointer_is() {
    needs_gpu!("a_dropped_image_falls_where_the_pointer_is");
    let recording = long(8);
    let logo = image(&recording, "logo.png", "160x90");
    let mut studio = Studio::open(&recording);
    let line = drop_at(&mut studio, 100, std::slice::from_ref(&logo));
    assert!((99..=101).contains(&line), "under the pointer: {line}");
    assert_eq!(places(&mut studio), [line..line + 90]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Add Image"));
    studio.key("ctrl-z");
    assert_eq!(images(&mut studio), []);

    let plain = beside(&recording, "a picture");
    fs::rename(&logo, &plain).unwrap();
    seek(&mut studio, 20);
    studio.sources(|s, cx| s.add(vec![plain], Spot::End, cx));
    studio.until_added();
    assert_eq!(places(&mut studio), [20..110], "over the picture");
    studio.end();
}

#[test]
fn a_mixed_drop_adds_the_image_and_the_sound_with_the_video_in_one_step() {
    needs_gpu!("a_mixed_drop_adds_the_image_and_the_sound_with_the_video_in_one_step");
    let recording = long(4);
    let files = [
        image(&recording, "logo.webp", "160x90"),
        tone(&recording, "bell.wav", 1.),
        video(&recording, "talk.mp4", "160x90", 2),
    ];
    let mut studio = Studio::open(&recording);
    assert_eq!(drop_at(&mut studio, 100, &files), 120, "between clips");
    assert_eq!(clips(&mut studio), named(&[("screen", 40), ("talk", 20)]));
    assert_eq!(places(&mut studio), [120..210]);
    assert_eq!(sounds(&mut studio), [(true, 0..120), (false, 120..150)]);
    assert_eq!(selected(&mut studio).len(), 3);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Add 3 Files"));
    studio.key("ctrl-z");
    assert_eq!(images(&mut studio), []);
    assert_eq!(clips(&mut studio), named(&[("screen", 40)]));
    studio.end();
}

#[test]
fn an_image_lies_in_a_row_over_those_it_covers_and_goes_forward_and_back() {
    needs_gpu!("an_image_lies_in_a_row_over_those_it_covers_and_goes_forward_and_back");
    let recording = long(8);
    let file = |name| beside(&recording, name);
    let mut studio = tall(&recording);
    studio.apply([
        shows(file("a.png"), 30, 60),
        shows(file("b.png"), 60, 60),
        shows(file("c.png"), 90, 30),
        shows(file("d.png"), 150, 30),
    ]);
    let row = |level, name: &str, at| (level, name.to_owned(), at);
    let before = [
        row(2, "c", 90..120),
        row(1, "b", 60..120),
        row(0, "a", 30..90),
        row(0, "d", 150..180),
    ];
    assert_eq!(on_rows(&mut studio), before, "c touches a, and lies over b");
    let tracks = studio.timeline(|t, cx| t.track_places(cx));
    let tracks: Vec<&str> = tracks.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(tracks[..4], ["Images", "Images", "Images", "Video"]);

    let at = on_image(&mut studio, 0, 40);
    pick(&mut studio, at, "Bring Forward");
    let after = [
        row(1, "a", 30..90),
        row(1, "c", 90..120),
        row(0, "b", 60..120),
        row(0, "d", 150..180),
    ];
    assert_eq!(on_rows(&mut studio), after);
    let label = undo_label(&mut studio);
    assert_eq!(label.as_deref(), Some("Bring Image Forward"));
    let at = on_image(&mut studio, 1, 40);
    studio.right_click(at);
    let choices = studio.choices();
    assert!(!choices.contains(&"Bring Forward".into()), "{choices:?}");
    studio.pick("Send Back");
    assert_eq!(on_rows(&mut studio), before);
    let at = on_image(&mut studio, 3, 160);
    studio.right_click(at);
    let choices = studio.choices();
    assert!(!choices.contains(&"Bring Forward".into()), "{choices:?}");
    assert!(!choices.contains(&"Send Back".into()), "{choices:?}");
    studio.key("escape");

    let track = on_track(&mut studio, "Images");
    pick(&mut studio, track, "Select All on This Track");
    assert_eq!(selected(&mut studio).len(), 4, "in all its rows");
    studio.key("delete");
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Remove 4 Images"));
    assert_eq!(places(&mut studio), []);
    studio.end();
}

#[test]
fn an_image_is_moved_trimmed_and_cut() {
    needs_gpu!("an_image_is_moved_trimmed_and_cut");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([shows(beside(&recording, "a.png"), 30, 60)]);
    drag(&mut studio, 0, 0., 60, 100);
    assert_eq!(places(&mut studio), [70..130]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Move Image"));
    assert_eq!(frame(&mut studio), 76, "the playhead goes along");
    drag(&mut studio, 0, -2., 130, 150);
    assert_eq!(places(&mut studio), [70..150]);
    drag(&mut studio, 0, 2., 70, 90);
    assert_eq!(places(&mut studio), [90..150]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Trim Image"));
    drag(&mut studio, 0, 2., 90, 200);
    assert_eq!(places(&mut studio), [146..150], "the shortest one");
    studio.key("ctrl-z");
    studio.key("right");
    assert_eq!(places(&mut studio), [90..150]);
    studio.key("alt-right");
    assert_eq!(places(&mut studio), [91..151]);
    studio.key("ctrl-z");

    seek(&mut studio, 91);
    studio.key("ctrl-b");
    let why = refused(&mut studio).unwrap();
    assert!(
        why.starts_with("Too close to the end of the image"),
        "{why}"
    );
    seek(&mut studio, 120);
    studio.key("ctrl-b");
    assert_eq!(places(&mut studio), [90..120, 120..150]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Split Image"));
    let halves = images(&mut studio);
    let fades = |i: &ImagePiece| (i.fade_in > Ticks::ZERO, i.fade_out > Ticks::ZERO);
    assert_eq!(fades(&halves[0]), (true, false));
    assert_eq!(fades(&halves[1]), (false, true));
    assert_eq!(document(&mut studio).clips.len(), 1, "the clip stays whole");
    studio.end();
}

#[test]
fn an_images_menu_duplicates_places_and_replaces_it() {
    needs_gpu!("an_images_menu_duplicates_places_and_replaces_it");
    let recording = long(8);
    let logo = image(&recording, "logo.png", "160x90");
    let tall_one = image(&recording, "tall.png", "100x400");
    let mut studio = tall(&recording);
    studio.apply([shows(logo.clone(), 30, 60)]);
    let at = on_image(&mut studio, 0, 60);
    let rows = [
        "Go To",
        "Split Here",
        "Duplicate",
        "Replace…",
        "Fit",
        "Fill the Frame",
        "Bring Forward",
        "Send Back",
        "Settings",
        "Remove Image",
    ];
    assert_eq!(opened(&mut studio, at), rows);
    pick(&mut studio, at, "Fill the Frame");
    let place = |s: &mut Studio| images(s)[0].place;
    assert_eq!(place(&mut studio), ImagePlace::Fill);
    let steps = undo_steps(&mut studio);
    pick(&mut studio, at, "Fill the Frame");
    assert_eq!(undo_steps(&mut studio), steps, "it is so already");
    pick(&mut studio, at, "Fit");
    assert_eq!(place(&mut studio), ImagePlace::Fit);

    pick(&mut studio, at, "Duplicate");
    assert_eq!(places(&mut studio), [30..90, 90..150]);
    let both = images(&mut studio);
    let same = ImagePiece {
        id: both[1].id,
        at: frames(90),
        ..both[0].clone()
    };
    assert_eq!(both[1], same);
    assert_eq!(selected(&mut studio), [Item::Image(both[1].id)]);
    assert_eq!(frame(&mut studio), 96);

    studio.answer_with(std::slice::from_ref(&tall_one));
    pick(&mut studio, at, "Replace…");
    studio.until_added();
    let now = images(&mut studio);
    let replaced = ImagePiece {
        path: tall_one,
        width: 100,
        height: 400,
        ..both[0].clone()
    };
    assert_eq!(now, [replaced, both[1].clone()]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Replace Image"));
    studio.answer_with(&[tone(&recording, "bell.wav", 1.)]);
    pick(&mut studio, at, "Replace…");
    studio.until_added();
    assert_eq!(images(&mut studio), now);
    assert_eq!(refusals(&mut studio).len(), 1);
    studio.end();
}

#[test]
fn an_image_is_added_where_the_menu_of_an_empty_part_was_opened() {
    needs_gpu!("an_image_is_added_where_the_menu_of_an_empty_part_was_opened");
    let recording = long(8);
    let logo = image(&recording, "logo.png", "160x90");
    let mut studio = tall(&recording);
    studio.answer_with(&[logo]);
    let under = under_the_tracks(&mut studio, 20);
    pick(&mut studio, under, "Add Image Here…");
    studio.until_added();
    let empty = on_empty(&mut studio, "Images", 140);
    pick(&mut studio, empty, "Add Image Here…");
    studio.until_added();
    assert_eq!(places(&mut studio), [20..110, 140..230]);
    seek(&mut studio, 50);
    let track = on_track(&mut studio, "Images");
    pick(&mut studio, track, "Add Image…");
    studio.until_added();
    assert_eq!(places(&mut studio)[0], 50..140, "over the first");
    studio.end();
}

#[test]
fn a_lost_image_is_found_again_in_every_step_or_removed() {
    needs_gpu!("a_lost_image_is_found_again_in_every_step_or_removed");
    let recording = long(8);
    let logo = image(&recording, "logo.png", "160x90");
    let mut studio = Studio::open(&recording);
    studio.apply([shows(logo.clone(), 30, 60), shows(logo.clone(), 120, 60)]);
    studio.pass(AUTOSAVE_DELAY);
    let is_saved = || recording.on_disk().is_some_and(|d| d.images.len() == 2);
    studio.app.until("a save", |_| is_saved());
    studio.end();
    let moved = beside(&recording, "moved.png");
    fs::rename(&logo, &moved).unwrap();

    let mut studio = Studio::open(&recording);
    until_missing(&mut studio, 2);
    let ids = ids(&mut studio);
    let lost = [What::Image(ids[0]), What::Image(ids[1])];
    assert_eq!(missing(&mut studio), lost);
    assert!(
        ids.iter()
            .all(|id| studio.timeline(|t, _| t.is_missing(*id)))
    );
    studio.mark("a step to undo");
    let notes = beside(&recording, "notes.txt");
    fs::write(&notes, "nothing").unwrap();
    studio.answer_with(&[notes]);
    studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
    studio.until_sources("a refusal", |s, _| s.misfit().is_some());

    studio.answer_with(std::slice::from_ref(&moved));
    studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
    until_missing(&mut studio, 0);
    assert!(!studio.timeline(|t, _| t.is_missing(ids[0])));
    let paths = |s: &mut Studio| images(s).into_iter().map(|i| i.path).collect::<Vec<_>>();
    assert_eq!(paths(&mut studio), [moved.clone(), moved.clone()]);
    studio.key("ctrl-z");
    assert_eq!(document(&mut studio).markers.len(), 0);
    assert_eq!(paths(&mut studio), [moved.clone(), moved.clone()]);

    fs::remove_file(&moved).unwrap();
    studio.sources(|s, cx| s.look(cx));
    until_missing(&mut studio, 2);
    studio.update(|this, _, cx| this.fix(Fix::Remove, cx));
    until_missing(&mut studio, 0);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Remove 2 Images"));
    assert_eq!(images(&mut studio), []);
    studio.key("ctrl-z");
    assert_eq!(images(&mut studio).len(), 2, "one step");
    studio.end();
}

#[test]
fn a_selected_image_has_a_tab_that_only_settings_opens() {
    needs_gpu!("a_selected_image_has_a_tab_that_only_settings_opens");
    let recording = long(8);
    let path = beside(&recording, "a.png");
    let mut studio = tall(&recording);
    studio.apply([shows(path.clone(), 30, 60), shows(path, 120, 60)]);
    let tab = |s: &mut Studio| s.inspector(|i, _, _| i.tab());
    let has_tab = |s: &mut Studio| s.inspector(|i, _, cx| i.tabs_shown(cx).contains(&Tab::Image));
    studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
    assert!(!has_tab(&mut studio));
    let at = on_image(&mut studio, 0, 60);
    studio.click(at, NONE);
    assert_eq!(
        (has_tab(&mut studio), tab(&mut studio)),
        (true, Tab::Cursor)
    );
    pick(&mut studio, at, "Settings");
    assert_eq!(tab(&mut studio), Tab::Image);
    let other = on_image(&mut studio, 1, 150);
    studio.click(other, NONE);
    assert_eq!(tab(&mut studio), Tab::Image, "of the other one");
    let clip = on_clip(&mut studio, 100);
    pick(&mut studio, clip, "Settings");
    assert_eq!(tab(&mut studio), Tab::Clip);
    studio.click(at, NONE);
    assert_eq!(
        tab(&mut studio),
        Tab::Cursor,
        "not the tab of a clip that is not selected"
    );

    let track = on_track(&mut studio, "Images");
    pick(&mut studio, track, "Settings");
    assert_eq!(
        (tab(&mut studio), selected(&mut studio).len()),
        (Tab::Image, 2)
    );
    studio.key("escape");
    assert_eq!(
        (has_tab(&mut studio), tab(&mut studio)),
        (false, Tab::Cursor)
    );
    studio.end();
}

#[test]
fn a_dimmed_image_keeps_its_look_when_it_is_placed() {
    needs_gpu!("a_dimmed_image_keeps_its_look_when_it_is_placed");
    let recording = long(4);
    let mut studio = Studio::open(&recording);
    studio.apply([shows(beside(&recording, "a.png"), 30, 60)]);
    let id = ids(&mut studio)[0];
    let dim = ImageSet {
        opacity: Some(0.5),
        ..ImageSet::new(id)
    };
    studio.apply([Op::from(dim)]);
    let at = on_image(&mut studio, 0, 60);
    pick(&mut studio, at, "Fit");
    let now = images(&mut studio).remove(0);
    assert_eq!((now.opacity, now.place), (0.5, ImagePlace::Fit));
    studio.end();
}
