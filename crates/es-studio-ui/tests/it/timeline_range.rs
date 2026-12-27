use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, beside, frame, long, on_clip, seek, split};
use crate::timeline_marks::{
    at_speed, frames, on_ruler, range, refused, stored, undo_label, without,
};
use es_media::Encoder;
use es_model::studio::{ExportSize, FrameRate, SourceKind, Ticks};
use es_studio::ops::{ClipAdd, ExportSet, Ref, SourceAdd, Span};
use std::time::{Duration, Instant};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn exported(studio: &mut Studio) -> Ticks {
    studio.export(|e, _, cx| e.set_encoders(vec![Encoder::X264], cx));
    studio.apply([ExportSet {
        size: Some(ExportSize::P720),
        ..ExportSet::default()
    }
    .into()]);
    studio.export(|e, _, cx| {
        assert!(e.can_start(cx));
        e.start(cx);
    });
    let start = Instant::now();
    while studio.export(|e, _, _| e.now().is_some()) {
        assert!(start.elapsed() < Duration::from_secs(60), "the export");
        std::thread::sleep(Duration::from_millis(5));
    }
    let length = studio.export(|e, _, _| {
        assert_eq!(e.failure(), None);
        e.done().unwrap().length
    });
    studio.key("escape");
    length
}

#[test]
fn i_and_o_choose_the_part_to_export_and_alt_x_clears_it() {
    needs_gpu!("i_and_o_choose_the_part_to_export_and_alt_x_clears_it");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 60);
    studio.key("i");
    assert_eq!(range(&mut studio), Some(60..240));
    seek(&mut studio, 119);
    studio.key("o");
    assert_eq!(
        range(&mut studio),
        Some(60..120),
        "the shown frame is in it"
    );
    let steps = undo_label(&mut studio);
    studio.key("i");
    studio.key("ctrl-z");
    studio.key("o");
    assert_eq!(undo_label(&mut studio), steps, "the same again is no step");
    assert_eq!(exported(&mut studio), frames(60));

    seek(&mut studio, 200);
    studio.key("i");
    assert_eq!(range(&mut studio), Some(200..240), "past the end");
    seek(&mut studio, 30);
    studio.key("o");
    assert_eq!(range(&mut studio), Some(0..31), "before the start");
    studio.key("space");
    studio.until("playing past the end", |p| p.frame() > 40);
    studio.key("k");
    studio.key("alt-x");
    assert_eq!(stored(&mut studio), None);
    let steps = undo_label(&mut studio);
    studio.key("alt-x");
    assert_eq!(undo_label(&mut studio), steps);
    studio.key("ctrl-z");
    assert_eq!(range(&mut studio), Some(0..31));
    studio.end();
}

#[test]
fn a_part_over_a_cut_and_a_faster_clip_is_exported_as_it_is_shown() {
    needs_gpu!("a_part_over_a_cut_and_a_faster_clip_is_exported_as_it_is_shown");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), split(120, 30)]);
    seek(&mut studio, 30);
    studio.key("i");
    seek(&mut studio, 179);
    studio.key("o");
    let cut = without(&mut studio, 1);
    studio.apply([cut]);
    assert_eq!(range(&mut studio), Some(30..120), "a cut inside it");
    assert_eq!(refused(&mut studio), None);
    let faster = at_speed(&mut studio, 1, 200);
    studio.apply([faster]);
    assert_eq!(range(&mut studio), Some(30..90));
    seek(&mut studio, 99);
    studio.key("o");
    assert_eq!(range(&mut studio), Some(30..100));
    assert_eq!(exported(&mut studio), frames(70));
    studio.end();
}

#[test]
fn a_part_can_start_in_one_source_and_end_in_another() {
    needs_gpu!("a_part_can_start_in_one_source_and_end_in_another");
    let recording = long(4);
    let mut studio = Studio::open(&recording);
    let second = SourceAdd {
        kind: SourceKind::Imported,
        path: "screen.mkv".into(),
        camera_path: None,
        duration: frames(120),
        width: 160,
        height: 90,
        rotation: 0,
        fps: FrameRate::FPS_30,
        sound_tracks: vec![None],
        r#as: Some("other".into()),
    };
    let clip = ClipAdd {
        range: Span {
            source: Ref::Name("other".into()),
            start: frames(30),
            end: frames(90),
        },
        index: Some(0),
        r#as: None,
    };
    studio.apply([second.into(), clip.into()]);
    seek(&mut studio, 45);
    studio.key("i");
    seek(&mut studio, 79);
    studio.key("o");
    assert_eq!(range(&mut studio), Some(45..80));
    let stored = stored(&mut studio).unwrap();
    assert_ne!(stored.start.source, stored.end.source);
    assert_eq!((stored.start.at, stored.end.at), (frames(75), frames(20)));
    assert_eq!(exported(&mut studio), frames(35));
    studio.end();
}

#[test]
fn a_cut_that_takes_a_point_away_is_told_once() {
    needs_gpu!("a_cut_that_takes_a_point_away_is_told_once");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), split(120, 30)]);
    seek(&mut studio, 90);
    studio.key("i");
    let at = on_clip(&mut studio, 100);
    studio.click(at, NONE);
    studio.key("delete");
    assert_eq!(range(&mut studio), None);
    assert!(stored(&mut studio).is_some(), "an undo brings it back");
    let told = refused(&mut studio).expect("a reason");
    assert!(told.contains("starts"), "{told}");
    studio.pass(Duration::from_secs(6));
    studio.apply([split(20, 30)]);
    assert_eq!(refused(&mut studio), None, "only once");
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    assert_eq!(range(&mut studio), Some(90..240));
    studio.key("ctrl-shift-z");
    assert!(refused(&mut studio).is_some());
    studio.key("ctrl-z");
    assert_eq!(refused(&mut studio), None, "it is no longer so");
    studio.end();
}

#[test]
fn a_handle_drags_an_end_in_one_step() {
    needs_gpu!("a_handle_drags_an_end_in_one_step");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30)]);
    seek(&mut studio, 60);
    studio.key("i");
    seek(&mut studio, 179);
    studio.key("o");
    let steps = undo_label(&mut studio);
    seek(&mut studio, 30);
    let start = beside(on_ruler(&mut studio, 60), -4.);
    studio.press(start);
    for to in [80, 100, 90] {
        let to_x = beside(on_ruler(&mut studio, to), -4.);
        studio.hold(to_x, ALT);
        assert_eq!(range(&mut studio), Some(to..180));
        assert_eq!(frame(&mut studio), to, "its picture is shown");
        assert!(studio.timeline(|t, _| t.slide_label().is_some()));
    }
    let near = beside(on_ruler(&mut studio, 120), -4. + 5.);
    studio.hold(near, NONE);
    assert_eq!(range(&mut studio), Some(120..180), "it snaps to a clip");
    let far = beside(on_ruler(&mut studio, 230), 0.);
    studio.hold(far, ALT);
    assert_eq!(range(&mut studio), Some(179..180), "not past the end");
    studio.hold(near, NONE);
    studio.release(near);
    assert_eq!(frame(&mut studio), 30, "the playhead is where it was");
    studio.key("ctrl-z");
    assert_eq!(range(&mut studio), Some(60..180));
    assert_eq!(undo_label(&mut studio), steps, "one step");

    let end = beside(on_ruler(&mut studio, 180), 4.);
    studio.press(end);
    let to = beside(on_ruler(&mut studio, 200), 4.);
    studio.hold(to, ALT);
    assert_eq!(range(&mut studio), Some(60..200));
    assert_eq!(frame(&mut studio), 199, "the last picture in it");
    studio.key("i");
    studio.key("escape");
    assert_eq!(range(&mut studio), Some(60..180));
    studio.release(to);
    assert_eq!(undo_label(&mut studio), steps);
    assert_eq!(frame(&mut studio), 30);
    studio.end();
}
