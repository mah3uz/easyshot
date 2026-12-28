use super::Timeline;
use super::bar::{Dragging, Held};
use super::gesture::{Gesture, Grip};
use super::rows::RULER;
use super::sounds::{Sound, restorable, restore};
use super::trim::Edge;
use crate::strings::fl;
use crate::{Item, StudioSession};
use es_engine::player::Seek;
use es_model::studio::{MIN_CLIP, SoundPiece, SpedAudio};
use es_studio::ops::{
    Batch, ClipSet, ClipSoundSet, Op, SoundMove, SoundSet, SoundSplit, SoundTrim,
};
use gpui::{ClickEvent, Context, Pixels, Point, Window, point, px};
use std::ops::Range;

pub struct NudgedSound {
    from: Sound,
    now: Item,
    rev: u64,
}

impl Timeline {
    pub fn sounds(&self) -> &[Sound] {
        &self.sounds
    }

    pub(super) fn sounds_now(&self) -> Vec<Sound> {
        let mut sounds = self.sounds.clone();
        if let Some(dragging) = self.dragging()
            && let Some(at) = sounds.iter().position(|s| s.item == dragging.item)
        {
            // Last, so that it lies over the others.
            let sound = sounds.remove(at);
            sounds.push(sound.moved(self.map.fps(), dragging.held.grip, &dragging.frames));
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
        Some(self.place(frame) + point(px(0.), px((middle - super::TICKS / 2.) as f32)))
    }

    pub(super) fn selected_sounds(&self, cx: &gpui::App) -> Vec<Item> {
        let selection = self.session.read(cx).selection();
        let goes_with_its_clip = |item: &Item| match item {
            Item::TiedSound(clip, _) => selection.contains(&Item::Clip(*clip)),
            _ => false,
        };
        let sounds = self.sounds.iter().map(|s| s.item);
        let sounds = sounds.filter(|item| selection.contains(item));
        sounds.filter(|item| !goes_with_its_clip(item)).collect()
    }

    fn edit_sounds(&mut self, label: String, ops: Vec<Op>, cx: &mut Context<Self>) -> bool {
        let done = self.edit(label, ops, cx);
        if let Err(error) = &done {
            self.refuse(error.to_string().into(), cx);
        }
        done.is_ok()
    }

    fn select_sounds(&mut self, sounds: Vec<Item>, cx: &mut Context<Self>) {
        self.current_sound = sounds.first().copied();
        self.session.update(cx, |s, cx| s.select(sounds, cx));
        self.redraw(cx);
    }

    fn newest_sound(&self, cx: &gpui::App) -> Option<Item> {
        let piece = self.session.read(cx).document()?.audio.pieces.last()?;
        Some(Item::FreeSound(piece.id))
    }

    /// Freeing a sound that its clip silences would make it be heard.
    fn can_be_free(&mut self, sound: &Sound, cx: &mut Context<Self>) -> bool {
        if sound.is_silenced_by_clip {
            self.refuse(fl!("studio-sound-silenced").into(), cx);
        }
        !sound.is_silenced_by_clip
    }

    pub(super) fn press_sound(
        &mut self,
        item: Item,
        grip: Grip,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.sound_focus, cx);
        if self.tool(cx) == super::Tool::Select && self.can_edit(cx) {
            self.gesture = Some(Gesture::Pressed {
                item,
                bar: 0,
                grip,
                x,
            });
        }
    }

    pub(super) fn click_sound(
        &mut self,
        item: Item,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = event.mouse_position();
        if let Some(at) = at.filter(|_| self.tool(cx) == super::Tool::Split) {
            let frame = self.split_place(at.x, event.modifiers());
            self.split_sounds(&[item], frame, cx);
            return;
        }
        self.current_sound = Some(item);
        window.focus(&self.sound_focus, cx);
        self.choose(item, event, cx);
        self.redraw(cx);
    }

    pub(super) fn start_sound_drag(
        &mut self,
        item: Item,
        grip: Grip,
        pressed: Pixels,
        cx: &mut Context<Self>,
    ) -> Option<Dragging> {
        self.current_sound = Some(item);
        let sound = self.sound(item)?.clone();
        if !self.can_be_free(&sound, cx) {
            return None;
        }
        let others = self.sounds.iter().filter(|s| s.item != item);
        let edges = others.flat_map(|s| [s.frames.start, s.frames.end]);
        let held = sound.held(&self.map, grip);
        Some(self.start_bar(item, held, edges, pressed, cx))
    }

    pub(super) fn drop_sound(
        &mut self,
        item: Item,
        held: &Held,
        to: &Range<i64>,
        cx: &mut Context<Self>,
    ) {
        let Some(sound) = self.sound(item).filter(|_| *to != held.from) else {
            return;
        };
        let fps = self.map.fps();
        let moved = sound.moved(fps, held.grip, to);
        let ops = sound.when_free(|id| match held.grip {
            Grip::Body => SoundMove {
                id,
                at: fps.frame_start(to.start),
            }
            .into(),
            Grip::Edge(edge) => SoundTrim {
                id,
                start: (edge == Edge::Start).then_some(moved.start),
                end: (edge == Edge::End).then_some(moved.end),
            }
            .into(),
        });
        let was_tied = sound.is_tied();
        let label = match held.grip {
            Grip::Body => fl!("studio-step-move-sound"),
            Grip::Edge(_) => fl!("studio-step-sound-trim"),
        };
        if self.edit_sounds(label, ops, cx) && was_tied {
            let freed = self.newest_sound(cx);
            self.select_sounds(freed.into_iter().collect(), cx);
        }
    }

    pub(super) fn nudge_sound(&mut self, by: isize, cx: &mut Context<Self>) {
        let stop = self.sound_stop().and_then(|item| self.sound(item));
        let Some(sound) = stop.filter(|_| self.can_edit(cx)).cloned() else {
            return;
        };
        if !self.can_be_free(&sound, cx) {
            return;
        }
        let (to, is_stopped) = sound.held(&self.map, Grip::Body).moved(by as i64);
        if is_stopped {
            return;
        }
        let rev = |s: &StudioSession| s.document().map(|doc| doc.rev);
        let nudged = self.nudged_sound.take();
        let run = nudged
            .filter(|n| n.now == sound.item && Some(n.rev) == rev(self.session.read(cx)))
            .map(|n| n.from);
        if run.is_none() {
            self.session.update(cx, |s, _| s.end_drag());
        }
        let from = run.unwrap_or_else(|| sound.clone());
        let at = self.map.fps().frame_start(to.start);
        let batch = Batch {
            label: Some(fl!("studio-step-move-sound")),
            ..Batch::new(from.when_free(|id| SoundMove { id, at }.into()))
        };
        self.refused = None;
        let was_selected = self.session.read(cx).selection().contains(&sound.item);
        if let Err(error) = self.session.update(cx, |s, cx| s.drag(&batch, cx)) {
            self.refuse(error.to_string().into(), cx);
            return;
        }
        let now = if from.is_tied() {
            self.newest_sound(cx).unwrap_or(sound.item)
        } else {
            sound.item
        };
        self.current_sound = Some(now);
        if was_selected {
            self.session.update(cx, |s, cx| s.select([now], cx));
        }
        self.nudged_sound = rev(self.session.read(cx)).map(|rev| NudgedSound { from, now, rev });
        self.scale.bring(to.start);
        self.redraw(cx);
    }

    pub(super) fn split_sounds(&mut self, items: &[Item], frame: i64, cx: &mut Context<Self>) {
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
        let ops = there.iter().flat_map(|sound| sound.when_free(split));
        let selection = self.session.read(cx).selection().clone();
        if !self.edit_sounds(fl!("studio-step-sound-split"), ops.collect(), cx) {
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
        self.current_sound = self.current_sound.map(now);
        let selection: Vec<Item> = selection.into_iter().map(now).collect();
        self.session.update(cx, |s, cx| s.select(selection, cx));
        self.redraw(cx);
    }

    pub(super) fn are_selected_sounds_muted(&self, cx: &gpui::App) -> bool {
        let sounds = self.selected_sounds(cx);
        let mut sounds = sounds.iter().filter_map(|item| self.sound(*item));
        sounds.all(|sound| sound.is_muted)
    }

    pub(super) fn mute_sounds(&mut self, is_muted: bool, cx: &mut Context<Self>) {
        let chosen = self.selected_sounds(cx);
        let mut ops: Vec<Op> = Vec::new();
        let set = |item: Item, is_muted: bool| match item {
            Item::TiedSound(clip, audio_index) => Some(Op::from(ClipSoundSet {
                clip: clip.into(),
                audio_index,
                volume: None,
                mute: Some(is_muted),
                removed: None,
            })),
            Item::FreeSound(id) => Some(Op::from(SoundSet {
                mute: Some(is_muted),
                ..SoundSet::new(id)
            })),
            _ => None,
        };
        for sound in &self.sounds {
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
        let label = if is_muted {
            fl!("studio-step-sound-mute", sounds = chosen.len())
        } else {
            fl!("studio-step-sound-unmute", sounds = chosen.len())
        };
        self.edit_sounds(label, ops, cx);
    }

    pub(super) fn restore_sounds(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.session.read(cx).document().cloned() else {
            return;
        };
        let chosen = self.selected_clips(cx);
        let clips = document.clips.iter().filter(|c| chosen.contains(&c.id));
        let ops = clips.flat_map(|clip| {
            let tracks = restorable(&document, clip).into_iter();
            tracks.map(|track| restore(clip, track))
        });
        self.edit_sounds(fl!("studio-step-sound-restore"), ops.collect(), cx);
    }

    pub(super) fn go_to_sound(&mut self, item: Item, cx: &mut Context<Self>) {
        if let Some(to) = self.sound(item).map(|s| s.frames.start) {
            self.scale.bring(to);
            self.playback
                .update(cx, |p, cx| p.seek(to, Seek::Exact, cx));
            self.redraw(cx);
        }
    }

    pub(super) fn sound_stop(&self) -> Option<Item> {
        let view = self.scale.visible();
        let is_shown = |s: &&Sound| s.frames.start < view.end && s.frames.end > view.start;
        let mut shown = self.sounds.iter().filter(is_shown);
        let current = shown.clone().find(|s| Some(s.item) == self.current_sound);
        current.or_else(|| shown.next()).map(|s| s.item)
    }

    pub fn focused_sound(&self, window: &Window) -> Option<Item> {
        self.sound_stop()
            .filter(|_| self.sound_focus.is_focused(window))
    }

    pub(super) fn focus_next_sound(
        &mut self,
        by: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stop = self.sound_stop();
        let at = self.sounds.iter().position(|s| Some(s.item) == stop);
        let next = at.and_then(|at| self.sounds.get(at.checked_add_signed(by)?));
        if let Some((item, first)) = next.map(|s| (s.item, s.frames.start)) {
            self.current_sound = Some(item);
            self.scale.bring(first);
            self.redraw(cx);
        } else if by > 0 {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
    }

    pub(super) fn sound_after(&self, gone: &[Item]) -> Option<Item> {
        let is_kept = |s: &&Sound| !gone.contains(&s.item);
        let mut sounds = self.sounds.iter();
        let at = sounds.position(|s| Some(s.item) == self.current_sound);
        let (before, after) = self.sounds.split_at(at.unwrap_or(0));
        let next = after.iter().find(is_kept);
        next.or(before.iter().rev().find(is_kept)).map(|s| s.item)
    }
}
