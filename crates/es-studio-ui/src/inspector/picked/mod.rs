mod clip;
mod image;
mod sound;
mod zoom;

use super::audio::row_of_track;
use super::rows::{column, note, title};
use super::{Inspector, Knob, Tab, What, follow};
use crate::strings::fl;
use crate::timeline::kinds::sounds::freed;
use crate::timeline::kinds::{PieceKind, clips};
use crate::timeline::{Incoming, Seen, SettingsWanted, Sound};
use crate::{Changes, Item};
use es_model::studio::{ClipId, Ducking, EditDocument, SoundTrack, Speed, ZoomCue};
use es_studio::ops::Op;
use es_ui::components::{ButtonKind, EditorButton, InspectorSlider, Tip, ValueFormat};
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Styled, Subscription, Window, div, px,
};
use std::ops::RangeInclusive;
use std::path::Path;

impl EventEmitter<Incoming> for Inspector {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickedKnob {
    ZoomAmount,
    SoundVolume,
    FadeIn,
    FadeOut,
    SoundSpeed,
    HowMuchQuieter,
    ClipSpeed,
}

struct Looks {
    label: String,
    step: String,
    default: f64,
    range: RangeInclusive<f64>,
    format: ValueFormat,
}

const LONGEST_FADE: f64 = 10.;

impl PickedKnob {
    const ALL: [PickedKnob; 7] = [
        PickedKnob::ZoomAmount,
        PickedKnob::SoundVolume,
        PickedKnob::FadeIn,
        PickedKnob::FadeOut,
        PickedKnob::SoundSpeed,
        PickedKnob::HowMuchQuieter,
        PickedKnob::ClipSpeed,
    ];

    fn looks(self) -> Looks {
        let fade = |label, step| Looks {
            label,
            step,
            default: 0.,
            range: 0.0..=LONGEST_FADE,
            format: ValueFormat::seconds().digits(1),
        };
        match self {
            PickedKnob::ZoomAmount => Looks {
                label: Knob::ZoomAmount.label(),
                step: Knob::ZoomAmount.step(),
                default: ZoomCue::DEFAULT_SCALE,
                range: Knob::ZoomAmount.range(),
                format: Knob::ZoomAmount.format(),
            },
            PickedKnob::SoundVolume => Looks {
                label: fl!("studio-sound-volume"),
                step: fl!("studio-step-volume"),
                default: 1.,
                range: 0.0..=SoundTrack::MAX_VOLUME,
                format: ValueFormat::percent(),
            },
            PickedKnob::FadeIn => fade(fl!("studio-sound-fade-in"), fl!("studio-step-fade-in")),
            PickedKnob::FadeOut => fade(fl!("studio-sound-fade-out"), fl!("studio-step-fade-out")),
            PickedKnob::HowMuchQuieter => Looks {
                label: fl!("studio-sound-how-much"),
                step: fl!("studio-step-sound-how-much"),
                default: sound::taken(&Ducking::default()),
                range: 0.0..=0.95,
                format: ValueFormat::percent(),
            },
            PickedKnob::SoundSpeed | PickedKnob::ClipSpeed => {
                let [slowest, .., fastest] = Speed::PRESETS;
                Looks {
                    label: fl!("studio-menu-speed"),
                    step: fl!("studio-step-speed"),
                    default: 1.,
                    range: times(slowest)..=times(fastest),
                    format: ValueFormat::magnification(2).step(0.05),
                }
            }
        }
    }
}

fn times(speed: Speed) -> f64 {
    f64::from(speed.percent()) / 100.
}

fn tab_of(item: Item) -> Option<Tab> {
    let tab = PieceKind::of(item).map(tab_with);
    tab.filter(|tab| tab.is_for().is_none())
}

fn tab_with(kind: PieceKind) -> Tab {
    match kind {
        PieceKind::Clips => Tab::Clip,
        PieceKind::Images => Tab::Image,
        PieceKind::Zooms => Tab::Zoom,
        PieceKind::Sounds => Tab::Audio,
    }
}

fn header(words: String, file: Option<(String, &Path)>, t: &Tokens) -> AnyElement {
    let file = file.map(|(name, path)| {
        note(name, t)
            .id("picked-file")
            .truncate()
            .tip(path.display().to_string())
    });
    column(px(2.))
        .child(title(words, t))
        .children(file)
        .into_any_element()
}

fn named(path: &Path) -> (String, &Path) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    (name.into_owned(), path)
}

fn mute_name(muted: usize, all: usize) -> String {
    if (1..all).contains(&muted) {
        fl!("studio-sound-some-muted", muted = muted, sounds = all)
    } else {
        fl!("studio-sound-mute")
    }
}

fn buttons(first: Option<EditorButton>, last: EditorButton) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(first)
        .child(last)
        .into_any_element()
}

pub(super) struct Picked {
    items: Vec<Item>,
    sounds: Vec<Sound>,
    before: Vec<Sound>,
    clips: Vec<ClipId>,
    images: Vec<Item>,
    seen: Option<Seen>,
    sliders: [Entity<InspectorSlider>; PickedKnob::ALL.len()],
    _subscriptions: Vec<Subscription>,
}

impl Picked {
    pub fn new(window: &mut Window, cx: &mut Context<Inspector>) -> Self {
        let mut subscriptions = Vec::new();
        let sliders = PickedKnob::ALL.map(|knob| {
            let looks = knob.looks();
            let (slider, slid) = Inspector::slider_for(
                What::Picked(knob),
                looks.label,
                looks.default,
                looks.range,
                looks.format,
                window,
                cx,
            );
            subscriptions.push(slid);
            slider
        });
        Picked {
            items: Vec::new(),
            sounds: Vec::new(),
            before: Vec::new(),
            clips: Vec::new(),
            images: Vec::new(),
            seen: None,
            sliders,
            _subscriptions: subscriptions,
        }
    }

    fn values(&self, knob: PickedKnob, doc: &EditDocument) -> Vec<f64> {
        if knob == PickedKnob::ZoomAmount {
            let items = self.items.iter();
            return items.filter_map(|item| zoom::amount(*item, doc)).collect();
        }
        if knob == PickedKnob::ClipSpeed {
            let clips = clips::chosen(doc, &self.clips).into_iter();
            return clips.map(|clip| times(clip.speed_percent)).collect();
        }
        let sounds = self.sounds.iter();
        sounds.map(|sound| sound::read(knob, sound)).collect()
    }

    fn is_on(&self, knob: PickedKnob, doc: &EditDocument) -> bool {
        match knob {
            PickedKnob::ZoomAmount => doc.zoom.enabled,
            PickedKnob::ClipSpeed => true,
            PickedKnob::SoundVolume => self.sounds.iter().any(|s| !s.is_muted),
            PickedKnob::HowMuchQuieter => self.sounds.iter().all(Sound::is_quieter),
            // A sound that its clip silences cannot be freed.
            _ => self.sounds.iter().all(|s| !s.is_silenced_by_clip),
        }
    }

    fn ops(&self, knob: PickedKnob, value: f64) -> Vec<Op> {
        if knob == PickedKnob::ZoomAmount {
            let set = |item: &Item| zoom::set(*item, |set| set.scale = Some(value));
            return self.items.iter().filter_map(set).collect();
        }
        let sounds = self.before.iter();
        sounds.flat_map(|s| sound::set(knob, s, value)).collect()
    }

    fn slider(&self, knob: PickedKnob) -> &Entity<InspectorSlider> {
        &self.sliders[knob as usize]
    }
}

impl Inspector {
    pub fn picked_slider(&self, knob: PickedKnob) -> &Entity<InspectorSlider> {
        self.picked.slider(knob)
    }

    fn selected_items(&self, cx: &Context<Self>) -> Vec<Item> {
        let selection = self.session.read(cx).selection().iter().copied();
        selection.filter(|item| tab_of(*item).is_some()).collect()
    }

    pub(crate) fn show_picked(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.picked.items.first().copied().and_then(tab_of) {
            self.show(tab, cx);
            self.scroll_to_top();
            cx.notify();
        }
    }

    pub(crate) fn show_settings(&mut self, wanted: &SettingsWanted, cx: &mut Context<Self>) {
        let tab = tab_with(wanted.kind);
        let tab = if self.is_there(tab, cx) {
            tab
        } else {
            Tab::Background
        };
        self.show(tab, cx);
        self.scroll_to_top();
        let document = self.document(cx);
        let track = document.zip(wanted.track);
        if let Some(at) = track.and_then(|(doc, track)| row_of_track(&doc, track)) {
            let row = at + usize::from(self.why_not(cx).is_some());
            self.scroll.scroll_to_item(row);
        }
        cx.notify();
    }

    pub(super) fn slide_picked(&mut self, knob: PickedKnob, value: f64, cx: &mut Context<Self>) {
        let what = What::Picked(knob);
        if !self.goes_on(what, cx) {
            self.picked.before = self.picked.sounds.clone();
        }
        let ops = self.picked.ops(knob, value);
        self.keep_changing(what, knob.looks().step, ops, cx);
        self.pick_freed(cx);
    }

    /// A tied sound that a change has freed is another item, which stays selected in its place.
    fn pick_freed(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let before: Vec<Item> = self.picked.before.iter().map(|s| s.item).collect();
        let now = freed(&before, &document);
        if now == before {
            return;
        }
        self.session.update(cx, |session, cx| {
            let others = session.selection().iter().copied();
            let all: Vec<Item> = others.chain(now).collect();
            session.select(all, cx);
        });
        self.picked.items = self.selected_items(cx);
    }

    pub(super) fn selection_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (items, clips) = (self.selected_items(cx), self.selected_clips(cx));
        let images = self.timeline.read(cx).selected_images(cx);
        let has_same_items = items == self.picked.items;
        if has_same_items && (&clips, &images) == (&self.picked.clips, &self.picked.images) {
            return;
        }
        // Another piece's change would otherwise take the place of this one's.
        self.end_run(cx);
        if !self.is_there(self.tab, cx) {
            self.show(self.tab_before, cx);
        }
        (self.picked.clips, self.picked.images) = (clips, images);
        if !has_same_items {
            self.picked.items = items;
            self.show_picked(cx);
        }
        self.follow(Changes::empty(), window, cx);
    }

    pub(super) fn follow_picked(
        &mut self,
        doc: &EditDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picked.sounds = sound::picked(&self.picked.items, doc);
        for knob in PickedKnob::ALL {
            let values = self.picked.values(knob, doc);
            if !values.is_empty() {
                let is_on = self.can_edit(cx) && self.picked.is_on(knob, doc);
                follow(self.picked.slider(knob), &values, is_on, window, cx);
            }
        }
    }

    fn change_picked(
        &mut self,
        step: String,
        op: impl Fn(Item) -> Option<Op>,
        cx: &mut Context<Self>,
    ) {
        let ops: Vec<Op> = self.picked.items.iter().copied().filter_map(op).collect();
        self.change_all(step, ops, cx);
    }

    fn replace_button(&self, item: Item, cx: &Context<Self>) -> EditorButton {
        EditorButton::new("picked-replace")
            .kind(ButtonKind::Bordered)
            .icon(IconName::RefreshCw)
            .label(fl!("studio-menu-replace"))
            .disabled(!self.can_edit(cx))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Incoming::Replacement(item))))
    }

    fn remove_button(&self, name: String, cx: &Context<Self>) -> EditorButton {
        EditorButton::new("picked-remove")
            .kind(ButtonKind::Bordered)
            .icon(IconName::Trash)
            .label(name)
            .disabled(!self.can_edit(cx))
    }

    fn picked_remove(
        &self,
        name: String,
        remove: fn(Item) -> Option<Op>,
        cx: &mut Context<Self>,
    ) -> EditorButton {
        let button = self.remove_button(name.clone(), cx);
        button.on_click(cx.listener(move |this, _, _, cx| {
            this.change_picked(name.clone(), remove, cx);
        }))
    }
}
