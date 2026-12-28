use super::rows::{column, heading, reason};
use super::{Inspector, Knob, Wanted, What, follow};
use crate::strings::fl;
use crate::timeline::{Kind, later, rows};
use es_media::{LaneError, Peaks};
use es_model::AudioTrack;
use es_model::studio::{EditDocument, Offsets, SoundTrack, SourceId, SourceKind, Ticks};
use es_studio::ops::{
    AudioSet, DenoiseSet, DuckingChange, LoudnessSet, MonoSet, MusicSet, OffsetChange, Op,
    SourceOffset,
};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{InspectorSlider, SliderEvent, ValueFormat};
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, Styled, Subscription, Window, prelude::FluentBuilder, px,
};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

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

/// Sound that is there but silent counts; a file that only claims to have some does not.
pub(super) fn check_sound(file: &Path, cache: &Path) -> Result<(), LaneError> {
    let (tell, told) = mpsc::channel();
    let peaks = Peaks::open(file, 0, cache, move || {
        let _ = tell.send(());
    })?;
    while peaks.is_empty() && told.recv().is_ok() {}
    match peaks.error() {
        Some(error) if peaks.is_empty() => Err(error),
        _ if peaks.is_empty() => Err(LaneError::NoTrack(0)),
        _ => Ok(()),
    }
}

fn sounds(doc: &EditDocument) -> impl Iterator<Item = (String, &SoundTrack)> {
    let lanes = rows(doc).into_iter();
    lanes.filter_map(|lane| match lane.kind {
        Kind::Sound(index) => Some((lane.name, &doc.audio.tracks[index])),
        Kind::Clips | Kind::Zooms | Kind::More(..) | Kind::Files(_) => None,
    })
}

pub(super) fn has_sound(doc: &EditDocument) -> bool {
    sounds(doc).next().is_some()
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
            let slider = cx.new(|cx| {
                InspectorSlider::new(label, default, range, format, window, cx)
                    .with_default(default)
            });
            subscriptions.push(
                cx.subscribe(&slider, move |this, _, event: &SliderEvent, cx| {
                    this.slid(what, event, cx);
                }),
            );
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
                    follow(slider, value, can_edit && !track.mute, window, cx);
                }
            }
            self.faders.push(fader);
        }
    }

    pub(super) fn set_music(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let op = MusicSet {
            path: Some(Some(path)),
            ..MusicSet::default()
        };
        self.change(fl!("studio-step-music"), op, cx);
    }

    pub fn remove_music(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        let op = MusicSet {
            path: Some(None),
            ..MusicSet::default()
        };
        self.change(fl!("studio-step-no-music"), op, cx);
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

    fn music_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = vec![heading(fl!("studio-music"), t)];
        let refusal = self.refusal(Wanted::Music, t);
        let Some(music) = &doc.audio.music else {
            rows.push(self.add_row(Wanted::Music, cx));
            rows.extend(refusal);
            return rows;
        };
        rows.push(self.file_row(Wanted::Music, &music.path, t, cx));
        rows.extend(refusal);
        rows.push(self.slider_row(Knob::MusicVolume));
        let quieter = (fl!("studio-music-quieter"), music.ducking.enabled);
        let can_quiet = self.can_edit(cx) && has_sound(doc);
        let quieter = self.switch_row(
            "music-quieter",
            quieter,
            can_quiet,
            t,
            cx,
            |this, on, cx| {
                let ducking = DuckingChange {
                    enabled: Some(on),
                    ..DuckingChange::default()
                };
                let op = MusicSet {
                    ducking: Some(ducking),
                    ..MusicSet::default()
                };
                this.change(fl!("studio-step-music-quieter"), op, cx);
            },
        );
        rows.push(
            column(t.metrics.row_spacing)
                .child(quieter)
                .child(self.slider_row(Knob::Ducking))
                .into_any_element(),
        );
        rows
    }

    pub(super) fn audio_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let named = sounds(doc).enumerate();
        let mut rows: Vec<AnyElement> = named
            .filter_map(|(at, sound)| self.sound_row(at, sound, doc, t, cx))
            .collect();
        if rows.is_empty() {
            rows.push(reason(fl!("studio-no-sound"), t));
        }
        if has_sound(doc) || doc.audio.music.is_some() {
            rows.extend(self.clean_up_rows(doc, t, cx));
        }
        rows.extend(self.music_rows(doc, t, cx));
        rows
    }
}
