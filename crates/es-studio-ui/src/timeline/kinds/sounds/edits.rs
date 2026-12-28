use super::{Sound, Sounds, freed, restorable, set_of, when_free};
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::{Parts, PieceKind};
use crate::timeline::rows::{Kind, RULER, TICKS};
use crate::{EditError, Item};
use es_model::studio::{MIN_CLIP, SoundFileId, SoundMedia, SoundPiece, SpedAudio};
use es_project::SoundFound;
use es_studio::ops::{
    ClipSet, ClipSoundSet, Op, SoundDuplicate, SoundReplace, SoundSet, SoundSplit,
};
use gpui::{Context, Pixels, Point, Window, point, px};

pub(crate) fn mute_label(is_muted: bool, sounds: usize) -> String {
    if is_muted {
        fl!("studio-step-sound-mute", sounds = sounds)
    } else {
        fl!("studio-step-sound-unmute", sounds = sounds)
    }
}

pub(crate) fn mute_ops(sounds: &[Sound], chosen: &[Item], is_muted: bool) -> Vec<Op> {
    let mut ops: Vec<Op> = Vec::new();
    let set = |item: Item, is_muted: bool| match item {
        Item::TiedSound(clip, audio_index) => Some(Op::from(ClipSoundSet {
            mute: Some(is_muted),
            ..set_of(clip, audio_index)
        })),
        Item::FreeSound(id) => Some(Op::from(SoundSet {
            mute: Some(is_muted),
            ..SoundSet::new(id)
        })),
        _ => None,
    };
    for sound in sounds {
        let is_chosen = chosen.contains(&sound.item);
        if is_chosen && sound.is_muted != is_muted {
            ops.extend(set(sound.item, is_muted));
        }
        let Item::TiedSound(clip, _) = sound.item else {
            continue;
        };
        // The clip silences all its tracks, and only the chosen ones are to be heard again.
        let has_chosen = |item: &Item| matches!(item, Item::TiedSound(c, _) if *c == clip);
        if sound.is_silenced_by_clip && !is_muted && chosen.iter().any(has_chosen) {
            if !is_chosen {
                ops.extend(set(sound.item, true));
            }
            ops.push(
                ClipSet {
                    sped_audio: Some(SpedAudio::KeepPitch),
                    ..ClipSet::new(clip)
                }
                .into(),
            );
        }
    }
    ops
}

impl Timeline {
    pub fn sounds(&self) -> &[Sound] {
        &self.sounds
    }

    pub(super) fn sounds_in(&self, row: Kind) -> Vec<Sound> {
        let sounds = self.sounds.iter().filter(|s| s.row == row);
        let mut sounds: Vec<Sound> = sounds.cloned().collect();
        if let Some(dragging) = self.dragging()
            && let Some(at) = sounds.iter().position(|s| s.item == dragging.item)
        {
            // Last, so that it lies over the others.
            let sound = sounds.remove(at);
            sounds.push(sound.moved(&self.map, dragging.held.grip, &dragging.frames));
        }
        sounds
    }

    pub fn sound(&self, item: Item) -> Option<&Sound> {
        self.sounds.iter().find(|s| s.item == item)
    }

    pub fn sound_place(&self, item: Item, frame: i64, cx: &gpui::App) -> Option<Point<Pixels>> {
        let row = self.sound(item)?.row;
        let rows = self.rows(cx);
        let down = self.down(&rows);
        let row = rows.iter().find(|r| r.kind == row)?;
        let middle = RULER + row.top + row.height / 2. - down;
        Some(self.place(frame) + point(px(0.), px((middle - TICKS / 2.) as f32)))
    }

    pub(crate) fn selected_sounds(&self, cx: &gpui::App) -> Vec<Item> {
        self.selected(PieceKind::Sounds, cx)
    }

    pub fn focused_sound(&self, window: &Window) -> Option<Item> {
        let kind = self.focused_kind(window)?;
        self.stop(kind).filter(|_| kind == PieceKind::Sounds)
    }

    pub(in crate::timeline) fn newest_sound(&self, cx: &gpui::App) -> Option<Item> {
        let piece = self.session.read(cx).document()?.audio.pieces.last()?;
        Some(Item::FreeSound(piece.id))
    }

    /// Freeing a sound that its clip silences would make it be heard.
    pub(super) fn can_be_free(&mut self, sound: &Sound, cx: &mut Context<Self>) -> bool {
        if sound.is_silenced_by_clip {
            self.refuse(fl!("studio-sound-silenced").into(), cx);
        }
        !sound.is_silenced_by_clip
    }

    pub(crate) fn split_sounds(&mut self, items: &[Item], frame: i64, cx: &mut Context<Self>) {
        if !self.can_edit(cx) {
            return;
        }
        let fps = self.map.fps();
        let sounds = items.iter().filter_map(|item| self.sound(*item));
        let there = sounds.filter(|s| s.frames.start < frame && frame < s.frames.end);
        let there: Vec<Sound> = there.cloned().collect();
        if there.is_empty() {
            return self.refuse(fl!("studio-sound-split-outside").into(), cx);
        }
        if there.iter().any(|s| s.is_too_short_to_split(fps, frame)) {
            let seconds = MIN_CLIP.to_seconds();
            let why = fl!("studio-sound-split-too-short", seconds = seconds);
            return self.refuse(why.into(), cx);
        }
        if !there.iter().all(|sound| self.can_be_free(sound, cx)) {
            return;
        }
        let split = |id| {
            let output_at = fps.frame_start(frame);
            SoundSplit {
                id,
                output_at,
                r#as: None,
            }
            .into()
        };
        let ops = there.iter().flat_map(|sound| when_free(sound.item, split));
        let selection = self.session.read(cx).selection().clone();
        if !self.change_all(fl!("studio-step-sound-split"), ops.collect(), cx) {
            return;
        }
        let document = self.session.read(cx).document().cloned();
        let pieces = document.iter().flat_map(|doc| &doc.audio.pieces);
        let first_half = |sound: &Sound| {
            let is_it =
                |p: &&SoundPiece| (p.media, p.start, p.at) == (sound.media, sound.start, sound.at);
            let half = pieces.clone().find(is_it);
            half.map(|p| Item::FreeSound(p.id))
        };
        let freed = there.iter().filter(|s| s.is_tied());
        let freed: Vec<(Item, Item)> = freed
            .filter_map(|s| Some((s.item, first_half(s)?)))
            .collect();
        let now = |item: Item| {
            let freed = freed.iter().find(|(was, _)| *was == item);
            freed.map_or(item, |(_, now)| *now)
        };
        let stop = &mut self.stops[PieceKind::Sounds as usize];
        stop.current = stop.current.map(now);
        let selection: Vec<Item> = selection.into_iter().map(now).collect();
        self.session.update(cx, |s, cx| s.select(selection, cx));
        self.redraw(cx);
    }

    pub(crate) fn mute_sounds(&mut self, is_muted: bool, cx: &mut Context<Self>) {
        let chosen = self.selected_sounds(cx);
        let ops = mute_ops(&self.sounds, &chosen, is_muted);
        self.change_all(mute_label(is_muted, chosen.len()), ops, cx);
    }

    pub(crate) fn replace_sound(
        &mut self,
        item: Item,
        found: &SoundFound,
        cx: &mut Context<Self>,
    ) -> Result<(), EditError> {
        let replace = |id| {
            let (path, duration) = (found.path.clone(), found.duration);
            SoundReplace { id, path, duration }.into()
        };
        let ops = when_free(item, replace);
        self.edit(fl!("studio-step-sound-replace"), ops, cx)?;
        let document = self.session.read(cx).document();
        let now = document.map_or(vec![item], |doc| freed(&[item], doc));
        self.now_chosen(now, cx);
        Ok(())
    }

    pub(crate) fn can_be_replaced(&mut self, item: Item, cx: &mut Context<Self>) -> bool {
        let sound = self.sound(item).cloned();
        sound.is_some_and(|sound| self.can_be_free(&sound, cx))
    }

    pub(crate) fn remove_file(&mut self, file: SoundFileId, cx: &mut Context<Self>) {
        let media = SoundMedia::File { file };
        let sounds = self.sounds.iter().filter(|s| s.media == media);
        let ops: Vec<Op> = sounds.filter_map(|s| Sounds.removal(s.item)).collect();
        self.change_all(Sounds.removal_label(ops.len()), ops, cx);
    }

    fn piece_of(&self, item: Item, cx: &gpui::App) -> Option<SoundPiece> {
        let Item::FreeSound(id) = item else {
            return None;
        };
        let document = self.session.read(cx).document()?;
        let mut pieces = document.audio.pieces.iter();
        pieces.find(|p| p.id == id).cloned()
    }

    pub(super) fn copy_of(&self, item: Item, cx: &gpui::App) -> Option<Vec<Op>> {
        let piece = self.piece_of(item, cx)?;
        // Nothing fits after a sound that goes on to the end.
        piece.own_length()?;
        let (id, name) = (piece.id.into(), None);
        Some(vec![SoundDuplicate { id, r#as: name }.into()])
    }

    pub(crate) fn duplicate_sound(&mut self, item: Item, cx: &mut Context<Self>) {
        let Some(ops) = self.copy_of(item, cx) else {
            return;
        };
        if self.change_all(fl!("studio-step-sound-duplicate"), ops, cx)
            && let Some(copy) = self.newest_sound(cx)
        {
            self.now_chosen(vec![copy], cx);
        }
    }

    pub(in crate::timeline) fn now_chosen(&mut self, items: Vec<Item>, cx: &mut Context<Self>) {
        if let Some(first) = items.first() {
            self.set_current(*first);
        }
        self.session.update(cx, |s, cx| s.select(items, cx));
        self.redraw(cx);
    }

    pub(crate) fn restore_sounds(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.session.read(cx).document().cloned() else {
            return;
        };
        let chosen = self.selected_clips(cx);
        let clips = document.clips.iter().filter(|c| chosen.contains(&c.id));
        let ops = clips.flat_map(|clip| {
            let tracks = restorable(&document, clip).into_iter();
            tracks.map(|track| {
                let removed = Some(false);
                let set = set_of(clip.id, track);
                Op::from(ClipSoundSet { removed, ..set })
            })
        });
        self.change_all(fl!("studio-step-sound-restore"), ops.collect(), cx);
    }
}
