mod clip;
pub(super) mod drawing;
mod image;
mod mask;
mod order;
mod sound;
mod styled;
mod zoom;

use super::audio::row_of_track;
use super::rows::{column, note, title};
use super::{Inspector, Knob, Tab, What, follow};
use crate::keys::{Command, Run};
use crate::strings::fl;
use crate::timeline::kinds::sounds::freed;
use crate::timeline::kinds::titles::STRENGTH;
use crate::timeline::kinds::{PieceKind, clips};
use crate::timeline::{Incoming, Seen, SettingsWanted, Sound};
use crate::{Changes, Item};
use drawing::TextOptions;
use es_model::studio::{
    ClipId, Ducking, EditDocument, ImagePiece, SoundTrack, Speed, Ticks, ZoomCue,
};
use es_studio::ops::Op;
use es_ui::components::tooltip::with_key;
use es_ui::components::{ButtonKind, EditorButton, InspectorSlider, Tip, ValueFormat};
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};
use std::ops::RangeInclusive;
use std::path::Path;
use styled::Patch;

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
    ImageSize,
    ImageOpacity,
    ImageCorners,
    ImageFadeIn,
    ImageFadeOut,
    BlurStrength,
    BlockSize,
    DimOutside,
    DrawingOpacity,
    TitleStrength,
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
    const ALL: [PickedKnob; 17] = [
        PickedKnob::ZoomAmount,
        PickedKnob::SoundVolume,
        PickedKnob::FadeIn,
        PickedKnob::FadeOut,
        PickedKnob::SoundSpeed,
        PickedKnob::HowMuchQuieter,
        PickedKnob::ClipSpeed,
        PickedKnob::ImageSize,
        PickedKnob::ImageOpacity,
        PickedKnob::ImageCorners,
        PickedKnob::ImageFadeIn,
        PickedKnob::ImageFadeOut,
        PickedKnob::BlurStrength,
        PickedKnob::BlockSize,
        PickedKnob::DimOutside,
        PickedKnob::DrawingOpacity,
        PickedKnob::TitleStrength,
    ];

    fn kind(self) -> PieceKind {
        match self {
            PickedKnob::ZoomAmount => PieceKind::Zooms,
            PickedKnob::ClipSpeed => PieceKind::Clips,
            PickedKnob::SoundVolume
            | PickedKnob::FadeIn
            | PickedKnob::FadeOut
            | PickedKnob::SoundSpeed
            | PickedKnob::HowMuchQuieter => PieceKind::Sounds,
            PickedKnob::ImageSize
            | PickedKnob::ImageOpacity
            | PickedKnob::ImageCorners
            | PickedKnob::ImageFadeIn
            | PickedKnob::ImageFadeOut => PieceKind::Images,
            PickedKnob::BlurStrength | PickedKnob::BlockSize | PickedKnob::DimOutside => {
                PieceKind::Masks
            }
            PickedKnob::DrawingOpacity => PieceKind::Drawings,
            PickedKnob::TitleStrength => PieceKind::Titles,
        }
    }

    fn looks(self) -> Looks {
        let fade = |label, step| Looks {
            label,
            step,
            default: 0.,
            range: 0.0..=LONGEST_FADE,
            format: ValueFormat::seconds().digits(1),
        };
        let of_a_mask = |label, step, range, format| Looks {
            label,
            step,
            default: mask::default(self),
            range,
            format,
        };
        match self {
            PickedKnob::BlurStrength => of_a_mask(
                fl!("studio-mask-amount"),
                fl!("studio-step-mask-amount"),
                0.0..=1.,
                ValueFormat::percent(),
            ),
            PickedKnob::BlockSize => of_a_mask(
                fl!("studio-mask-block"),
                fl!("studio-step-mask-block"),
                mask::BLOCKS,
                ValueFormat::pixels(),
            ),
            PickedKnob::DimOutside => of_a_mask(
                fl!("studio-mask-dim"),
                fl!("studio-step-mask-dim"),
                0.0..=1.,
                ValueFormat::percent(),
            ),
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
            PickedKnob::ImageFadeIn => Looks {
                default: ImagePiece::FADE.to_seconds(),
                ..PickedKnob::FadeIn.looks()
            },
            PickedKnob::ImageFadeOut => Looks {
                default: ImagePiece::FADE.to_seconds(),
                ..PickedKnob::FadeOut.looks()
            },
            PickedKnob::ImageSize => Looks {
                label: Knob::MarkSize.label(),
                step: fl!("studio-step-image-size"),
                default: 0.5,
                range: image::sizes(&[]),
                format: ValueFormat::percent(),
            },
            PickedKnob::ImageOpacity => Looks {
                label: Knob::MarkOpacity.label(),
                step: fl!("studio-step-image-opacity"),
                default: 1.,
                range: Knob::MarkOpacity.range(),
                format: ValueFormat::percent(),
            },
            PickedKnob::DrawingOpacity => Looks {
                step: fl!("studio-step-drawing-opacity"),
                ..PickedKnob::ImageOpacity.looks()
            },
            PickedKnob::TitleStrength => Looks {
                label: fl!("studio-title-strength"),
                step: fl!("studio-step-title-strength"),
                default: STRENGTH,
                range: 0.0..=1.,
                format: ValueFormat::percent(),
            },
            PickedKnob::ImageCorners => Looks {
                label: Knob::Corners.label(),
                step: fl!("studio-step-image-corners"),
                default: 0.,
                range: Knob::Corners.range(),
                format: Knob::Corners.format(),
            },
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

/// As far as the piece has room beside its other fade, so that a short one does not hold the rest back.
fn fade_within(length: Ticks, other: Ticks, value: f64) -> Option<Ticks> {
    let room = (length - other).max(Ticks::ZERO);
    Ticks::from_seconds(value).map(|fade| fade.min(room))
}

fn times(speed: Speed) -> f64 {
    f64::from(speed.percent()) / 100.
}

fn tab_of(item: Item) -> Option<Tab> {
    // The words of a caption have their place in a tab, which is opened only when it is asked for.
    let kind = PieceKind::of(item).filter(|kind| *kind != PieceKind::Captions);
    let tab = kind.map(tab_with);
    tab.filter(|tab| tab.is_for().is_none())
}

fn tab_with(kind: PieceKind) -> Tab {
    match kind {
        PieceKind::Clips => Tab::Clip,
        PieceKind::Captions => Tab::Captions,
        PieceKind::Images => Tab::Image,
        PieceKind::Zooms => Tab::Zoom,
        PieceKind::Drawings => Tab::Drawing,
        PieceKind::Titles => Tab::Title,
        PieceKind::Masks => Tab::Mask,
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
    placed: Vec<Item>,
    text: TextOptions,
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
            placed: Vec::new(),
            text: TextOptions::new(window, cx),
            seen: None,
            sliders,
            _subscriptions: subscriptions,
        }
    }

    fn values(&self, knob: PickedKnob, doc: &EditDocument) -> Vec<f64> {
        match knob.kind() {
            PieceKind::Zooms => {
                let items = self.items.iter();
                items.filter_map(|item| zoom::amount(*item, doc)).collect()
            }
            PieceKind::Clips => {
                let clips = clips::chosen(doc, &self.clips).into_iter();
                clips.map(|clip| times(clip.speed_percent)).collect()
            }
            PieceKind::Images => {
                let images = image::chosen(&self.placed, doc).into_iter();
                images.map(|image| image::read(knob, image, doc)).collect()
            }
            PieceKind::Masks => {
                let masks = mask::chosen(&self.placed, doc);
                masks.filter_map(|m| mask::read(knob, m.effect)).collect()
            }
            kind @ (PieceKind::Drawings | PieceKind::Titles) => {
                let styled = styled::chosen(kind, &self.placed, doc);
                styled.iter().filter_map(|s| s.read(knob)).collect()
            }
            PieceKind::Sounds => {
                let sounds = self.sounds.iter();
                sounds.map(|sound| sound::read(knob, sound)).collect()
            }
            PieceKind::Captions => Vec::new(),
        }
    }

    fn is_on(&self, knob: PickedKnob, doc: &EditDocument) -> bool {
        match knob {
            PickedKnob::ZoomAmount => doc.zoom.enabled,
            _ if matches!(
                knob.kind(),
                PieceKind::Clips
                    | PieceKind::Images
                    | PieceKind::Masks
                    | PieceKind::Drawings
                    | PieceKind::Titles
            ) =>
            {
                true
            }
            PickedKnob::SoundVolume => self.sounds.iter().any(|s| !s.is_muted),
            PickedKnob::HowMuchQuieter => self.sounds.iter().all(Sound::is_quieter),
            // A sound that its clip silences cannot be freed.
            _ => self.sounds.iter().all(|s| !s.is_silenced_by_clip),
        }
    }

    fn ops(&self, knob: PickedKnob, value: f64, doc: &EditDocument) -> Vec<Op> {
        match knob.kind() {
            PieceKind::Zooms => {
                let set = |item: &Item| zoom::set(*item, |set| set.scale = Some(value));
                self.items.iter().filter_map(set).collect()
            }
            PieceKind::Images => {
                let images = image::chosen(&self.placed, doc).into_iter();
                images.map(|i| image::set(knob, i, doc, value)).collect()
            }
            PieceKind::Sounds => {
                let sounds = self.before.iter();
                sounds.flat_map(|s| sound::set(knob, s, value)).collect()
            }
            PieceKind::Masks => {
                let masks = mask::chosen(&self.placed, doc);
                masks.filter_map(|m| mask::set(knob, m, value)).collect()
            }
            kind @ (PieceKind::Drawings | PieceKind::Titles) => {
                let patch = match knob {
                    PickedKnob::TitleStrength => Patch::Strength(value),
                    _ => Patch::Opacity(value),
                };
                let styled = styled::chosen(kind, &self.placed, doc);
                styled.iter().filter_map(|s| s.patched(&patch)).collect()
            }
            PieceKind::Clips | PieceKind::Captions => Vec::new(),
        }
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
        if tab == Tab::Audio {
            self.close_review(cx);
        }
        if tab == Tab::Captions {
            self.show_words(false, cx);
        }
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
        let Some(document) = self.document(cx) else {
            return;
        };
        let what = What::Picked(knob);
        if !self.goes_on(what, cx) {
            self.picked.before = self.picked.sounds.clone();
        }
        let ops = self.picked.ops(knob, value, &document);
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
        self.choose_words_of_the_selected(cx);
        let (items, clips) = (self.selected_items(cx), self.selected_clips(cx));
        let timeline = self.timeline.read(cx);
        let placed = [
            PieceKind::Images,
            PieceKind::Masks,
            PieceKind::Drawings,
            PieceKind::Titles,
        ];
        let placed = placed.map(|kind| timeline.selected(kind, cx)).concat();
        let has_same_items = items == self.picked.items;
        if has_same_items && (&clips, &placed) == (&self.picked.clips, &self.picked.placed) {
            return;
        }
        // Another piece's change would otherwise take the place of this one's.
        self.end_run(cx);
        if !self.is_there(self.tab, cx) {
            self.show(self.tab_before, cx);
        }
        (self.picked.clips, self.picked.placed) = (clips, placed);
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
            if knob == PickedKnob::ImageSize && !self.goes_on(What::Picked(knob), cx) {
                let sizes = image::sizes(&values);
                self.picked
                    .slider(knob)
                    .update(cx, |slider, cx| slider.set_range(sizes, cx));
            }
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
            .when(self.timeline.read(cx).delete_label(cx) == name, |button| {
                button.tip(with_key(name.clone(), &Run(Command::DeleteClips), cx))
            })
            .label(name)
            .disabled(!self.can_edit(cx))
    }

    fn remove_kind(&self, kind: PieceKind, count: usize, cx: &Context<Self>) -> EditorButton {
        let button = self.remove_button(kind.parts().removal_label(count), cx);
        button.on_click(cx.listener(move |this, _, _, cx| {
            this.timeline
                .update(cx, |t, cx| t.delete_selected_of(kind, cx));
        }))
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
