use super::Clips;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::sounds::{mute_label, mute_ops, own_track};
use crate::timeline::kinds::{Parts, PieceKind};
use crate::{EditError, Item};
use es_model::studio::{Clip, ClipId, ClipTrack, EditDocument, MIN_CLIP, SpedAudio, Speed};
use es_studio::ClipEditError;
use es_studio::ops::{ClipSet, Op};
use gpui::Context;

pub(crate) fn chosen<'a>(doc: &'a EditDocument, ids: &[ClipId]) -> Vec<&'a Clip> {
    let clips = doc.clips.iter();
    clips.filter(|clip| ids.contains(&clip.id)).collect()
}

fn tied_tracks(doc: &EditDocument, clip: &Clip) -> Vec<ClipTrack> {
    let tracks = doc.audio.tracks.iter();
    let tracks = tracks.filter(|track| track.source == clip.span.source);
    let own = tracks.map(|track| own_track(clip, track.audio_index));
    own.filter(|track| !track.removed).collect()
}

fn unmuted(tracks: &[ClipTrack]) -> Vec<u32> {
    let tracks = tracks.iter().filter(|track| !track.mute);
    tracks.map(|track| track.audio_index).collect()
}

fn is_silent(clip: &Clip, tracks: &[ClipTrack]) -> bool {
    clip.sped_audio == SpedAudio::Mute || unmuted(tracks).is_empty()
}

#[derive(Default)]
pub(crate) struct Counts {
    pub with_sound: usize,
    pub muted: usize,
    pub sped: usize,
    pub muted_when_sped: usize,
    pub without_cursor: usize,
}

impl Counts {
    pub fn of(doc: &EditDocument, clips: &[&Clip]) -> Counts {
        let mut are = Counts::default();
        for clip in clips {
            let tracks = tied_tracks(doc, clip);
            let has_sound = !tracks.is_empty();
            let is_sped = clip.speed_percent != Speed::NORMAL;
            are.with_sound += usize::from(has_sound);
            are.muted += usize::from(has_sound && is_silent(clip, &tracks));
            are.sped += usize::from(is_sped);
            are.muted_when_sped += usize::from(is_sped && clip.sped_audio == SpedAudio::Mute);
            are.without_cursor += usize::from(clip.hide_cursor);
        }
        are
    }
}

pub(crate) fn speed_ops(clips: &[ClipId], speed: Speed) -> Vec<Op> {
    let set = |id: &ClipId| {
        Op::from(ClipSet {
            speed_percent: Some(speed),
            ..ClipSet::new(*id)
        })
    };
    clips.iter().map(set).collect()
}

impl Timeline {
    fn set_clips(
        &mut self,
        label: String,
        change: impl Fn(&Clip) -> Option<ClipSet>,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.session.read(cx).document().cloned() else {
            return;
        };
        let clips = chosen(&document, &self.selected_clips(cx)).into_iter();
        let ops = clips.filter_map(change).map(Op::from).collect();
        self.change_all(label, ops, cx);
    }

    pub(super) fn set_speed(&mut self, speed: Speed, cx: &mut Context<Self>) {
        let Some(document) = self.session.read(cx).document().cloned() else {
            return;
        };
        let clips = self.selected_clips(cx);
        let is_new = |clip: &&Clip| clip.speed_percent != speed;
        if !chosen(&document, &clips).iter().any(is_new) {
            return;
        }
        let ops = speed_ops(&clips, speed);
        if let Err(error) = self.edit(fl!("studio-step-speed"), ops, cx) {
            self.refuse_speed(speed, &error, cx);
        }
    }

    pub(crate) fn refuse_speed(&mut self, speed: Speed, error: &EditError, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document().cloned();
        let is_too_short = document.is_some_and(|document| {
            self.selected_clips(cx).into_iter().any(|id| {
                let tried = es_studio::set_speed(&mut (*document).clone(), id, speed);
                matches!(tried, Err(ClipEditError::TooShort { .. }))
            })
        });
        let why = if is_too_short {
            fl!("studio-speed-too-short", seconds = MIN_CLIP.to_seconds())
        } else {
            error.to_string()
        };
        self.refuse(why.into(), cx);
    }

    /// The document has one mute for each track, so what was muted before the clip is kept here.
    fn to_hear(&self, clip: &Clip, tracks: &[ClipTrack]) -> Vec<u32> {
        let only_by_speed = unmuted(tracks);
        if !only_by_speed.is_empty() {
            return only_by_speed;
        }
        let tied = tracks.iter().map(|track| track.audio_index);
        let silenced = self.silenced.get(&clip.id);
        let is_silenced = |index: &u32| silenced.is_some_and(|s| s.contains(index));
        let again: Vec<u32> = tied.clone().filter(is_silenced).collect();
        if again.is_empty() {
            tied.collect()
        } else {
            again
        }
    }

    pub(crate) fn mute_clips(&mut self, is_muted: bool, cx: &mut Context<Self>) {
        let Some(document) = self.session.read(cx).document().cloned() else {
            return;
        };
        let mut changed = Vec::new();
        for clip in chosen(&document, &self.selected_clips(cx)) {
            let tracks = tied_tracks(&document, clip);
            if is_silent(clip, &tracks) != is_muted {
                let tracks = match is_muted {
                    true => unmuted(&tracks),
                    false => self.to_hear(clip, &tracks),
                };
                changed.push((clip.id, tracks));
            }
        }
        let sounds = changed.iter().flat_map(|(clip, tracks)| {
            let tracks = tracks.iter();
            tracks.map(|index| Item::TiedSound(*clip, *index))
        });
        let sounds: Vec<Item> = sounds.collect();
        let ops = mute_ops(&self.sounds, &sounds, is_muted);
        let is_done = self.change_all(mute_label(is_muted, sounds.len()), ops, cx);
        if is_done && is_muted {
            self.silenced.extend(changed);
        }
    }

    pub(crate) fn mute_when_sped(&mut self, is_muted: bool, cx: &mut Context<Self>) {
        let (label, sped_audio) = if is_muted {
            (fl!("studio-step-mute"), SpedAudio::Mute)
        } else {
            (fl!("studio-step-unmute"), SpedAudio::KeepPitch)
        };
        let set = |clip: &Clip| {
            let is_sped = clip.speed_percent != Speed::NORMAL;
            (is_sped && clip.sped_audio != sped_audio).then(|| ClipSet {
                sped_audio: Some(sped_audio),
                ..ClipSet::new(clip.id)
            })
        };
        self.set_clips(label, set, cx);
    }

    pub(crate) fn delete_clips(&mut self, cx: &mut Context<Self>) {
        let clips = self.selected(PieceKind::Clips, cx);
        let label = Clips.removal_label(clips.len());
        let gone = PieceKind::ALL.map(|kind| match kind {
            PieceKind::Clips => clips.clone(),
            _ => Vec::new(),
        });
        self.delete_pieces(label, &gone, cx);
    }

    pub(crate) fn set_cursor_hidden(&mut self, is_hidden: bool, cx: &mut Context<Self>) {
        let label = if is_hidden {
            fl!("studio-step-hide-cursor")
        } else {
            fl!("studio-step-show-cursor")
        };
        let set = |clip: &Clip| {
            (clip.hide_cursor != is_hidden).then(|| ClipSet {
                hide_cursor: Some(is_hidden),
                ..ClipSet::new(clip.id)
            })
        };
        self.set_clips(label, set, cx);
    }
}
