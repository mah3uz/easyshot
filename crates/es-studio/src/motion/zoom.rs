use crate::TimeMap;
use es_model::recording::PressPhase;
use es_model::streams::{ClickRecord, KeyRecord, Modifier, PointerRecord};
use es_model::studio::{
    CueOrigin, IdCounter, SourceId, SourceSpan, SourceTime, Speed, Ticks, ZoomCue, ZoomFocus,
};

const PRE_ROLL: Ticks = Ticks::from_millis(300);
const POST_ROLL: Ticks = Ticks::from_millis(2500);
const MERGE_GAP: Ticks = Ticks::from_millis(2500);
const AFTER_RELEASE: Ticks = Ticks::from_millis(1000);
const IGNORE_LAST: Ticks = Ticks::from_millis(1000);
const END_CLAMP: Ticks = Ticks::from_millis(800);
const MIN_CUE: Ticks = Ticks::from_millis(500);

const TYPING_GAP: Ticks = Ticks::from_millis(1000);
const TYPING_KEYS: usize = 3;
const TYPING_TAIL: Ticks = Ticks::from_millis(1500);
const SPEED_UP_FROM: Ticks = Ticks::from_millis(3000);
pub const TYPING_SPEED: u32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZoomStrength {
    Gentle,
    #[default]
    Balanced,
    Intense,
}

impl ZoomStrength {
    pub fn scale(self) -> f64 {
        match self {
            ZoomStrength::Gentle => 1.4,
            ZoomStrength::Balanced => ZoomCue::DEFAULT_SCALE,
            ZoomStrength::Intense => 2.5,
        }
    }
}

fn kept(map: &TimeMap, source: SourceId, at: Ticks) -> bool {
    map.frames_of(SourceTime { source, at }).next().is_some()
}

/// New cues for one source; they replace its unlocked automatic ones. Records are in time order.
pub fn auto_zoom(
    source: SourceId,
    duration: Ticks,
    clicks: &[ClickRecord],
    map: &TimeMap,
    existing: &[ZoomCue],
    strength: ZoomStrength,
    ids: &mut IdCounter,
) -> Vec<ZoomCue> {
    let mut wanted: Vec<(Ticks, Ticks)> = Vec::new();
    for (i, click) in clicks.iter().enumerate() {
        if click.phase != PressPhase::Down
            || click.t > duration - IGNORE_LAST
            || !kept(map, source, click.t)
        {
            continue;
        }
        let released = clicks[i + 1..]
            .iter()
            .find(|c| c.button == click.button && c.phase == PressPhase::Up)
            .map_or(click.t, |c| c.t);
        let start = (click.t - PRE_ROLL).max(Ticks::ZERO);
        let end = (click.t + POST_ROLL).max(released + AFTER_RELEASE);
        match wanted.last_mut() {
            Some(last) if start <= last.1 + MERGE_GAP => last.1 = last.1.max(end),
            _ => wanted.push((start, end)),
        }
    }
    let mut blocked: Vec<SourceSpan> = existing
        .iter()
        .filter(|c| c.span.source == source && (c.locked || c.origin == CueOrigin::Manual))
        .map(|c| c.span)
        .collect();
    blocked.sort_by_key(|s| s.start);

    let mut cues = Vec::new();
    let mut add = |start: Ticks, end: Ticks| {
        if end - start >= MIN_CUE {
            let span = SourceSpan { source, start, end };
            let mut cue = ZoomCue::new(ids.mint(), span, CueOrigin::Auto);
            cue.scale = strength.scale();
            cues.push(cue);
        }
    };
    for (mut start, end) in wanted {
        let end = end.min(duration - END_CLAMP);
        for span in &blocked {
            if span.end > start && span.start < end {
                add(start, span.start);
                start = span.end;
            }
        }
        add(start, end);
    }
    cues
}

pub(crate) fn typing_stretches(keys: &[KeyRecord]) -> Vec<(Ticks, Ticks)> {
    let mut runs: Vec<(Ticks, Ticks, usize)> = Vec::new();
    for key in keys.iter().filter(|k| !is_shortcut(k)) {
        match runs.last_mut() {
            Some(run) if key.t() - run.1 <= TYPING_GAP => {
                run.1 = key.t();
                run.2 += 1;
            }
            _ => runs.push((key.t(), key.t(), 1)),
        }
    }
    runs.into_iter()
        .filter(|run| run.2 >= TYPING_KEYS)
        .map(|run| (run.0, run.1))
        .collect()
}

pub(crate) fn is_shortcut(key: &KeyRecord) -> bool {
    key.mods().iter().any(|m| *m != Modifier::Shift)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomSuggestion {
    pub span: SourceSpan,
    pub focus: ZoomFocus,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TypingSuggestions {
    pub zooms: Vec<ZoomSuggestion>,
    pub speed_ups: Vec<SourceSpan>,
}

pub fn suggest_typing(
    source: SourceId,
    duration: Ticks,
    keys: &[KeyRecord],
    pointer: &[PointerRecord],
    map: &TimeMap,
    existing: &[ZoomCue],
) -> TypingSuggestions {
    let mut found = TypingSuggestions::default();
    let normal = Speed::NORMAL.percent();
    for (first, last) in typing_stretches(keys) {
        if !kept(map, source, first) {
            continue;
        }
        let span = SourceSpan {
            source,
            start: (first - PRE_ROLL).max(Ticks::ZERO),
            end: (last + TYPING_TAIL).min(duration),
        };
        let taken = existing
            .iter()
            .any(|c| c.span.source == source && c.span.start < span.end && span.start < c.span.end);
        let joined = found.zooms.last_mut().filter(|z| span.start <= z.span.end);
        if let Some(previous) = joined.filter(|_| !taken) {
            previous.span.end = span.end;
        } else if !taken && span.length() >= MIN_CUE {
            let at = pointer.partition_point(|p| p.t <= first).checked_sub(1);
            let focus = at.map_or(ZoomFocus::Smart, |i| ZoomFocus::Pinned {
                x: pointer[i].x,
                y: pointer[i].y,
            });
            found.zooms.push(ZoomSuggestion { span, focus });
        }
        let sped = map.clips().iter().any(|c| {
            c.span.source == source
                && c.span.contains(SourceTime { source, at: first })
                && c.speed.percent() > normal
        });
        if last - first >= SPEED_UP_FROM && !sped {
            found.speed_ups.push(SourceSpan {
                source,
                start: first,
                end: last,
            });
        }
    }
    found
}
