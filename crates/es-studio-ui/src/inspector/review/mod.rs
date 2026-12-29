mod reading;
mod view;

pub use reading::LevelReader;

use super::rows::names_of;
use super::{Inspector, Tab, What};
use crate::export::Ended;
use crate::strings::fl;
use es_engine::player::Seek;
use es_model::studio::{SourceId, Ticks, Transcript, WordId};
use es_project::{HeardTrack, heard_tracks};
use es_studio::ops::Batch;
use es_studio::{Part, Silence, TimeMap, fillers, plan_cut, plan_silence, spoken};
use es_ui::components::{InspectorSlider, ValueFormat};
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, ListAlignment, ListState, Pixels, SharedString,
    Subscription, Window, px,
};
use reading::{Heard, Reading, from_the_files};
use std::collections::HashMap;
use std::ops::RangeInclusive;

const LEAD: Ticks = Ticks::from_millis(1000);
const HUNDREDTHS: f64 = 100.;
/// The agent's command takes longer ones, which a slider this wide cannot be set to finely.
const LONGEST: f64 = 3.;
const MOST_KEPT: f64 = 1.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sought {
    Silences,
    Fillers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SilenceKnob {
    Level,
    Length,
    Kept,
}

impl SilenceKnob {
    const ALL: [SilenceKnob; 3] = [Self::Level, Self::Length, Self::Kept];

    fn label(self) -> String {
        match self {
            Self::Level => fl!("studio-silence-level"),
            Self::Length => fl!("studio-silence-length"),
            Self::Kept => fl!("studio-silence-kept"),
        }
    }

    fn range(self) -> RangeInclusive<f64> {
        match self {
            Self::Level => {
                let (least, most) = Silence::THRESHOLDS_DB.into_inner();
                f64::from(least)..=f64::from(most)
            }
            Self::Length => Silence::LENGTHS.start().to_seconds()..=LONGEST,
            Self::Kept => Silence::KEPT.start().to_seconds()..=MOST_KEPT,
        }
    }

    fn format(self) -> ValueFormat {
        match self {
            Self::Level => ValueFormat::decibels(),
            Self::Length | Self::Kept => ValueFormat::seconds().digits(2),
        }
    }

    fn read(self, ask: &Silence) -> f64 {
        match self {
            Self::Level => f64::from(ask.threshold_db),
            Self::Length => ask.min.to_seconds(),
            Self::Kept => ask.keep.to_seconds(),
        }
    }

    fn write(self, ask: &mut Silence, value: f64) {
        let time = Ticks::from_seconds((value * HUNDREDTHS).round() / HUNDREDTHS);
        match self {
            Self::Level => ask.threshold_db = value.round() as i32,
            Self::Length => ask.min = time.unwrap_or(ask.min),
            Self::Kept => ask.keep = time.unwrap_or(ask.keep),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoundPlace {
    pub part: Part,
    pub words: SharedString,
    pub is_ticked: bool,
}

impl FoundPlace {
    fn frames(&self) -> i64 {
        self.part.frames.end - self.part.frames.start
    }

    fn overlaps(&self, other: &Part) -> bool {
        let (a, b) = (&self.part.span, &other.span);
        self.part.source == other.source && a.start < b.end && b.start < a.end
    }
}

struct Review {
    sought: Sought,
    rev: u64,
    frames: i64,
    places: Vec<FoundPlace>,
    /// Kept by their place in the source, so that they stay unticked when it is looked again.
    unticked: Vec<Part>,
    current: usize,
    heard: Option<(Vec<HeardTrack>, Heard)>,
    left_out: String,
}

impl Review {
    fn ticked(&self) -> impl DoubleEndedIterator<Item = &FoundPlace> {
        self.places.iter().filter(|place| place.is_ticked)
    }

    fn shorter(&self) -> i64 {
        self.ticked().map(FoundPlace::frames).sum()
    }

    fn takes_all(&self) -> bool {
        !self.places.is_empty() && self.shorter() >= self.frames
    }

    fn tick(&mut self, at: usize, on: bool) {
        let Some(place) = self.places.get_mut(at) else {
            return;
        };
        place.is_ticked = on;
        if on {
            self.unticked.retain(|part| !place.overlaps(part));
        } else {
            self.unticked.push(place.part.clone());
        }
    }
}

pub(super) struct Tidy {
    ask: Silence,
    reader: LevelReader,
    review: Option<Review>,
    said: Option<(SharedString, u64)>,
    sliders: [Entity<InspectorSlider>; SilenceKnob::ALL.len()],
    list: ListState,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Tidy {
    pub fn new(window: &mut Window, cx: &mut Context<Inspector>) -> Self {
        let ask = Silence::default();
        let mut subscriptions = Vec::new();
        let sliders = SilenceKnob::ALL.map(|knob| {
            let (slider, slid) = Inspector::slider_for(
                What::Silence(knob),
                knob.label(),
                knob.read(&ask),
                knob.range(),
                knob.format(),
                window,
                cx,
            );
            subscriptions.push(slid);
            slider
        });
        Tidy {
            ask,
            reader: from_the_files(),
            review: None,
            said: None,
            sliders,
            list: ListState::new(1, ListAlignment::Top, px(200.)).measure_all(),
            focus: cx.focus_handle().tab_stop(true),
            _subscriptions: subscriptions,
        }
    }
}

fn texts(transcript: &Transcript) -> HashMap<WordId, &str> {
    let segments = transcript.sources.iter().flat_map(|s| &s.segments);
    let words = segments.flat_map(|s| &s.words);
    words.map(|w| (w.id, w.text.trim())).collect()
}

impl Inspector {
    pub fn set_level_reader(&mut self, reader: LevelReader) {
        self.tidy.reader = reader;
    }

    pub fn silence_slider(&self, knob: SilenceKnob) -> &Entity<InspectorSlider> {
        &self.tidy.sliders[knob as usize]
    }

    pub fn sought(&self) -> Option<Sought> {
        self.tidy.review.as_ref().map(|review| review.sought)
    }

    pub fn found_places(&self) -> &[FoundPlace] {
        let review = self.tidy.review.as_ref();
        review.map_or(&[], |review| &review.places)
    }

    pub fn place_bounds(&self, at: usize) -> Option<Bounds<Pixels>> {
        self.tidy.list.bounds_for_item(at + 1)
    }

    pub fn sound_read(&self) -> Option<f64> {
        match &self.tidy.review.as_ref()?.heard {
            Some((_, Heard::Reading(reading))) => Some(reading.done),
            _ => None,
        }
    }

    pub fn find_places(&mut self, sought: Sought, cx: &mut Context<Self>) {
        self.tidy.said = None;
        self.tidy.list.reset(1);
        self.tidy.review = Some(Review {
            sought,
            rev: 0,
            frames: 0,
            places: Vec::new(),
            unticked: Vec::new(),
            current: 0,
            heard: None,
            left_out: String::new(),
        });
        self.look_again(cx);
    }

    /// Resolves once nothing of the reading is left.
    pub fn close_review(&mut self, cx: &mut Context<Self>) -> Option<Ended> {
        let review = self.tidy.review.take()?;
        self.mark_places(cx);
        cx.notify();
        match &review.heard {
            Some((_, Heard::Reading(reading))) => Some(reading.ended.clone()),
            _ => None,
        }
    }

    pub(super) fn mark_places(&self, cx: &mut Context<Self>) {
        let places = self.found_places().iter();
        let places = places.map(|p| (p.part.frames.clone(), p.is_ticked));
        let places = places.filter(|_| self.tab == Tab::Audio).collect();
        self.timeline
            .update(cx, |timeline, cx| timeline.mark_places(places, cx));
    }

    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let Some(mut review) = self.tidy.review.take() else {
            return;
        };
        let records = self.playback.read(cx).records().cloned();
        let transcript = records.as_ref().and_then(|r| r.transcript.as_ref());
        let words = transcript.map_or_else(Vec::new, |t| spoken(&document, t));
        let mut left_out: Vec<SourceId> = Vec::new();
        let cuts = match review.sought {
            Sought::Fillers => transcript.map(|transcript| {
                let found = fillers(transcript, None);
                left_out = found.other_language;
                plan_cut(&document, &words, &found.words).cuts
            }),
            Sought::Silences => {
                let (tracks, without) = heard_tracks(&document);
                left_out = without;
                let is_same = |(of, _): &(Vec<_>, _)| *of == tracks;
                if !review.heard.as_ref().is_some_and(is_same) {
                    review.heard = (!tracks.is_empty()).then(|| {
                        let dir = self.session.read(cx).dir().to_path_buf();
                        let reader = self.tidy.reader.clone();
                        let reading = Reading::start(reader, dir, tracks.clone(), cx);
                        (tracks, Heard::Reading(reading))
                    });
                }
                match &review.heard {
                    Some((_, Heard::Read(levels))) => {
                        Some(plan_silence(&document, levels, &words, &self.tidy.ask))
                    }
                    _ => None,
                }
            }
        };
        left_out.retain(|id| document.clips.iter().any(|c| c.span.source == *id));
        let texts = transcript.map(texts).unwrap_or_default();
        let parts = es_studio::review(&document, &words, &cuts.unwrap_or_default());
        let places = parts.into_iter().map(|part| {
            let words = part.words.iter().filter_map(|id| texts.get(id).copied());
            let words: Vec<&str> = words.filter(|text| !text.is_empty()).collect();
            let mut place = FoundPlace {
                words: words.join(" ").into(),
                part,
                is_ticked: false,
            };
            place.is_ticked = !review.unticked.iter().any(|part| place.overlaps(part));
            place
        });
        review.places = places.collect();
        review.left_out = names_of(&document, &left_out);
        review.rev = document.rev;
        review.frames = TimeMap::new(&document).frames();
        review.current = review.current.min(review.places.len().saturating_sub(1));
        let listed = self.tidy.list.item_count();
        if listed != review.places.len() + 1 {
            self.tidy.list.splice(1..listed, review.places.len());
        }
        self.tidy.review = Some(review);
        self.mark_places(cx);
        cx.notify();
    }

    fn sound_is_read_to(&mut self, done: f64, cx: &mut Context<Self>) {
        let review = self.tidy.review.as_mut();
        if let Some((_, Heard::Reading(reading))) = review.and_then(|r| r.heard.as_mut()) {
            reading.done = done;
            cx.notify();
        }
    }

    fn sound_was_read(&mut self, heard: Heard, cx: &mut Context<Self>) {
        let review = self.tidy.review.as_mut();
        if let Some((_, now)) = review.and_then(|r| r.heard.as_mut()) {
            *now = heard;
            self.look_again(cx);
        }
    }

    pub(super) fn slide_silence(&mut self, knob: SilenceKnob, value: f64, cx: &mut Context<Self>) {
        knob.write(&mut self.tidy.ask, value);
        self.look_again(cx);
    }

    pub fn tick(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(review) = &mut self.tidy.review {
            let is_ticked = review.places.get(at).is_some_and(|place| place.is_ticked);
            review.tick(at, !is_ticked);
            self.mark_places(cx);
            cx.notify();
        }
    }

    pub fn tick_all(&mut self, cx: &mut Context<Self>) {
        if let Some(review) = &mut self.tidy.review {
            let on = review.ticked().count() < review.places.len();
            for at in 0..review.places.len() {
                review.tick(at, on);
            }
            self.mark_places(cx);
            cx.notify();
        }
    }

    /// To a second before it, to hear what the cut will join.
    pub fn go_to_place(&mut self, at: usize, plays: bool, cx: &mut Context<Self>) {
        let (Some(document), Some(review)) = (self.document(cx), &mut self.tidy.review) else {
            return;
        };
        let Some(place) = review.places.get(at) else {
            return;
        };
        let start = place.part.frames.start - document.fps.nearest_frame(LEAD);
        review.current = at;
        // With the first one the values above it come back into view.
        self.tidy
            .list
            .scroll_to_reveal_item(if at == 0 { 0 } else { at + 1 });
        self.playback.update(cx, |playback, cx| {
            playback.seek(start.max(0), Seek::Exact, cx);
            if plays {
                playback.play(cx);
            }
        });
        cx.notify();
    }

    pub fn remove_places(&mut self, cx: &mut Context<Self>) {
        let (Some(document), Some(review)) = (self.document(cx), &self.tidy.review) else {
            return;
        };
        let cuts: Vec<_> = review
            .ticked()
            .map(|p| p.part.frames.clone())
            .rev()
            .collect();
        if cuts.is_empty() || review.takes_all() {
            return;
        }
        let shorter = view::length(document.fps.frame_start(review.shorter()));
        let (step, said) = match review.sought {
            Sought::Silences => (
                fl!("studio-step-silences"),
                fl!(
                    "studio-silences-removed",
                    places = cuts.len(),
                    length = shorter
                ),
            ),
            Sought::Fillers => (
                fl!("studio-step-fillers"),
                fl!(
                    "studio-fillers-removed",
                    places = cuts.len(),
                    length = shorter
                ),
            ),
        };
        let batch = Batch {
            label: Some(step),
            base_rev: Some(review.rev),
            ..Batch::cutting(&document, &cuts)
        };
        self.end_run(cx);
        let now = self.playback.read(cx).frame();
        let gone = cuts.iter().map(|cut| cut.end.min(now) - cut.start);
        let kept = now - gone.filter(|frames| *frames > 0).sum::<i64>();
        match self.session.update(cx, |s, cx| s.apply(&batch, cx)) {
            Ok(answer) => {
                self.close_review(cx);
                self.tidy.said = Some((said.into(), answer.rev));
                self.timeline
                    .update(cx, |timeline, cx| timeline.go_after_an_edit(kept, cx));
            }
            Err(error) => {
                tracing::info!(%error, "the places are looked for again");
                self.look_again(cx);
            }
        }
    }

    pub fn said_of_removal(&self, cx: &App) -> Option<SharedString> {
        let (words, rev) = self.tidy.said.clone()?;
        (self.document(cx)?.rev == rev).then_some(words)
    }

    pub fn focus_places(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.tidy.focus, cx);
    }
}
