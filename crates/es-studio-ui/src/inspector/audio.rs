use super::rows::{column, file_name, heading, reason};
use super::{Inspector, Knob, What, follow};
use crate::Item;
use crate::strings::fl;
use crate::timeline::{Incoming, Kind, later, rows};
use es_model::AudioTrack;
use es_model::studio::{
    EditDocument, Offsets, Repeat, SoundFileId, SoundMedia, SoundPiece, SoundTrack, SourceId,
    SourceKind, Ticks,
};
use es_studio::ops::{
    AudioSet, DenoiseSet, LoudnessSet, MonoSet, MusicSet, OffsetChange, Op, SourceOffset,
};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{ButtonKind, EditorButton, InspectorSlider, ValueFormat};
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Styled,
    Subscription, Window, div, prelude::FluentBuilder, px,
};
use std::ops::RangeInclusive;

const STEPS_PER_SECOND: f64 = 100.;
const BETWEEN_SOUNDS: Pixels = px(6.);
const LIKE_TELEVISION: f64 = -20.;
const LIKE_A_PODCAST: f64 = -15.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sound {
    source: SourceId,
    index: u32,
    role: Option<AudioTrack>,
}

impl Sound {
    fn of(track: &SoundTrack) -> Self {
        Sound {
            source: track.source,
            index: track.audio_index,
            role: track.role,
        }
    }

    fn set(self, volume: Option<f64>, mute: Option<bool>) -> Op {
        AudioSet {
            source: self.source.into(),
            audio_index: self.index,
            volume,
            mute,
        }
        .into()
    }

    pub(super) fn volume(self, value: f64) -> (String, Op) {
        (fl!("studio-step-volume"), self.set(Some(value), None))
    }

    pub(super) fn offset(self, seconds: f64) -> Option<(String, Op)> {
        let later = Ticks::from_seconds((seconds * STEPS_PER_SECOND).round() / STEPS_PER_SECOND);
        let offsets = match self.role? {
            AudioTrack::Mic => OffsetChange {
                mic: later,
                ..OffsetChange::default()
            },
            AudioTrack::System => OffsetChange {
                system: later,
                ..OffsetChange::default()
            },
        };
        let id = self.source.into();
        let op = SourceOffset { id, offsets };
        Some((fl!("studio-step-move-sound"), op.into()))
    }
}

pub(super) struct Fader {
    sound: Sound,
    volume: Entity<InspectorSlider>,
    offset: Option<Entity<InspectorSlider>>,
    _subscriptions: Vec<Subscription>,
}

fn sounds(doc: &EditDocument) -> impl Iterator<Item = (String, &SoundTrack)> {
    let lanes = rows(doc).into_iter();
    lanes.filter_map(|lane| match lane.kind {
        Kind::Sound(index) => Some((lane.name, &doc.audio.tracks[index])),
        Kind::Images(_)
        | Kind::Titles(_)
        | Kind::Drawings(_)
        | Kind::Captions
        | Kind::Zooms
        | Kind::Masks(_)
        | Kind::Clips
        | Kind::More(..)
        | Kind::Files(_) => None,
    })
}

/// With nothing selected the tracks are the first rows of their tab.
pub(super) fn row_of_track(doc: &EditDocument, track: usize) -> Option<usize> {
    let track = doc.audio.tracks.get(track)?;
    sounds(doc).position(|(_, other)| std::ptr::eq(other, track))
}

fn has_sound(doc: &EditDocument) -> bool {
    sounds(doc).next().is_some()
}

fn is_music(piece: &SoundPiece, file: SoundFileId) -> bool {
    let is_so = piece.repeat != Repeat::No || piece.is_ducked();
    piece.media == SoundMedia::File { file } && is_so
}

fn comes_from(doc: &EditDocument, sound: Sound) -> Option<String> {
    sound.role?;
    let is_other = |(_, track): (String, &SoundTrack)| track.source != sound.source;
    let source = doc
        .source(sound.source)
        .filter(|_| sounds(doc).any(is_other))?;
    let name = source.path.file_name().unwrap_or_default();
    Some(match source.kind {
        SourceKind::Recorded => fl!("studio-sound-recorded"),
        SourceKind::Imported => fl!("studio-sound-from", name = name.to_string_lossy()),
    })
}

fn timing(later: Ticks) -> String {
    let seconds = format!("{:.2}", later.to_seconds().abs());
    match later {
        Ticks::ZERO => fl!("studio-sound-in-time"),
        later if later > Ticks::ZERO => fl!("studio-sound-later", seconds = seconds),
        _ => fl!("studio-sound-earlier", seconds = seconds),
    }
}

fn how_loud(target: f64) -> String {
    if target <= LIKE_TELEVISION {
        fl!("studio-loudness-quiet")
    } else if target <= LIKE_A_PODCAST {
        fl!("studio-loudness-usual")
    } else {
        fl!("studio-loudness-loud")
    }
}

impl Inspector {
    pub fn volume_slider(&self, sound: usize) -> Option<&Entity<InspectorSlider>> {
        Some(&self.faders.get(sound)?.volume)
    }

    pub fn offset_slider(&self, sound: usize) -> Option<&Entity<InspectorSlider>> {
        self.faders.get(sound)?.offset.as_ref()
    }

    fn fader(&self, sound: Sound, window: &mut Window, cx: &mut Context<Self>) -> Fader {
        let mut subscriptions = Vec::new();
        let mut slider = |what: What,
                          label: String,
                          default: f64,
                          range: RangeInclusive<f64>,
                          format: ValueFormat| {
            let (slider, slid) = Self::slider_for(what, label, default, range, format, window, cx);
            subscriptions.push(slid);
            slider
        };
        let volume = slider(
            What::Volume(sound),
            fl!("studio-sound-volume"),
            1.,
            0.0..=SoundTrack::MAX_VOLUME,
            ValueFormat::percent(),
        );
        let most = Offsets::LIMIT.to_seconds();
        let offset = sound.role.map(|_| {
            slider(
                What::Offset(sound),
                fl!("studio-sound-move"),
                0.,
                -most..=most,
                ValueFormat::seconds().digits(2).signed(),
            )
        });
        Fader {
            sound,
            volume,
            offset,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn follow_sounds(
        &mut self,
        doc: &EditDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let can_edit = self.can_edit(cx);
        let mut before = std::mem::take(&mut self.faders);
        for (_, track) in sounds(doc) {
            let sound = Sound::of(track);
            let kept = before.iter().position(|fader| fader.sound == sound);
            let fader = match kept {
                Some(at) => before.swap_remove(at),
                None => self.fader(sound, window, cx),
            };
            let values = [
                (Some(&fader.volume), track.volume),
                (fader.offset.as_ref(), later(doc, track).to_seconds()),
            ];
            for (slider, value) in values {
                if let Some(slider) = slider {
                    follow(slider, &[value], can_edit && !track.mute, window, cx);
                }
            }
            self.faders.push(fader);
        }
    }

    fn sound_row(
        &self,
        at: usize,
        (name, track): (String, &SoundTrack),
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let fader = self.faders.get(at)?;
        let sound = fader.sound;
        let on = (name.clone(), !track.mute);
        let can_edit = self.can_edit(cx);
        let switch = self.switch_row(
            ("sound-on", at),
            on,
            can_edit,
            t,
            cx,
            move |this, on, cx| {
                let step = match on {
                    true => fl!("studio-step-sound-on"),
                    false => fl!("studio-step-sound-off"),
                };
                this.change(step, sound.set(None, Some(!on)), cx);
            },
        );
        let offset = fader.offset.clone().map(|slider| {
            column(t.metrics.group_label_spacing)
                .child(slider)
                .child(reason(timing(later(doc, track)), t))
        });
        let row = column(t.metrics.row_spacing)
            .id(("sound", at))
            .accessible(Role::Group, name)
            .when(at > 0, |d| d.pt(BETWEEN_SOUNDS))
            .child(switch)
            .children(comes_from(doc, sound).map(|source| reason(source, t)))
            .child(fader.volume.clone())
            .children(offset);
        Some(row.into_any_element())
    }

    fn clean_up_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let audio = &doc.audio;
        let can_edit = self.can_edit(cx);
        let can_mix = can_edit && has_sound(doc);
        let is_cleaned = |(_, track): (_, &SoundTrack)| track.role != Some(AudioTrack::System);
        let can_clean = can_edit && sounds(doc).any(is_cleaned);
        let denoise = (fl!("studio-denoise"), audio.denoise);
        let denoise = self.switch_row("denoise", denoise, can_clean, t, cx, |this, on, cx| {
            this.change(fl!("studio-step-denoise"), DenoiseSet { enabled: on }, cx);
        });
        let mono = (fl!("studio-mono"), audio.mono);
        let mono = self.switch_row("mono", mono, can_mix, t, cx, |this, on, cx| {
            this.change(fl!("studio-step-mono"), MonoSet { enabled: on }, cx);
        });
        let even = (fl!("studio-loudness"), audio.loudness.enabled);
        let even = self.switch_row("loudness", even, can_edit, t, cx, |this, on, cx| {
            let op = LoudnessSet {
                enabled: Some(on),
                ..LoudnessSet::default()
            };
            this.change(fl!("studio-step-loudness"), op, cx);
        });
        vec![
            heading(fl!("studio-clean-up"), t),
            column(t.metrics.group_label_spacing)
                .child(denoise)
                .child(reason(fl!("studio-denoise-help"), t))
                .into_any_element(),
            mono.into_any_element(),
            column(t.metrics.row_spacing)
                .child(even)
                .child(self.slider_row(Knob::Loudness))
                .child(reason(how_loud(audio.loudness.target_lufs), t))
                .into_any_element(),
        ]
    }

    pub fn remove_music(&mut self, cx: &mut Context<Self>) {
        let op = MusicSet {
            path: Some(None),
            ..MusicSet::default()
        };
        self.change(fl!("studio-step-no-music"), op, cx);
    }

    fn music_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = vec![heading(fl!("studio-music"), t)];
        if let Some(music) = &doc.audio.music {
            let name = file_name("music-before", IconName::Music, &music.path, t);
            rows.push(name);
            if self.can_edit(cx) {
                let remove = EditorButton::new("music-remove")
                    .kind(ButtonKind::Bordered)
                    .icon(IconName::Trash)
                    .label(fl!("studio-remove"))
                    .accessible_label(fl!("studio-step-no-music"))
                    .on_click(cx.listener(|this, _, _, cx| this.remove_music(cx)));
                rows.push(reason(fl!("studio-music-unusable"), t));
                rows.push(div().flex().child(remove).into_any_element());
            }
        }
        let files = doc.audio.files.iter().enumerate();
        rows.extend(files.filter_map(|(at, file)| {
            let pieces = doc.audio.pieces.iter().filter(|p| is_music(p, file.id));
            let pieces: Vec<Item> = pieces.map(|p| Item::FreeSound(p.id)).collect();
            let name = file.path.file_name().unwrap_or_default();
            let select = EditorButton::new(("music", at))
                .kind(ButtonKind::Bordered)
                .icon(IconName::Music)
                .label(name.to_string_lossy().into_owned())
                .shortens()
                .tip(file.path.display().to_string());
            (!pieces.is_empty()).then(|| {
                let select = select.on_click(cx.listener(move |this, _, _, cx| {
                    let pieces = pieces.clone();
                    this.session.update(cx, |s, cx| s.select(pieces, cx));
                    this.show_picked(cx);
                }));
                div().flex().child(select).into_any_element()
            })
        }));
        if rows.len() == 1 {
            let add = EditorButton::new("music-add")
                .kind(ButtonKind::Bordered)
                .icon(IconName::Plus)
                .label(fl!("studio-music-add"))
                .disabled(!self.can_edit(cx))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Incoming::Music)));
            rows.push(reason(fl!("studio-music-help"), t));
            rows.push(div().flex().child(add).into_any_element());
        }
        rows
    }

    pub(super) fn audio_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let named = sounds(doc).enumerate();
        let mut rows = self.picked_sound_rows(doc, t, cx);
        let before = rows.len();
        rows.extend(named.filter_map(|(at, sound)| self.sound_row(at, sound, doc, t, cx)));
        if rows.len() == before {
            rows.push(reason(fl!("studio-no-sound"), t));
        }
        let has_more = doc.audio.music.is_some() || !doc.audio.pieces.is_empty();
        if has_sound(doc) || has_more {
            rows.extend(self.clean_up_rows(doc, t, cx));
        }
        if has_sound(doc) {
            rows.extend(self.tidy_rows(t, cx));
        }
        rows.extend(self.music_rows(doc, t, cx));
        rows
    }
}
