use super::document::EditDocument;
use super::ids::{IdCounter, ItemId, SoundFileId, SourceId};
use super::image::ImagePlace;
use super::look::VideoStyle;
use super::output::{Ducking, SoundTrack};
use super::sound::{Repeat, SoundMedia};
use super::time::Ticks;
use super::timeline::{
    MIN_CLIP, MaskEffect, Offsets, SourceSpan, SourceTime, UnitRect, ZoomCue, ZoomFocus,
};
use crate::shape::{AnnoShape, ShapeKind};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{path}: {problem}")]
pub struct CheckError {
    pub path: String,
    pub problem: Problem,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Problem {
    #[error("next_id is {0}; use a number from 1 to {max}", max = IdCounter::MAX)]
    BadCounter(u64),
    #[error("{0} is used twice")]
    DuplicateId(String),
    #[error("{id} was never given out; next_id is {next_id}")]
    IdNotGiven { id: String, next_id: u64 },
    #[error("there is no source {0}")]
    UnknownSource(SourceId),
    #[error("{end} is not after the start, {start}")]
    EndNotAfterStart { start: Ticks, end: Ticks },
    #[error("{at} is outside {source_id}, which runs from 0 to {duration}")]
    OutsideSource {
        at: Ticks,
        source_id: SourceId,
        duration: Ticks,
    },
    #[error("the clip is {length} long; the shortest is {min}", min = MIN_CLIP)]
    ClipTooShort { length: Ticks },
    #[error("{value} is outside {min} to {max}")]
    TimeOutOfRange {
        value: Ticks,
        min: Ticks,
        max: Ticks,
    },
    #[error("{value} is outside {min} to {max}")]
    NumberOutOfRange { value: f64, min: f64, max: f64 },
    #[error("a picture is turned by 0, 90, 180 or 270 degrees, not {0}")]
    BadRotation(u16),
    #[error("the rectangle is empty or leaves the picture")]
    BadRect,
    #[error("overlaps {0}")]
    Overlaps(String),
    #[error("a redaction or highlight belongs in masks")]
    NotAnAnnotation,
    #[error("sound track {audio_index} of {source_id} is listed twice")]
    DuplicateTrack {
        source_id: SourceId,
        audio_index: u32,
    },
    #[error("{source_id} has no sound track {audio_index}")]
    UnknownTrack {
        source_id: SourceId,
        audio_index: u32,
    },
    #[error("there is no sound file {0}")]
    UnknownFile(SoundFileId),
    #[error("{at} is outside {file}, which runs from 0 to {duration}")]
    OutsideFile {
        at: Ticks,
        file: SoundFileId,
        duration: Ticks,
    },
    #[error("the sound is {length} long; the shortest is {min}", min = MIN_CLIP)]
    SoundTooShort { length: Ticks },
    #[error("the fades are longer than the piece, which lasts {length}")]
    FadesTooLong { length: Ticks },
}

impl EditDocument {
    pub fn check(&self) -> Result<(), Vec<CheckError>> {
        let mut c = Checker {
            next_id: self.next_id.next_number(),
            durations: self.sources.iter().map(|s| (s.id, s.duration)).collect(),
            errors: Vec::new(),
        };
        if !(1..=IdCounter::MAX).contains(&c.next_id) {
            c.fail("next_id".into(), Problem::BadCounter(c.next_id));
        }
        c.ids("sources", self.sources.iter().map(|s| s.id));
        c.ids("clips", self.clips.iter().map(|x| x.id));
        c.ids("zoom.cues", self.zoom.cues.iter().map(|x| x.id));
        c.ids("masks", self.masks.iter().map(|x| x.id));
        c.ids("annotations", self.annotations.iter().map(|x| x.id));
        c.ids("title_cards", self.title_cards.iter().map(|x| x.id));
        c.ids("scenes", self.scenes.iter().map(|x| x.id));
        c.ids("markers", self.markers.iter().map(|x| x.id));
        c.ids("audio.files", self.audio.files.iter().map(|x| x.id));
        c.ids("audio.pieces", self.audio.pieces.iter().map(|x| x.id));
        c.ids("images", self.images.iter().map(|x| x.id));
        c.timeline(self);
        c.look(self);
        c.sound(self);
        c.clip_sounds(self);
        c.pieces(self);
        c.images(self);
        if c.errors.is_empty() {
            Ok(())
        } else {
            Err(c.errors)
        }
    }
}

struct Checker {
    next_id: u64,
    durations: HashMap<SourceId, Ticks>,
    errors: Vec<CheckError>,
}

impl Checker {
    fn fail(&mut self, path: String, problem: Problem) {
        self.errors.push(CheckError { path, problem });
    }

    fn ids<I: ItemId>(&mut self, list: &str, ids: impl Iterator<Item = I>) {
        let mut seen = HashSet::new();
        for (i, id) in ids.enumerate() {
            let path = format!("{list}[{i}].id");
            if id.number() >= self.next_id {
                let next_id = self.next_id;
                let id = id.to_string();
                self.fail(path, Problem::IdNotGiven { id, next_id });
            } else if !seen.insert(id) {
                self.fail(path, Problem::DuplicateId(id.to_string()));
            }
        }
    }

    fn duration(&mut self, path: &str, source: SourceId) -> Option<Ticks> {
        let duration = self.durations.get(&source).copied();
        if duration.is_none() {
            self.fail(format!("{path}.source"), Problem::UnknownSource(source));
        }
        duration
    }

    fn span(&mut self, path: &str, span: SourceSpan) -> bool {
        let Some(duration) = self.duration(path, span.source) else {
            return false;
        };
        let source_id = span.source;
        self.part(path, span.start, span.end, duration, |at| {
            Problem::OutsideSource {
                at,
                source_id,
                duration,
            }
        })
    }

    fn part(
        &mut self,
        path: &str,
        start: Ticks,
        end: Ticks,
        duration: Ticks,
        outside: impl Fn(Ticks) -> Problem,
    ) -> bool {
        let before = self.errors.len();
        for (field, at) in [("start", start), ("end", end)] {
            if !(Ticks::ZERO..=duration).contains(&at) {
                self.fail(format!("{path}.{field}"), outside(at));
            }
        }
        if end <= start {
            let problem = Problem::EndNotAfterStart { start, end };
            self.fail(format!("{path}.end"), problem);
        }
        self.errors.len() == before
    }

    fn moment(&mut self, path: &str, t: SourceTime) {
        let Some(duration) = self.duration(path, t.source) else {
            return;
        };
        if !(Ticks::ZERO..=duration).contains(&t.at) {
            self.fail(
                format!("{path}.at"),
                Problem::OutsideSource {
                    at: t.at,
                    source_id: t.source,
                    duration,
                },
            );
        }
    }

    fn time(&mut self, path: String, value: Ticks, min: Ticks, max: Ticks) {
        if !(min..=max).contains(&value) {
            self.fail(path, Problem::TimeOutOfRange { value, min, max });
        }
    }

    fn number(&mut self, path: String, value: f64, min: f64, max: f64) {
        if !(min..=max).contains(&value) {
            self.fail(path, Problem::NumberOutOfRange { value, min, max });
        }
    }

    fn rect(&mut self, path: String, r: UnitRect) {
        // Fractions such as 0.7 + 0.3 add up to a hair over 1.
        let edge = 1.0 + 1e-9;
        let inside = r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= edge && r.y + r.h <= edge;
        if !(inside && r.w > 0.0 && r.h > 0.0) {
            self.fail(path, Problem::BadRect);
        }
    }

    fn timeline(&mut self, doc: &EditDocument) {
        for (i, s) in doc.sources.iter().enumerate() {
            let path = format!("sources[{i}]");
            self.time(format!("{path}.duration"), s.duration, Ticks(1), Ticks::MAX);
            self.number(format!("{path}.width"), s.width.into(), 1.0, 32768.0);
            self.number(format!("{path}.height"), s.height.into(), 1.0, 32768.0);
            if !matches!(s.rotation, 0 | 90 | 180 | 270) {
                let problem = Problem::BadRotation(s.rotation);
                self.fail(format!("{path}.rotation"), problem);
            }
            let o = s.offsets;
            for (name, offset) in [("mic", o.mic), ("system", o.system), ("camera", o.camera)] {
                let path = format!("{path}.offsets.{name}");
                self.time(path, offset, -Offsets::LIMIT, Offsets::LIMIT);
            }
        }
        for (i, clip) in doc.clips.iter().enumerate() {
            let path = format!("clips[{i}].span");
            if self.span(&path, clip.span) {
                let length = clip.shorter_length();
                if length < MIN_CLIP {
                    self.fail(path, Problem::ClipTooShort { length });
                }
            }
        }
        for (i, cue) in doc.zoom.cues.iter().enumerate() {
            let path = format!("zoom.cues[{i}]");
            self.span(&format!("{path}.span"), cue.span);
            self.number(format!("{path}.scale"), cue.scale, 1.0, ZoomCue::MAX_SCALE);
            if let ZoomFocus::Pinned { x, y } = cue.focus {
                self.number(format!("{path}.focus.x"), x, 0.0, 1.0);
                self.number(format!("{path}.focus.y"), y, 0.0, 1.0);
            }
        }
        for (i, mask) in doc.masks.iter().enumerate() {
            let path = format!("masks[{i}]");
            self.span(&format!("{path}.span"), mask.span);
            self.rect(format!("{path}.rect"), mask.rect);
            let (name, value, min, max) = match mask.effect {
                MaskEffect::Blur { amount } => ("amount", amount, 0.0, 1.0),
                MaskEffect::Pixelate { block } => ("block", block, 4.0 / 1080.0, 80.0 / 1080.0),
                MaskEffect::Highlight { dim } => ("dim", dim, 0.0, 1.0),
            };
            self.number(format!("{path}.effect.{name}"), value, min, max);
        }
        for (i, a) in doc.annotations.iter().enumerate() {
            let path = format!("annotations[{i}]");
            self.span(&format!("{path}.span"), a.span);
            self.fades(&path, a.fade_in, a.fade_out);
            if !is_annotation(&a.shape) {
                self.fail(format!("{path}.shape.kind"), Problem::NotAnAnnotation);
            }
        }
        for (i, card) in doc.title_cards.iter().enumerate() {
            let path = format!("title_cards[{i}]");
            self.span(&format!("{path}.span"), card.span);
            self.fades(&path, card.fade_in, card.fade_out);
        }
        self.scenes(doc);
        for (i, m) in doc.markers.iter().enumerate() {
            self.moment(&format!("markers[{i}].time"), m.time);
        }
        if let Some(crop) = doc.crop {
            self.rect("crop".into(), crop);
        }
        if let Some(cover) = doc.cover_frame {
            self.moment("cover_frame", cover);
        }
        if let Some(range) = doc.range {
            self.moment("range.start", range.start);
            self.moment("range.end", range.end);
            if range.start.source == range.end.source && range.end.at <= range.start.at {
                let (start, end) = (range.start.at, range.end.at);
                self.fail(
                    "range.end.at".into(),
                    Problem::EndNotAfterStart { start, end },
                );
            }
        }
    }

    fn fades(&mut self, path: &str, fade_in: Ticks, fade_out: Ticks) {
        for (name, fade) in [("fade_in", fade_in), ("fade_out", fade_out)] {
            self.time(format!("{path}.{name}"), fade, Ticks::ZERO, Ticks::MAX);
        }
    }

    fn fades_fit(&mut self, path: &str, fade_in: Ticks, fade_out: Ticks, length: Ticks) {
        if fade_in + fade_out > length {
            let last = if fade_in > length {
                "fade_in"
            } else {
                "fade_out"
            };
            self.fail(format!("{path}.{last}"), Problem::FadesTooLong { length });
        }
    }

    fn scenes(&mut self, doc: &EditDocument) {
        let mut sound: Vec<usize> = Vec::new();
        for (i, scene) in doc.scenes.iter().enumerate() {
            if self.span(&format!("scenes[{i}].span"), scene.span) {
                sound.push(i);
            }
        }
        sound.sort_by_key(|&i| (doc.scenes[i].span.source, doc.scenes[i].span.start));
        for pair in sound.windows(2) {
            let (a, b) = (&doc.scenes[pair[0]], &doc.scenes[pair[1]]);
            if a.span.source == b.span.source && b.span.start < a.span.end {
                self.fail(
                    format!("scenes[{}].span", pair[1]),
                    Problem::Overlaps(a.id.to_string()),
                );
            }
        }
    }

    fn look(&mut self, doc: &EditDocument) {
        let VideoStyle {
            cursor,
            keys,
            watermark,
            ..
        } = &doc.style;
        for (path, value, min, max) in [
            ("style.padding", doc.style.padding, 0.0, 0.45),
            ("style.corner_radius", doc.style.corner_radius, 0.0, 0.5),
            ("style.shadow", doc.style.shadow, 0.0, 1.0),
            ("style.inset", doc.style.inset, 0.0, 0.45),
            ("style.motion_blur", doc.style.motion_blur, 0.0, 1.0),
            ("style.cursor.scale", cursor.scale, 0.25, 5.0),
            ("style.cursor.click_scale", cursor.click_scale, 0.1, 1.0),
            ("style.cursor.motion_blur", cursor.motion_blur, 0.0, 1.0),
            (
                "style.cursor.ripple.strength",
                cursor.ripple.strength,
                0.0,
                1.0,
            ),
            ("style.cursor.ripple.scale", cursor.ripple.scale, 0.25, 3.0),
            ("style.keys.scale", keys.scale, 0.25, 5.0),
            ("camera.size", doc.camera.size, 0.05, 1.0),
            ("camera.zoom_scale", doc.camera.zoom_scale, 0.1, 1.0),
            ("captions.style.size", doc.captions.style.size, 0.01, 0.5),
        ] {
            self.number(path.into(), value, min, max);
        }
        for (path, value) in [
            ("style.cursor.idle_delay", cursor.idle_delay),
            ("style.cursor.idle_fade_out", cursor.idle_fade_out),
            ("style.cursor.idle_fade_in", cursor.idle_fade_in),
            ("style.cursor.click_time", cursor.click_time),
            ("style.cursor.ripple.duration", cursor.ripple.duration),
            ("style.keys.linger", keys.linger),
            ("style.keys.fade", keys.fade),
        ] {
            self.time(path.into(), value, Ticks::ZERO, Ticks::MAX);
        }
        if let Some(w) = watermark {
            self.number("style.watermark.size".into(), w.size, 0.01, 1.0);
            self.number("style.watermark.opacity".into(), w.opacity, 0.0, 1.0);
        }
    }

    fn sound(&mut self, doc: &EditDocument) {
        let mut seen = HashSet::new();
        for (i, t) in doc.audio.tracks.iter().enumerate() {
            let path = format!("audio.tracks[{i}]");
            self.duration(&path, t.source);
            if !seen.insert((t.source, t.audio_index)) {
                self.fail(
                    format!("{path}.audio_index"),
                    Problem::DuplicateTrack {
                        source_id: t.source,
                        audio_index: t.audio_index,
                    },
                );
            }
            let max = SoundTrack::MAX_VOLUME;
            self.number(format!("{path}.volume"), t.volume, 0.0, max);
        }
        if let Some(m) = &doc.audio.music {
            let max = SoundTrack::MAX_VOLUME;
            self.number("audio.music.volume".into(), m.volume, 0.0, max);
            self.ducking("audio.music", &m.ducking);
        }
        let lufs = doc.audio.loudness.target_lufs;
        self.number("audio.loudness.target_lufs".into(), lufs, -24.0, -14.0);
    }

    fn ducking(&mut self, path: &str, d: &Ducking) {
        self.number(format!("{path}.ducking.ratio"), d.ratio, 1.0, 20.0);
        let threshold = format!("{path}.ducking.threshold");
        self.number(threshold, d.threshold, 0.001, 1.0);
    }

    fn clip_sounds(&mut self, doc: &EditDocument) {
        for (i, clip) in doc.clips.iter().enumerate() {
            let source_id = clip.span.source;
            let mut seen = HashSet::new();
            for (j, sound) in clip.sounds.iter().enumerate() {
                let path = format!("clips[{i}].sounds[{j}]");
                let audio_index = sound.audio_index;
                if !seen.insert(audio_index) {
                    let problem = Problem::DuplicateTrack {
                        source_id,
                        audio_index,
                    };
                    self.fail(format!("{path}.audio_index"), problem);
                } else if self.durations.contains_key(&source_id) {
                    self.track(&path, doc, source_id, audio_index);
                }
                let max = SoundTrack::MAX_VOLUME;
                self.number(format!("{path}.volume"), sound.volume, 0.0, max);
            }
        }
    }

    fn track(&mut self, path: &str, doc: &EditDocument, source_id: SourceId, audio_index: u32) {
        if doc.audio.track(source_id, audio_index).is_none() {
            let problem = Problem::UnknownTrack {
                source_id,
                audio_index,
            };
            self.fail(format!("{path}.audio_index"), problem);
        }
    }

    fn pieces(&mut self, doc: &EditDocument) {
        for (i, file) in doc.audio.files.iter().enumerate() {
            let path = format!("audio.files[{i}].duration");
            self.time(path, file.duration, Ticks(1), Ticks::MAX);
        }
        for (i, piece) in doc.audio.pieces.iter().enumerate() {
            let path = format!("audio.pieces[{i}]");
            let (start, end) = (piece.start, piece.end);
            let is_inside = match piece.media {
                SoundMedia::Track {
                    source,
                    audio_index,
                } => {
                    let media = format!("{path}.media");
                    self.duration(&media, source).is_some_and(|duration| {
                        self.track(&media, doc, source, audio_index);
                        self.part(&path, start, end, duration, |at| Problem::OutsideSource {
                            at,
                            source_id: source,
                            duration,
                        })
                    })
                }
                SoundMedia::File { file } => match doc.audio.file(file).map(|f| f.duration) {
                    Some(duration) => self.part(&path, start, end, duration, |at| {
                        Problem::OutsideFile { at, file, duration }
                    }),
                    None => {
                        self.fail(format!("{path}.media.file"), Problem::UnknownFile(file));
                        false
                    }
                },
            };
            self.time(format!("{path}.at"), piece.at, Ticks::ZERO, Ticks::MAX);
            let max = SoundTrack::MAX_VOLUME;
            self.number(format!("{path}.volume"), piece.volume, 0.0, max);
            if let Some(ducking) = &piece.ducking {
                self.ducking(&path, ducking);
            }
            let before = self.errors.len();
            if let Repeat::For(length) = piece.repeat {
                self.time(
                    format!("{path}.repeat.length"),
                    length,
                    MIN_CLIP,
                    Ticks::MAX,
                );
            }
            self.fades(&path, piece.fade_in, piece.fade_out);
            let are_times = self.errors.len() == before;
            if !is_inside {
                continue;
            }
            if let Some(value) = piece.begins {
                self.time(format!("{path}.begins"), value, start, end - Ticks(1));
            }
            let shorter = piece.shorter_length();
            if shorter < MIN_CLIP {
                self.fail(path.clone(), Problem::SoundTooShort { length: shorter });
            }
            // The video may get shorter than the fades of a piece that lasts as long as it.
            let length = piece.own_length().unwrap_or(Ticks::MAX);
            if are_times {
                self.fades_fit(&path, piece.fade_in, piece.fade_out, length);
            }
        }
    }

    fn images(&mut self, doc: &EditDocument) {
        for (i, image) in doc.images.iter().enumerate() {
            let path = format!("images[{i}]");
            self.number(format!("{path}.width"), image.width.into(), 1.0, 32768.0);
            self.number(format!("{path}.height"), image.height.into(), 1.0, 32768.0);
            self.time(format!("{path}.at"), image.at, Ticks::ZERO, Ticks::MAX);
            if let ImagePlace::Free { x, y, width } = image.place {
                let (min, max) = (ImagePlace::MIN_WIDTH, ImagePlace::MAX_WIDTH);
                self.number(format!("{path}.place.x"), x, 0.0, 1.0);
                self.number(format!("{path}.place.y"), y, 0.0, 1.0);
                self.number(format!("{path}.place.width"), width, min, max);
            }
            self.number(format!("{path}.opacity"), image.opacity, 0.0, 1.0);
            self.number(format!("{path}.corners"), image.corners, 0.0, 0.5);
            let before = self.errors.len();
            let length = image.length;
            self.time(format!("{path}.length"), length, MIN_CLIP, Ticks::MAX);
            self.fades(&path, image.fade_in, image.fade_out);
            if self.errors.len() == before {
                self.fades_fit(&path, image.fade_in, image.fade_out, length);
            }
        }
    }
}

/// These two change the pixels under them, which an annotation's own picture cannot do.
fn is_annotation(shape: &AnnoShape) -> bool {
    !matches!(
        shape.kind,
        ShapeKind::Redaction(_) | ShapeKind::Highlight(_)
    )
}
