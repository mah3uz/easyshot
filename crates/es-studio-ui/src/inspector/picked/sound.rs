use super::PickedKnob;
use crate::Item;
use crate::inspector::Inspector;
use crate::inspector::rows::{column, heading, note, reason, title};
use crate::strings::fl;
use crate::timeline::kinds::{Parts, sounds};
use crate::timeline::{Incoming, Sound};
use es_model::studio::{EditDocument, SoundMedia, Speed, Ticks};
use es_studio::TimeMap;
use es_studio::ops::{ClipSoundSet, Op, SoundSet};
use es_ui::components::{ButtonKind, EditorButton, Tip};
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, Context, EventEmitter, InteractiveElement, IntoElement, ParentElement, Styled, div,
    px,
};

impl EventEmitter<Incoming> for Inspector {}

pub(super) fn picked(items: &[Item], doc: &EditDocument) -> Vec<Sound> {
    let is_sound = |item: &Item| matches!(item, Item::TiedSound(..) | Item::FreeSound(_));
    if !items.iter().any(is_sound) {
        return Vec::new();
    }
    let all = sounds::sounds(doc, &TimeMap::new(doc)).into_iter();
    all.filter(|sound| items.contains(&sound.item)).collect()
}

pub(super) fn read(knob: PickedKnob, sound: &Sound) -> f64 {
    match knob {
        PickedKnob::FadeIn => sound.fade_in.to_seconds(),
        PickedKnob::FadeOut => sound.fade_out.to_seconds(),
        PickedKnob::SoundSpeed => f64::from(sound.speed.percent()) / 100.,
        PickedKnob::SoundVolume | PickedKnob::ZoomAmount => sound.volume,
    }
}

/// As far as each sound can go, so that one short sound does not hold the others back.
pub(super) fn set(knob: PickedKnob, sound: &Sound, value: f64) -> Vec<Op> {
    let fade = |other: Ticks| {
        let room = (sound.length() - other).max(Ticks::ZERO);
        Ticks::from_seconds(value).map(|fade| fade.min(room))
    };
    let change = |set: &mut SoundSet| match knob {
        PickedKnob::FadeIn => set.fade_in = fade(sound.fade_out),
        PickedKnob::FadeOut => set.fade_out = fade(sound.fade_in),
        PickedKnob::SoundSpeed => {
            let speed = Speed::from_percent((value * 100.).round() as u32).ok();
            set.speed_percent = speed.map(|speed| speed.min(sound.fastest()));
        }
        PickedKnob::SoundVolume | PickedKnob::ZoomAmount => set.volume = Some(value),
    };
    match (knob, sound.item) {
        (PickedKnob::SoundVolume, Item::TiedSound(clip, audio_index)) => {
            let volume = Some(value);
            let set = sounds::set_of(clip, audio_index);
            vec![ClipSoundSet { volume, ..set }.into()]
        }
        _ => sounds::when_free(sound.item, |id| {
            let mut set = SoundSet::new(id);
            change(&mut set);
            set.into()
        }),
    }
}

impl Inspector {
    fn mute_picked(&mut self, is_muted: bool, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let all = sounds::sounds(&document, &TimeMap::new(&document));
        let chosen: Vec<Item> = self.picked.sounds.iter().map(|s| s.item).collect();
        let ops = sounds::mute_ops(&all, &chosen, is_muted);
        self.change_all(sounds::mute_label(is_muted, chosen.len()), ops, cx);
    }

    fn mute_row(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let sounds = &self.picked.sounds;
        let muted = sounds.iter().filter(|s| s.is_muted).count();
        let name = if (1..sounds.len()).contains(&muted) {
            fl!(
                "studio-sound-some-muted",
                muted = muted,
                sounds = sounds.len()
            )
        } else {
            fl!("studio-sound-mute")
        };
        let is_on = muted == sounds.len();
        let can_edit = self.can_edit(cx);
        let turn = |this: &mut Self, on, cx: &mut Context<Self>| this.mute_picked(on, cx);
        self.switch_row("picked-muted", (name, is_on), can_edit, t, cx, turn)
            .into_any_element()
    }

    pub(in crate::inspector) fn picked_sound_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let sounds = &self.picked.sounds;
        let Some(first) = sounds.first() else {
            return Vec::new();
        };
        let count = sounds.len();
        let slider = |knob| self.picked.slider(knob).clone().into_any_element();
        let file = match first.media {
            SoundMedia::File { file } if count == 1 => doc.audio.file(file),
            _ => None,
        };
        let file = file.map(|file| {
            let name = file.path.file_name().unwrap_or_default().to_string_lossy();
            note(name.into_owned(), t)
                .id("picked-file")
                .truncate()
                .tip(file.path.display().to_string())
        });
        let mut rows = vec![
            column(px(2.))
                .child(title(fl!("studio-sound-selected", sounds = count), t))
                .children(file)
                .into_any_element(),
            slider(PickedKnob::SoundVolume),
            self.mute_row(t, cx),
            column(t.metrics.row_spacing)
                .child(slider(PickedKnob::FadeIn))
                .child(slider(PickedKnob::FadeOut))
                .child(slider(PickedKnob::SoundSpeed))
                .into_any_element(),
        ];
        if sounds.iter().any(|s| s.is_silenced_by_clip) {
            rows.push(reason(fl!("studio-sound-silenced"), t));
        } else if sounds.iter().any(Sound::is_tied) {
            rows.push(reason(fl!("studio-sound-frees", sounds = count), t));
        }
        let item = first.item;
        let replace = (count == 1).then(|| {
            EditorButton::new("picked-replace")
                .kind(ButtonKind::Bordered)
                .icon(IconName::RefreshCw)
                .label(fl!("studio-sound-replace"))
                .disabled(!self.can_edit(cx))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Incoming::Replacement(item))))
        });
        let remove = fl!("studio-step-sound-remove", sounds = count);
        let remove = self.picked_remove(remove, |item| sounds::Sounds.removal(item), cx);
        rows.extend([
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .children(replace)
                .child(remove)
                .into_any_element(),
            heading(fl!("studio-sound-every"), t),
        ]);
        rows
    }
}
