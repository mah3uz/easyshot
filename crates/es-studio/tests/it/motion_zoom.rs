use es_model::recording::PressPhase;
use es_model::streams::{ClickRecord, KeyName, KeyRecord, Modifier, PointerRecord};
use es_model::studio::*;
use es_studio::TimeMap;
use es_studio::motion::{TYPING_SPEED, TypingSuggestions, ZoomStrength, auto_zoom, suggest_typing};

const SOURCE: u32 = 1;

pub fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

pub fn source() -> SourceId {
    use es_model::studio::ItemId;
    SourceId::from_number(SOURCE.into())
}

pub fn document(duration: i64) -> EditDocument {
    let mut doc = EditDocument::default();
    doc.sources.push(Source {
        id: source(),
        kind: SourceKind::Recorded,
        path: "screen.mkv".into(),
        camera_path: None,
        duration: ms(duration),
        width: 1920,
        height: 1080,
        rotation: 0,
        fps: FrameRate::FPS_60,
        offsets: Offsets::default(),
    });
    doc.fps = FrameRate::FPS_60;
    let clip = doc.next_id.mint();
    doc.clips.push(Clip::new(clip, span(0, duration)));
    doc
}

pub fn span(start: i64, end: i64) -> SourceSpan {
    SourceSpan {
        source: source(),
        start: ms(start),
        end: ms(end),
    }
}

pub fn press(t: i64, x: f64, y: f64) -> ClickRecord {
    ClickRecord {
        t: ms(t),
        x: Some(x),
        y: Some(y),
        button: 0,
        phase: PressPhase::Down,
    }
}

pub fn release(t: i64, x: f64, y: f64) -> ClickRecord {
    ClickRecord {
        phase: PressPhase::Up,
        ..press(t, x, y)
    }
}

pub fn point(t: i64, x: f64, y: f64) -> PointerRecord {
    PointerRecord {
        t: ms(t),
        x,
        y,
        shape: None,
    }
}

pub fn key(t: i64, mods: &[Modifier], key: KeyName) -> KeyRecord {
    KeyRecord::new(ms(t), mods.to_vec(), key).expect("a key that may be stored")
}

fn zooms(doc: &EditDocument, clicks: &[ClickRecord], existing: &[ZoomCue]) -> Vec<SourceSpan> {
    let mut ids = doc.next_id;
    auto_zoom(
        source(),
        doc.sources[0].duration,
        clicks,
        &TimeMap::new(doc),
        existing,
        ZoomStrength::Balanced,
        &mut ids,
    )
    .iter()
    .map(|c| c.span)
    .collect()
}

#[test]
fn a_cue_starts_before_its_click_and_stays_after_it() {
    let doc = document(60_000);
    assert_eq!(
        zooms(&doc, &[press(10_000, 0.5, 0.5)], &[]),
        [span(9700, 12_500)]
    );
    assert_eq!(zooms(&doc, &[press(100, 0.5, 0.5)], &[]), [span(0, 2600)]);
}

#[test]
fn cues_no_more_than_two_and_a_half_seconds_apart_are_one() {
    let doc = document(60_000);
    let near = [press(10_000, 0.5, 0.5), press(15_300, 0.5, 0.5)];
    assert_eq!(zooms(&doc, &near, &[]), [span(9700, 17_800)]);
    let far = [press(10_000, 0.5, 0.5), press(15_301, 0.5, 0.5)];
    assert_eq!(zooms(&doc, &far, &[]).len(), 2);
}

#[test]
fn a_drag_is_covered_until_a_second_after_it_ends() {
    let doc = document(60_000);
    let drag = [press(10_000, 0.5, 0.5), release(14_000, 0.6, 0.6)];
    assert_eq!(zooms(&doc, &drag, &[]), [span(9700, 15_000)]);
}

#[test]
fn the_end_of_the_recording_is_left_alone() {
    let doc = document(20_000);
    assert_eq!(zooms(&doc, &[press(19_001, 0.5, 0.5)], &[]), []);
    assert_eq!(
        zooms(&doc, &[press(18_000, 0.5, 0.5)], &[]),
        [span(17_700, 19_200)]
    );
    assert_eq!(
        zooms(&doc, &[press(19_000, 0.5, 0.5)], &[]),
        [span(18_700, 19_200)]
    );
}

#[test]
fn a_cue_shorter_than_half_a_second_is_not_made() {
    let doc = document(60_000);
    let mut manual = ZoomCue::new(
        ItemId::from_number(9),
        span(10_199, 30_000),
        CueOrigin::Manual,
    );
    let click = [press(10_000, 0.5, 0.5)];
    assert_eq!(zooms(&doc, &click, std::slice::from_ref(&manual)), []);
    manual.span = span(10_200, 30_000);
    assert_eq!(zooms(&doc, &click, &[manual]), [span(9700, 10_200)]);
}

#[test]
fn locked_and_manual_cues_are_kept_clear_and_unlocked_automatic_ones_are_not() {
    let doc = document(60_000);
    let clicks = [press(10_000, 0.5, 0.5), press(14_000, 0.5, 0.5)];
    let mut cue = ZoomCue::new(
        ItemId::from_number(9),
        span(11_000, 12_000),
        CueOrigin::Auto,
    );
    assert_eq!(
        zooms(&doc, &clicks, std::slice::from_ref(&cue)),
        [span(9700, 16_500)]
    );
    let cut_around = [span(9700, 11_000), span(12_000, 16_500)];
    cue.locked = true;
    assert_eq!(zooms(&doc, &clicks, std::slice::from_ref(&cue)), cut_around);
    cue.locked = false;
    cue.origin = CueOrigin::Manual;
    assert_eq!(zooms(&doc, &clicks, &[cue]), cut_around);
}

#[test]
fn a_click_that_was_cut_away_zooms_nothing() {
    let mut doc = document(60_000);
    doc.clips[0].span = span(20_000, 60_000);
    assert_eq!(zooms(&doc, &[press(10_000, 0.5, 0.5)], &[]), []);
}

#[test]
fn the_strength_sets_the_scale_and_each_cue_gets_its_own_id() {
    let doc = document(60_000);
    let clicks = [press(10_000, 0.5, 0.5), press(30_000, 0.5, 0.5)];
    let map = TimeMap::new(&doc);
    for (strength, scale) in [
        (ZoomStrength::Gentle, 1.4),
        (ZoomStrength::Balanced, 1.8),
        (ZoomStrength::Intense, 2.5),
    ] {
        let mut ids = doc.next_id;
        let cues = auto_zoom(source(), ms(60_000), &clicks, &map, &[], strength, &mut ids);
        assert!(
            cues.iter()
                .all(|c| c.scale == scale && c.origin == CueOrigin::Auto)
        );
        assert!(cues.len() == 2 && cues[0].id != cues[1].id);
        assert_eq!(ids.next_number(), doc.next_id.next_number() + 2);
    }
}

fn typed(from: i64, every: i64, count: i64) -> Vec<KeyRecord> {
    (0..count)
        .map(|i| key(from + i * every, &[], KeyName::Backspace))
        .collect()
}

fn suggestions(doc: &EditDocument, keys: &[KeyRecord]) -> TypingSuggestions {
    let pointer = [point(0, 0.2, 0.3)];
    suggest_typing(
        source(),
        ms(60_000),
        keys,
        &pointer,
        &TimeMap::new(doc),
        &[],
    )
}

#[test]
fn a_stretch_of_typing_suggests_a_zoom_on_the_pointer_and_a_long_one_a_speed_up() {
    let doc = document(60_000);
    let short = suggestions(&doc, &typed(10_000, 1000, 3));
    assert_eq!(short.zooms.len(), 1);
    assert_eq!(short.zooms[0].span, span(9700, 13_500));
    assert_eq!(short.zooms[0].focus, ZoomFocus::Pinned { x: 0.2, y: 0.3 });
    assert_eq!(short.speed_ups, []);
    assert_eq!(
        suggestions(&doc, &typed(10_000, 1001, 3)),
        TypingSuggestions::default()
    );
    assert_eq!(
        suggestions(&doc, &typed(10_000, 500, 2)),
        TypingSuggestions::default()
    );
    let long = suggestions(&doc, &typed(10_000, 1000, 4));
    assert_eq!(long.speed_ups, [span(10_000, 13_000)]);
    assert_eq!(TYPING_SPEED, 200);
    let shortcuts: Vec<KeyRecord> = (0..8)
        .map(|i| key(10_000 + i * 500, &[Modifier::Ctrl], KeyName::Z))
        .collect();
    assert_eq!(suggestions(&doc, &shortcuts), TypingSuggestions::default());
}

#[test]
fn close_stretches_suggest_one_zoom_and_an_existing_cue_suppresses_it() {
    let doc = document(60_000);
    let mut keys = typed(10_000, 500, 3);
    keys.extend(typed(12_500, 500, 3));
    assert_eq!(suggestions(&doc, &keys).zooms[0].span, span(9700, 15_000));
    let cue = ZoomCue::new(ItemId::from_number(9), span(9000, 10_000), CueOrigin::Auto);
    let found = suggest_typing(
        source(),
        ms(60_000),
        &keys,
        &[],
        &TimeMap::new(&doc),
        &[cue],
    );
    assert!(found.zooms.iter().all(|z| z.span.start >= ms(10_000)));
}
