mod edits;
mod lane;
mod menu;
mod options;

pub(crate) use edits::{mute_label, mute_ops};
pub(super) use menu::mute_row;
pub(crate) use options::{changed, quieter_ops, repeat_ops};

use super::{At, Parts};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::layout::{Part, a_frame};
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::piece::Piece;
use crate::timeline::piece::bar::{Edge, Grip, Held};
use crate::timeline::piece::look::Lane;
use crate::timeline::rows::{Kind, Row};
use es_model::studio::{
    Clip, ClipId, ClipTrack, Ducking, EditDocument, FrameRate, MIN_CLIP, Repeat, SoundId,
    SoundMedia, SoundPiece, SpedAudio, Speed, Ticks,
};
use es_studio::ops::{
    ClipSoundSet, Op, Ref, SoundFree, SoundMove, SoundRemove, SoundSet, SoundTrim,
};
use es_studio::{MappedClip, TimeMap};
use es_ui::components::MenuEntry;
use gpui::{App, Context};
use std::collections::BTreeSet;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub item: Item,
    pub row: Kind,
    pub media: SoundMedia,
    pub file: Option<String>,
    pub frames: Range<i64>,
    pub start: Ticks,
    pub end: Ticks,
    pub speed: Speed,
    pub volume: f64,
    pub is_muted: bool,
    pub is_silenced_by_clip: bool,
    pub at: Ticks,
    pub fade_in: Ticks,
    pub fade_out: Ticks,
    pub repeat: Repeat,
    pub begins: Ticks,
    pub ducking: Option<Ducking>,
    pub length: Ticks,
    duration: Ticks,
}

fn shortest(speed: Speed) -> Ticks {
    let percent = i64::from(speed.percent()).max(100);
    Ticks(-(-MIN_CLIP.0 * percent).div_euclid(100))
}

fn in_video(media: Ticks, speed: Speed) -> Ticks {
    Ticks(media.0 * 100 / i64::from(speed.percent()))
}

pub fn whole_frames(length: Ticks, a_frame: f64) -> i64 {
    // A length of whole frames can come out a hair longer.
    (length.0 as f64 / a_frame - 1e-6).ceil() as i64
}

impl Sound {
    pub fn is_tied(&self) -> bool {
        matches!(self.item, Item::TiedSound(..))
    }

    pub fn repeats(&self) -> bool {
        self.repeat != Repeat::No
    }

    pub fn is_quieter(&self) -> bool {
        self.ducking.is_some_and(|ducking| ducking.enabled)
    }

    pub fn fastest(&self) -> Speed {
        let most = (self.end - self.start).0 * 100 / MIN_CLIP.0;
        let most = u32::try_from(most).unwrap_or(u32::MAX).clamp(100, 800);
        Speed::from_percent(most).unwrap_or(self.speed)
    }

    pub fn frames_of_a_round(&self, fps: FrameRate) -> f64 {
        (self.end - self.start).0 as f64 / a_frame(fps, self.speed)
    }

    pub fn rounds(&self, fps: FrameRate, seen: &Range<i64>) -> Vec<Part> {
        let (from, to) = (self.frames.start as f64, self.frames.end as f64);
        if !self.repeats() {
            return vec![Part {
                frames: from..to,
                start: self.start,
                speed: self.speed,
            }];
        }
        let (a_frame, round) = (a_frame(fps, self.speed), self.frames_of_a_round(fps));
        let first = from - (self.begins - self.start).0 as f64 / a_frame;
        let skipped = ((seen.start as f64 - first) / round).floor().max(0.);
        let rounds = (0..).map(|i| first + round * (skipped + f64::from(i)));
        let rounds = rounds.take_while(|start| *start < to.min(seen.end as f64));
        let rounds = rounds.map(|start| {
            let shown = start.max(from);
            Part {
                frames: shown..(start + round).min(to),
                start: self.start + Ticks(((shown - start) * a_frame) as i64),
                speed: self.speed,
            }
        });
        rounds.collect()
    }

    fn in_media(&self, fps: FrameRate, frames: i64) -> Ticks {
        let start = self.frames.start;
        let time = fps.frame_start(start + frames) - fps.frame_start(start);
        Ticks(time.0 * i64::from(self.speed.percent()) / 100)
    }

    fn room(&self, map: &TimeMap, grip: Grip) -> Range<i64> {
        let Range { start, end } = self.frames;
        let a_frame = a_frame(map.fps(), self.speed);
        match grip {
            Grip::Body => 0..map.frames() + end - start,
            Grip::Edge(_) if self.repeats() => 0..map.frames(),
            Grip::Edge(_) => {
                let first = start - whole_frames(self.start, a_frame);
                let last = start + whole_frames(self.duration - self.start, a_frame);
                first.max(0)..last
            }
        }
    }

    pub fn held(&self, map: &TimeMap, grip: Grip) -> Held {
        // All the rounds together are at least this long, however slow they are.
        let speed = if self.repeats() {
            Speed::NORMAL
        } else {
            self.speed
        };
        let least = whole_frames(shortest(speed), a_frame(map.fps(), speed));
        let held = Held::new(self.frames.clone(), grip, self.room(map, grip), least);
        match self.repeat {
            Repeat::ToEnd => held.with_its_end_kept(),
            _ => held,
        }
    }

    fn repeat_until(&self, map: &TimeMap, end: i64) -> Repeat {
        if self.frames.start < map.frames() && end >= map.frames() {
            Repeat::ToEnd
        } else {
            Repeat::For(map.fps().frame_start(end) - self.at)
        }
    }

    pub fn moved(&self, map: &TimeMap, grip: Grip, to: &Range<i64>) -> Sound {
        let fps = map.fps();
        let mut sound = Sound {
            frames: to.clone(),
            ..self.clone()
        };
        let least = shortest(self.speed);
        match grip {
            _ if *to == self.frames => {}
            Grip::Body => {}
            Grip::Edge(Edge::End) if self.repeats() => {
                sound.repeat = self.repeat_until(map, to.end);
            }
            Grip::Edge(Edge::Start) if self.repeats() => {}
            Grip::Edge(Edge::Start) => {
                let before = Ticks(self.at.0 * i64::from(self.speed.percent()) / 100);
                let first = (self.start - before).max(Ticks::ZERO);
                let start = self.start + self.in_media(fps, to.start - self.frames.start);
                sound.start = start.min(self.end - least).max(first);
            }
            Grip::Edge(Edge::End) => {
                let end = self.start + self.in_media(fps, to.end - self.frames.start);
                sound.end = end.max(self.start + least).min(self.duration);
            }
        }
        sound
    }

    /// The start and the end of a sound that repeats are times in the video, else in its media.
    fn trim(&self, edge: Edge, fps: FrameRate, id: Ref<SoundId>) -> Op {
        if edge == Edge::End && self.repeat == Repeat::ToEnd {
            let repeat = Some(self.repeat);
            return SoundSet {
                repeat,
                ..SoundSet::new(id)
            }
            .into();
        }
        let (start, end) = if self.repeats() {
            let Range { start, end } = self.frames;
            (fps.frame_start(start), fps.frame_start(end))
        } else {
            (self.start, self.end)
        };
        SoundTrim {
            id,
            start: (edge == Edge::Start).then_some(start),
            end: (edge == Edge::End).then_some(end),
        }
        .into()
    }

    pub fn is_too_short_to_split(&self, fps: FrameRate, frame: i64) -> bool {
        if self.repeats() {
            let before = fps.frame_start(frame) - self.at;
            return before.min(self.length - before) < MIN_CLIP;
        }
        let before = self.in_media(fps, frame - self.frames.start);
        let after = self.end - self.start - before;
        before.min(after) < shortest(self.speed)
    }
}

pub(crate) fn own_track(clip: &Clip, audio_index: u32) -> ClipTrack {
    let own = clip.sounds.iter().find(|s| s.audio_index == audio_index);
    own.copied().unwrap_or(ClipTrack::new(audio_index))
}

fn tied(doc: &EditDocument, clip: &Clip, mapped: &MappedClip, audio_index: u32) -> Option<Sound> {
    let own = own_track(clip, audio_index);
    let source = clip.span.source;
    let is_silenced_by_clip = clip.sped_audio == SpedAudio::Mute;
    (!own.removed).then(|| Sound {
        item: Item::TiedSound(clip.id, audio_index),
        row: Kind::Clips,
        media: SoundMedia::Track {
            source,
            audio_index,
        },
        file: None,
        frames: mapped.output(),
        start: clip.span.start,
        end: clip.span.end,
        speed: clip.speed_percent,
        volume: own.volume,
        is_muted: own.mute || is_silenced_by_clip,
        is_silenced_by_clip,
        at: doc.fps.frame_start(mapped.first_frame),
        fade_in: Ticks::ZERO,
        fade_out: Ticks::ZERO,
        repeat: Repeat::No,
        begins: clip.span.start,
        ducking: None,
        length: in_video(clip.span.end - clip.span.start, clip.speed_percent),
        duration: doc.source(source).map_or(clip.span.end, |s| s.duration),
    })
}

fn free(doc: &EditDocument, map: &TimeMap, piece: &SoundPiece) -> Sound {
    let (file, duration) = match piece.media {
        SoundMedia::Track { source, .. } => (None, doc.source(source).map(|s| s.duration)),
        SoundMedia::File { file } => {
            let file = doc.audio.file(file);
            let stem = file.and_then(|f| f.path.file_stem());
            let name = stem.map(|stem| stem.to_string_lossy().into_owned());
            (name, file.map(|f| f.duration))
        }
    };
    let first = doc.fps.nearest_frame(piece.at);
    let length = piece.length_in(map.length());
    let end = doc.fps.nearest_frame(piece.at + length);
    Sound {
        item: Item::FreeSound(piece.id),
        row: Kind::Clips,
        media: piece.media,
        file,
        frames: first..end.max(first + 1),
        start: piece.start,
        end: piece.end,
        speed: piece.speed_percent,
        volume: piece.volume,
        is_muted: piece.mute,
        is_silenced_by_clip: false,
        at: piece.at,
        fade_in: piece.fade_in,
        fade_out: piece.fade_out,
        repeat: piece.repeat,
        begins: piece.begins_at(),
        ducking: piece.ducking,
        length,
        duration: duration.unwrap_or(piece.end),
    }
}

fn in_rows(
    tied: Vec<Sound>,
    free: impl Iterator<Item = Sound>,
    kind: impl Fn(usize) -> Kind,
) -> impl Iterator<Item = Sound> {
    let mut rows = vec![tied];
    for sound in free {
        let is_apart =
            |o: &Sound| o.frames.end <= sound.frames.start || sound.frames.end <= o.frames.start;
        match rows.iter_mut().find(|row| row.iter().all(is_apart)) {
            Some(row) => row.push(sound),
            None => rows.push(vec![sound]),
        }
    }
    let rows = rows.into_iter().enumerate();
    rows.flat_map(move |(i, mut row)| {
        row.sort_by_key(|s| s.frames.start);
        for sound in &mut row {
            sound.row = kind(i);
        }
        row
    })
}

/// Row by row, as the keyboard goes through them.
pub fn sounds(doc: &EditDocument, map: &TimeMap) -> Vec<Sound> {
    let mut pieces: Vec<&SoundPiece> = doc.audio.pieces.iter().collect();
    pieces.sort_by_key(|p| (p.at, p.id));
    let mut all = Vec::new();
    for (index, track) in doc.audio.tracks.iter().enumerate() {
        let clips = doc.clips.iter().zip(map.clips());
        let clips = clips.filter(|(clip, _)| clip.span.source == track.source);
        let tied = clips.filter_map(|(clip, mapped)| tied(doc, clip, mapped, track.audio_index));
        let media = SoundMedia::Track {
            source: track.source,
            audio_index: track.audio_index,
        };
        let own = pieces.iter().filter(|p| p.media == media);
        all.extend(in_rows(
            tied.collect(),
            own.map(|p| free(doc, map, p)),
            |i| match i {
                0 => Kind::Sound(index),
                more => Kind::More(index, more),
            },
        ));
    }
    let files = pieces.iter();
    let files = files.filter(|p| matches!(p.media, SoundMedia::File { .. }));
    all.extend(in_rows(
        Vec::new(),
        files.map(|p| free(doc, map, p)),
        Kind::Files,
    ));
    all
}

/// Only tracks of which no free sound plays the same part: that would then be heard twice.
pub fn restorable(doc: &EditDocument, clip: &Clip) -> Vec<u32> {
    let source = clip.span.source;
    let is_heard = |audio_index: u32| {
        let media = SoundMedia::Track {
            source,
            audio_index,
        };
        let mut pieces = doc.audio.pieces.iter().filter(|p| p.media == media);
        pieces.any(|p| p.start < clip.span.end && p.end > clip.span.start)
    };
    let removed = clip.sounds.iter().filter(|s| s.removed);
    let removed = removed.map(|s| s.audio_index);
    let removed = removed.filter(|i| doc.audio.track(source, *i).is_some());
    removed.filter(|i| !is_heard(*i)).collect()
}

pub(crate) fn set_of(clip: ClipId, audio_index: u32) -> ClipSoundSet {
    ClipSoundSet {
        clip: clip.into(),
        audio_index,
        volume: None,
        mute: None,
        removed: None,
    }
}

/// A tied sound is freed first, in the same step.
pub(crate) fn when_free(item: Item, then: impl FnOnce(Ref<SoundId>) -> Op) -> Vec<Op> {
    match item {
        Item::TiedSound(clip, audio_index) => {
            let name = format!("{clip}-{audio_index}-free");
            let free = SoundFree {
                clip: clip.into(),
                audio_index,
                r#as: Some(name.clone()),
            };
            vec![free.into(), then(Ref::Name(name))]
        }
        Item::FreeSound(id) => vec![then(id.into())],
        _ => Vec::new(),
    }
}

pub(crate) fn freed(items: &[Item], doc: &EditDocument) -> Vec<Item> {
    let is_gone = |item: &&Item| matches!(item, Item::TiedSound(..)) && !item.is_in(doc);
    let gone = items.iter().filter(is_gone).count();
    let pieces = &doc.audio.pieces;
    let mut pieces = pieces[pieces.len().saturating_sub(gone)..].iter();
    let now = items.iter().map(|item| match is_gone(&item) {
        true => pieces.next().map_or(*item, |p| Item::FreeSound(p.id)),
        false => *item,
    });
    now.collect()
}

pub struct Sounds;

impl Parts for Sounds {
    fn pieces(&self, timeline: &Timeline) -> Vec<Piece> {
        let sounds = timeline.sounds.iter();
        let pieces = sounds.map(|sound| Piece {
            item: sound.item,
            places: vec![sound.frames.clone()],
        });
        pieces.collect()
    }

    fn lane(&self, lanes: &mut Lanes, view: &View, row: &Row, cx: &mut Context<Lanes>) -> Lane {
        lane::lane(lanes, view, row, cx)
    }

    fn choices(&self, timeline: &Timeline, _: &Asked, cx: &mut Context<Timeline>) -> Choices {
        menu::choices(timeline, cx)
    }

    fn adds(
        &self,
        timeline: &Timeline,
        here: Option<i64>,
        cx: &mut Context<Timeline>,
    ) -> Vec<MenuEntry> {
        timeline.add_sounds_rows(here, cx).into()
    }

    fn track_mute(
        &self,
        timeline: &Timeline,
        track: Kind,
        cx: &mut Context<Timeline>,
    ) -> Option<MenuEntry> {
        menu::track_mute(timeline, track, cx)
    }

    fn copy(&self, timeline: &Timeline, (item, _): At, cx: &App) -> Option<(String, Vec<Op>)> {
        let ops = timeline.copy_of(item, cx)?;
        Some((fl!("studio-step-sound-duplicate"), ops))
    }

    fn newest(&self, document: &EditDocument) -> Option<Item> {
        document.audio.pieces.last().map(|p| Item::FreeSound(p.id))
    }

    fn removal(&self, item: Item) -> Option<Op> {
        match item {
            Item::TiedSound(clip, audio_index) => {
                let removed = Some(true);
                let set = set_of(clip, audio_index);
                Some(ClipSoundSet { removed, ..set }.into())
            }
            Item::FreeSound(id) => Some(SoundRemove { id: id.into() }.into()),
            _ => None,
        }
    }

    fn removal_label(&self, sounds: usize) -> String {
        fl!("studio-step-sound-remove", sounds = sounds)
    }

    fn goes_along(&self, item: Item, selection: &BTreeSet<Item>) -> bool {
        is_with_its_clip(item, |clip| selection.contains(&Item::Clip(clip)))
    }

    fn split(
        &self,
        timeline: &mut Timeline,
        items: &[Item],
        frame: i64,
        cx: &mut Context<Timeline>,
    ) {
        timeline.split_sounds(items, frame, cx);
    }

    fn can_be_replaced(&self) -> bool {
        true
    }

    fn hold(
        &self,
        timeline: &mut Timeline,
        (item, _): At,
        grip: Grip,
        cx: &mut Context<Timeline>,
    ) -> Option<Held> {
        let sound = timeline.sound(item)?.clone();
        let can_move = timeline.can_be_free(&sound, cx);
        can_move.then(|| sound.held(&timeline.map, grip))
    }

    fn moved(
        &self,
        timeline: &Timeline,
        (item, was): (Item, Item),
        held: &Held,
        to: &Range<i64>,
    ) -> Option<(String, Vec<Op>)> {
        let sound = timeline.sound(item).filter(|_| *to != held.from)?;
        let fps = timeline.map.fps();
        let Grip::Edge(edge) = held.grip else {
            let at = fps.frame_start(to.start);
            let ops = when_free(was, |id| SoundMove { id, at }.into());
            return Some((fl!("studio-step-move-sound"), ops));
        };
        let trimmed = sound.moved(&timeline.map, held.grip, to);
        let ops = when_free(was, |id| trimmed.trim(edge, fps, id));
        Some((fl!("studio-step-sound-trim"), ops))
    }

    fn became(
        &self,
        timeline: &Timeline,
        (item, was): (Item, Item),
        cx: &gpui::App,
    ) -> Option<Item> {
        match was {
            Item::TiedSound(..) => timeline.newest_sound(cx).or(Some(item)),
            _ => Some(item),
        }
    }
}

fn is_with_its_clip(item: Item, is_so: impl Fn(ClipId) -> bool) -> bool {
    match item {
        Item::TiedSound(clip, _) => is_so(clip),
        _ => false,
    }
}
