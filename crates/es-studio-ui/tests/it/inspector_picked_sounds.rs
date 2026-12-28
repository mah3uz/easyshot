use crate::inspector::{last_step, tall, undo_steps};
use crate::studio::{Studio, gpu};
use crate::timeline::{long, selected, split};
use crate::timeline_sounds::{document, free, pieces, tied};
use es_model::studio::{ClipTrack, Ticks};
use es_studio_ui::Item;
use es_studio_ui::inspector::{PickedKnob, Tab};
use gpui::{Focusable, point};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn select(studio: &mut Studio, items: &[Item]) {
    let items = items.to_vec();
    studio.session(|s, cx| s.select(items, cx));
}

pub fn slide(studio: &mut Studio, knob: PickedKnob, stops: &[f32]) {
    studio.app.settle();
    let track = studio.inspector(|i, _, cx| i.picked_slider(knob).read(cx).track());
    let at = |along: f32| point(track.left() + track.size.width * along, track.center().y);
    studio.press(at(stops[0]));
    for along in stops {
        studio.move_to(at(*along), true);
    }
    studio.release(at(*stops.last().unwrap()));
}

pub fn words(studio: &mut Studio, knob: PickedKnob) -> String {
    studio.inspector(|i, _, cx| i.picked_slider(knob).read(cx).shown().to_string())
}

pub fn after_the_speed(studio: &mut Studio, tabs: usize) {
    studio.inspector(|i, window, cx| {
        let focus = i.picked_slider(PickedKnob::SoundSpeed).focus_handle(cx);
        window.focus(&focus, cx);
    });
    for _ in 0..tabs {
        studio.key("tab");
    }
}

fn two_sounds() -> (crate::recording::Recording, Studio) {
    let recording = long(8);
    let mut studio = tall(&recording);
    studio.apply([split(120, 30)]);
    (recording, studio)
}

#[test]
fn a_tied_sound_keeps_its_clip_for_volume_and_leaves_it_for_a_fade() {
    needs_gpu!("a_tied_sound_keeps_its_clip_for_volume_and_leaves_it_for_a_fade");
    let (_recording, mut studio) = two_sounds();
    let first = tied(&mut studio, 0);
    select(&mut studio, &[first]);
    assert_eq!(studio.inspector(|i, _, _| i.tab()), Tab::Audio);

    slide(&mut studio, PickedKnob::SoundVolume, &[0.4, 0.9, 0.25]);
    let own: Vec<ClipTrack> = document(&mut studio).clips[0].sounds.clone();
    assert!(own[0].volume < 1. && !own[0].removed, "{own:?}");
    assert_eq!(pieces(&mut studio), []);
    assert_eq!(selected(&mut studio), [first]);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Change Volume"));
    assert_eq!(undo_steps(&mut studio), 2);

    let before = document(&mut studio);
    slide(&mut studio, PickedKnob::FadeIn, &[0.05, 0.3, 0.1]);
    let [piece] = &pieces(&mut studio)[..] else {
        panic!("{:?}", pieces(&mut studio));
    };
    assert!((piece.fade_in.to_seconds() - 1.).abs() < 0.15, "{piece:?}");
    assert_eq!(piece.volume, own[0].volume);
    let freed = free(&mut studio, 0);
    assert_eq!(selected(&mut studio), [freed], "it stays selected");
    assert_eq!(last_step(&mut studio).as_deref(), Some("Change Fade In"));
    assert_eq!(undo_steps(&mut studio), 3, "one step");

    slide(&mut studio, PickedKnob::FadeOut, &[0.1, 0.9]);
    let piece = pieces(&mut studio).remove(0);
    let fades = piece.fade_in + piece.fade_out;
    assert_eq!(fades, piece.length(), "no longer than there is room");
    slide(&mut studio, PickedKnob::SoundSpeed, &[0.1, 0.5]);
    assert!(pieces(&mut studio)[0].speed_percent.percent() > 300);
    assert_eq!(undo_steps(&mut studio), 5);
    for _ in 0..3 {
        studio.key("ctrl-z");
    }
    assert_eq!(document(&mut studio).clips, before.clips);
    assert_eq!(pieces(&mut studio), []);
    studio.end();
}

#[test]
fn several_selected_sounds_change_together_in_one_step() {
    needs_gpu!("several_selected_sounds_change_together_in_one_step");
    let (_recording, mut studio) = two_sounds();
    let first = tied(&mut studio, 0);
    select(&mut studio, &[first]);
    slide(&mut studio, PickedKnob::FadeIn, &[0.05, 0.1]);
    let both = [tied(&mut studio, 1), free(&mut studio, 0)];
    select(&mut studio, &both);
    assert_eq!(words(&mut studio, PickedKnob::FadeIn), "Mixed");
    assert_ne!(words(&mut studio, PickedKnob::SoundVolume), "Mixed");
    let steps = undo_steps(&mut studio);
    let before = document(&mut studio);

    slide(&mut studio, PickedKnob::FadeOut, &[0.1, 0.3, 0.2]);
    let changed = pieces(&mut studio);
    assert_eq!(changed.len(), 2);
    let is_long = |fade: Ticks| (fade.to_seconds() - 2.).abs() < 0.2;
    assert!(changed.iter().all(|p| is_long(p.fade_out)), "{changed:?}");
    assert_eq!(selected(&mut studio).len(), 2);
    assert_eq!(undo_steps(&mut studio), steps + 1);
    studio.key("ctrl-z");
    assert_eq!(document(&mut studio).audio, before.audio);
    studio.key("ctrl-shift-z");

    let both = [free(&mut studio, 0), free(&mut studio, 1)];
    select(&mut studio, &both);
    studio.inspector(|i, window, cx| {
        let focus = i.picked_slider(PickedKnob::SoundVolume).focus_handle(cx);
        window.focus(&focus, cx);
    });
    studio.key("tab");
    studio.key("tab");
    studio.key("enter");
    assert!(pieces(&mut studio).iter().all(|p| p.mute));
    assert_eq!(last_step(&mut studio).as_deref(), Some("Mute 2 Sounds"));
    after_the_speed(&mut studio, 5);
    studio.key("enter");
    assert_eq!(pieces(&mut studio), []);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Remove 2 Sounds"));
    assert_eq!(undo_steps(&mut studio), steps + 3);
    studio.end();
}
