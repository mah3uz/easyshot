use crate::inspector::{drag, last_step, tall, undo_steps, value};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_model::BackgroundStyle;
use es_model::studio::{
    CameraShape, EditDocument, Look, PresetContent, StudioPreset, Watermark, ZoomSpeed,
};
use es_store::studio_presets::{self, Entry};
use es_studio_ui::State;
use es_studio_ui::inspector::Knob;
use gpui::{Bounds, Modifiers, Pixels, point, px};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const UPDATE: usize = 1;
const RENAME: usize = 2;
const DELETE: usize = 3;
const FOR_NEW: usize = 4;

pub fn talks() -> Look {
    let mut look = Look::default();
    look.style.padding = 0.31;
    look.style.cursor.scale = 1.7;
    look.zoom.speed = ZoomSpeed::Fast;
    look.camera.shape = CameraShape::Circle;
    look
}

pub fn keep(recording: &Recording, name: &str, look: Look) -> Uuid {
    let preset = StudioPreset {
        id: Uuid::new_v4(),
        name: name.into(),
        content: PresetContent::Look(Box::new(look)),
    };
    let saved = studio_presets::save(&recording.paths(), &preset).unwrap();
    assert_eq!(saved.name, name);
    saved.id
}

fn kept(recording: &Recording) -> Vec<(String, Look)> {
    let listed = studio_presets::list(&recording.paths()).unwrap();
    let saved = listed.into_iter().skip(1).map(|l| match l.entry {
        Entry::Usable(StudioPreset {
            name,
            content: PresetContent::Look(look),
            ..
        }) => (name, *look),
        other => panic!("{other:?}"),
    });
    saved.collect()
}

fn for_new(recording: &Recording) -> Option<Uuid> {
    studio_presets::default_id(&recording.paths()).unwrap()
}

pub fn open_menu(studio: &mut Studio) {
    studio.inspector(|i, window, cx| window.focus(i.looks_button(), cx));
    studio.key("enter");
    assert!(studio.inspector(|i, _, _| i.has_looks_menu()));
}

/// `at` counts the rows that can be chosen, first in the menu and then in its submenu.
fn choose(studio: &mut Studio, at: usize, below: Option<usize>) {
    open_menu(studio);
    for _ in 0..=at {
        studio.key("down");
    }
    if let Some(below) = below {
        studio.key("right");
        for _ in 0..below {
            studio.key("down");
        }
    }
    studio.key("enter");
    assert!(!studio.inspector(|i, _, _| i.has_looks_menu()));
}

/// With `saved` looks beside the built-in one, whose row is the first.
fn change(studio: &mut Studio, saved: usize, what: usize, which: usize) {
    choose(studio, 1 + saved + what, Some(which));
}

fn type_name(studio: &mut Studio, name: &str) {
    studio.inspector(|i, window, cx| {
        let field = i.look_field().unwrap().clone();
        field.update(cx, |field, cx| field.set_value(name.to_owned(), window, cx));
    });
    studio.key("enter");
}

fn is_naming(studio: &mut Studio) -> bool {
    studio.inspector(|i, _, _| i.look_field().is_some())
}

fn name(studio: &mut Studio) -> Option<String> {
    studio.inspector(|i, _, cx| i.look_name(cx).map(|name| name.to_string()))
}

fn document(studio: &mut Studio) -> Arc<EditDocument> {
    studio.session(|s, _| s.document().unwrap().clone())
}

fn look(studio: &mut Studio) -> Look {
    studio.session(|s, _| Look::of(s.document().unwrap(), s.dir()))
}

#[test]
fn a_chosen_look_is_one_step_named_after_it_and_undo_brings_back_what_was() {
    needs_gpu!("a_chosen_look_is_one_step_named_after_it_and_undo_brings_back_what_was");
    let recording = Recording::new();
    keep(&recording, "Talks", talks());
    let mut studio = tall(&recording);
    assert_eq!(name(&mut studio).as_deref(), Some("Default"));
    studio.mark("kept");
    drag(&mut studio, Knob::Padding, &[0.2, 0.7]);
    assert_eq!(name(&mut studio), None);
    let (before, steps) = (document(&mut studio), undo_steps(&mut studio));

    choose(&mut studio, 1, None);
    assert_eq!(look(&mut studio), talks());
    assert_eq!(name(&mut studio).as_deref(), Some("Talks"));
    assert_eq!(
        value(&mut studio, Knob::Padding),
        0.31,
        "the slider follows"
    );
    assert_eq!(undo_steps(&mut studio), steps + 1);
    let step = last_step(&mut studio);
    assert_eq!(step.as_deref(), Some("Use Look “Talks”"));

    choose(&mut studio, 1, None);
    assert_eq!(undo_steps(&mut studio), steps + 1, "it was in use");
    studio.key("ctrl-z");
    let after = document(&mut studio);
    let content = |doc: &EditDocument| EditDocument {
        rev: 0,
        ..doc.clone()
    };
    assert_eq!(content(&after), content(&before));
    assert_eq!(name(&mut studio), None);
    studio.end();
}

#[test]
fn f2_is_the_key_that_renames_the_look_in_use() {
    needs_gpu!("f2_is_the_key_that_renames_the_look_in_use");
    let recording = Recording::new();
    keep(&recording, "Talks", talks());
    let mut studio = tall(&recording);
    studio.inspector(|i, window, cx| window.focus(i.looks_button(), cx));
    studio.key("f2");
    assert!(!is_naming(&mut studio), "the built-in one keeps its name");
    choose(&mut studio, 1, None);
    studio.inspector(|i, window, cx| window.focus(i.looks_button(), cx));
    studio.key("f2");
    assert!(is_naming(&mut studio));
    type_name(&mut studio, "Lessons");
    assert_eq!(name(&mut studio).as_deref(), Some("Lessons"));
    studio.end();
}

#[test]
fn one_change_makes_a_look_custom_and_undo_gives_its_name_back() {
    needs_gpu!("one_change_makes_a_look_custom_and_undo_gives_its_name_back");
    let recording = Recording::new();
    keep(&recording, "Same A", talks());
    keep(&recording, "Same B", talks());
    let mut studio = tall(&recording);
    choose(&mut studio, 2, None);
    assert_eq!(name(&mut studio).as_deref(), Some("Same B"));
    studio.session(|s, cx| {
        let camera = es_studio::ops::CameraSet {
            mirror: Some(!s.document().unwrap().camera.mirror),
            ..Default::default()
        };
        s.apply(&es_studio::ops::Batch::new([camera.into()]), cx)
            .unwrap();
    });
    assert_eq!(name(&mut studio), None, "the camera is part of a look");
    studio.key("ctrl-z");
    assert_eq!(name(&mut studio).as_deref(), Some("Same B"));
    studio.mark("a marker");
    assert_eq!(name(&mut studio).as_deref(), Some("Same B"));
    studio.end();
}

#[test]
fn going_over_the_names_changes_nothing_and_escape_leaves() {
    needs_gpu!("going_over_the_names_changes_nothing_and_escape_leaves");
    let recording = Recording::new();
    keep(&recording, "Talks", talks());
    let mut studio = tall(&recording);
    let before = document(&mut studio);
    open_menu(&mut studio);
    for _ in 0..3 {
        studio.key("down");
    }
    for y in (100..400).step_by(8) {
        studio.move_to(point(px(140.), px(y as f32)), false);
    }
    assert_eq!(document(&mut studio), before);
    studio.key("escape");
    assert!(!studio.inspector(|i, _, _| i.has_looks_menu()));
    assert!(studio.inspector(|i, window, _| i.looks_button().is_focused(window)));
    studio.end();
}

fn button(studio: &mut Studio) -> Bounds<Pixels> {
    studio.inspector(|i, _, _| i.scroll().bounds_for_item(0).unwrap())
}

#[test]
fn a_press_on_the_button_opens_the_menu_and_another_closes_it() {
    needs_gpu!("a_press_on_the_button_opens_the_menu_and_another_closes_it");
    let recording = Recording::new();
    let mut studio = tall(&recording);
    let at = button(&mut studio).center();
    for is_open in [true, false, true, false] {
        studio.click(at, Modifiers::default());
        assert_eq!(studio.inspector(|i, _, _| i.has_looks_menu()), is_open);
    }
    studio.end();
}

#[test]
fn a_look_is_saved_updated_renamed_made_the_default_and_deleted() {
    needs_gpu!("a_look_is_saved_updated_renamed_made_the_default_and_deleted");
    let recording = Recording::new();
    let mut studio = tall(&recording);
    drag(&mut studio, Knob::Padding, &[0.2, 0.7]);
    let steps = undo_steps(&mut studio);
    let first = look(&mut studio);

    choose(&mut studio, 1, None);
    type_name(&mut studio, "  ");
    assert!(is_naming(&mut studio), "a blank name is no name");
    type_name(&mut studio, "default");
    assert!(is_naming(&mut studio), "the built-in look has that name");
    studio.key("escape");
    assert!(!is_naming(&mut studio));
    assert_eq!(kept(&recording), []);

    choose(&mut studio, 1, None);
    type_name(&mut studio, " Brand ");
    assert_eq!(kept(&recording), [("Brand".into(), first.clone())]);
    assert_eq!(name(&mut studio).as_deref(), Some("Brand"));

    drag(&mut studio, Knob::Corners, &[0.2, 0.9]);
    assert_eq!(name(&mut studio), None);
    assert_eq!(kept(&recording)[0].1, first, "only Update writes it");
    let second = look(&mut studio);
    change(&mut studio, 1, UPDATE, 0);
    assert_eq!(kept(&recording), [("Brand".into(), second.clone())]);
    assert_eq!(name(&mut studio).as_deref(), Some("Brand"));

    change(&mut studio, 1, RENAME, 0);
    type_name(&mut studio, "brand");
    assert_eq!(kept(&recording), [("brand".into(), second.clone())]);
    assert_eq!(name(&mut studio).as_deref(), Some("brand"));

    change(&mut studio, 1, FOR_NEW, 1);
    let chosen = for_new(&recording);
    assert!(chosen.is_some());
    change(&mut studio, 1, FOR_NEW, 0);
    assert_eq!(for_new(&recording), None, "the built-in one again");
    change(&mut studio, 1, FOR_NEW, 1);
    assert_eq!(for_new(&recording), chosen);

    change(&mut studio, 1, DELETE, 0);
    studio.key("escape");
    studio.pass(Duration::from_secs(1));
    assert_eq!(kept(&recording).len(), 1, "it asks first");
    change(&mut studio, 1, DELETE, 0);
    studio.key("enter");
    studio.pass(Duration::from_secs(1));
    assert_eq!(kept(&recording), []);
    assert_eq!(for_new(&recording), None);
    assert_eq!(look(&mut studio), second, "the video keeps its look");
    assert_eq!(name(&mut studio), None);
    assert_eq!(
        undo_steps(&mut studio),
        steps + 1,
        "none of this is an edit"
    );
    assert!(studio.inspector(|i, window, _| i.looks_button().is_focused(window)));
    studio.end();
}

#[test]
fn a_new_video_opens_with_the_look_for_new_videos_and_an_edited_one_does_not() {
    needs_gpu!("a_new_video_opens_with_the_look_for_new_videos_and_an_edited_one_does_not");
    let recording = Recording::new();
    let id = keep(&recording, "Talks", talks());
    studio_presets::set_default(&recording.paths(), Some(id)).unwrap();
    let mut studio = tall(&recording);
    assert_eq!(look(&mut studio), talks());
    assert_eq!(name(&mut studio).as_deref(), Some("Talks"));
    assert_eq!(undo_steps(&mut studio), 0);
    studio.mark("an edit");
    studio.end();

    studio_presets::set_default(&recording.paths(), None).unwrap();
    let mut studio = tall(&recording);
    assert_eq!(look(&mut studio), talks());
    studio.end();
}

#[test]
fn a_look_for_new_videos_that_is_gone_is_said_until_a_look_is_chosen() {
    needs_gpu!("a_look_for_new_videos_that_is_gone_is_said_until_a_look_is_chosen");
    let recording = Recording::new();
    let paths = recording.paths();
    let id = keep(&recording, "Talks", talks());
    studio_presets::set_default(&paths, Some(id)).unwrap();
    let file = paths.studio_presets_dir().join(format!("{id}.json"));
    fs::write(&file, "{").unwrap();
    let mut studio = tall(&recording);
    let says = |studio: &mut Studio| studio.inspector(|i, _, cx| i.says_default_unusable(cx));
    assert_eq!(name(&mut studio).as_deref(), Some("Default"));
    assert!(says(&mut studio));
    choose(&mut studio, 0, None);
    assert!(!says(&mut studio));
    choose(&mut studio, 1, None);
    assert!(is_naming(&mut studio), "the damaged look has no row");
    assert_eq!(fs::read_to_string(&file).unwrap(), "{");
    studio.end();
}

#[test]
fn a_look_whose_pictures_are_gone_is_used_all_the_same() {
    needs_gpu!("a_look_whose_pictures_are_gone_is_used_all_the_same");
    let recording = Recording::new();
    let gone = |name: &str| -> PathBuf { recording.dir.with_file_name(name) };
    let mut lost = talks();
    lost.style.background = BackgroundStyle::Wallpaper {
        path: gone("beach.png"),
    };
    lost.style.watermark = Some(Watermark::new(gone("logo.png")));
    keep(&recording, "Lost", lost.clone());
    let mut studio = tall(&recording);
    choose(&mut studio, 1, None);
    assert_eq!(look(&mut studio), lost);
    assert_eq!(name(&mut studio).as_deref(), Some("Lost"));
    studio.end();
}

#[test]
fn a_read_only_video_keeps_its_look_and_can_still_give_one() {
    needs_gpu!("a_read_only_video_keeps_its_look_and_can_still_give_one");
    let recording = Recording::new();
    let id = keep(&recording, "Talks", talks());
    studio_presets::set_default(&recording.paths(), Some(id)).unwrap();
    let agent = recording.agent();
    let mut studio = tall(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    let before = document(&mut studio);
    choose(&mut studio, 0, None);
    assert_eq!(document(&mut studio), before);
    choose(&mut studio, 1, None);
    assert!(is_naming(&mut studio), "the rows of looks are passed over");
    type_name(&mut studio, "From the agent");
    let names: Vec<String> = kept(&recording).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["From the agent", "Talks"]);
    assert_eq!(document(&mut studio), before);
    studio.end();
    drop(agent);
}
