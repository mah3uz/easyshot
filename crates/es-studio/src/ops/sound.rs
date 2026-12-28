use super::edit::{Edit, Result, fail};
use super::wire::{As, Given, OutputSpan, Ref, Secs};
use crate::sound_plan::NEAR;
use crate::time_map::TimeMap;
use es_model::studio::*;
use std::path::{Path, PathBuf};

adds! {
    /// The sound of a clip's track in that clip alone; "removed": false brings it back.
    ClipSoundSet {
        clip: Ref<ClipId> = "As::<Ref<ClipId>>",
        audio_index: u32 = "As::<u32>",
        ? volume: f64 = "Given::<f64>",
        ? mute: bool = "Given::<bool>",
        ? removed: bool = "Given::<bool>",
    }

    /// Makes the sound of a clip's track a piece of its own, in the same place.
    SoundFree {
        clip: Ref<ClipId> = "As::<Ref<ClipId>>",
        audio_index: u32 = "As::<u32>",
        ? r#as: String = "Given::<String>",
    }

    /// `at` is a time in the video; `start` and `end` are times in the file, all of it if left out.
    SoundAdd {
        path: PathBuf = "As::<PathBuf>",
        duration: Ticks = "As::<Secs>",
        at: Ticks = "As::<Secs>",
        ? start: Ticks = "Given::<Secs>",
        ? end: Ticks = "Given::<Secs>",
        ? r#as: String = "Given::<String>",
    }

    /// Another file in the same place, from its start and no longer than before.
    SoundReplace {
        id: Ref<SoundId> = "As::<Ref<SoundId>>",
        path: PathBuf = "As::<PathBuf>",
        duration: Ticks = "As::<Secs>",
    }

    /// `at` is a time in the video.
    SoundMove {
        id: Ref<SoundId> = "As::<Ref<SoundId>>",
        at: Ticks = "As::<Secs>",
    }

    /// Times in the sound's own file or source; what stays keeps its place in the video.
    SoundTrim {
        id: Ref<SoundId> = "As::<Ref<SoundId>>",
        ? start: Ticks = "Given::<Secs>",
        ? end: Ticks = "Given::<Secs>",
    }

    /// Divides a sound at a time of the video; the later half is the new one.
    SoundSplit {
        id: Ref<SoundId> = "As::<Ref<SoundId>>",
        output_at: Ticks = "As::<Secs>",
        ? r#as: String = "Given::<String>",
    }

    SoundRemove {
        id: Ref<SoundId> = "As::<Ref<SoundId>>",
    }
}

item_changes! {
    SoundSet for SoundId, SoundPiece {
        + fade_in: Ticks = "Given::<Secs>",
        + fade_out: Ticks = "Given::<Secs>",
        volume: f64 = "Given::<f64>",
        mute: bool = "Given::<bool>",
        speed_percent: Speed = "Given::<Speed>",
    }
}

fn div_round(n: i64, d: i64) -> i64 {
    (2 * n + d).div_euclid(2 * d)
}

fn percent(speed: Speed) -> i64 {
    speed.percent().into()
}

fn shortest(speed: Speed) -> Ticks {
    Ticks(div_round(MIN_CLIP.0 * percent(speed).max(100), 100))
}

fn reach(path: &str, at: Ticks, first: Ticks, last: Ticks) -> Result<Ticks> {
    // A limit echoed in milliseconds can be a hair past the real one.
    let hair = Ticks::from_millis(1);
    if first <= last && first - hair < at && at < last + hair {
        return Ok(at.max(first).min(last));
    }
    let range = format!("use a time from {first} to {last}");
    fail(path, format!("{at} is out of reach; {range}"))
}

fn ends(
    (start, end): (Option<Ticks>, Option<Ticks>),
    now: (Ticks, Ticks),
    first: Ticks,
    duration: Ticks,
    shortest: Ticks,
) -> Result<(Ticks, Ticks)> {
    let last = if end.is_some() { duration } else { now.1 };
    let start = start.map(|at| reach("start", at, first, last - shortest));
    let start = start.transpose()?.unwrap_or(now.0);
    let end = end.map(|at| reach("end", at, start + shortest, duration));
    Ok((start, end.transpose()?.unwrap_or(now.1)))
}

fn fit_fades(piece: &mut SoundPiece) {
    let length = piece.length();
    piece.fade_in = piece.fade_in.min(length);
    piece.fade_out = piece.fade_out.min(length - piece.fade_in);
}

fn tell_place(edit: &mut Edit, piece: &SoundPiece) {
    let end = Ticks(piece.at.0.saturating_add(piece.length().0));
    let start = piece.at;
    edit.times.output = vec![OutputSpan { start, end }];
}

fn put(edit: &mut Edit, index: usize, piece: SoundPiece) {
    tell_place(edit, &piece);
    edit.place = format!("audio.pieces[{index}]");
    edit.doc.audio.pieces[index] = piece;
}

fn media_duration(doc: &EditDocument, media: SoundMedia) -> Ticks {
    let duration = match media {
        SoundMedia::Track { source, .. } => doc.source(source).map(|s| s.duration),
        SoundMedia::File { file } => doc.audio.file(file).map(|f| f.duration),
    };
    duration.unwrap_or_default()
}

fn file_at(
    edit: &mut Edit,
    path: &Path,
    duration: Ticks,
    shortest: Ticks,
    replaced: Option<SoundId>,
) -> Result<SoundFile> {
    if !(shortest..=Ticks::MAX).contains(&duration) {
        let range = format!("use a file from {shortest} to {} long", Ticks::MAX);
        return fail("duration", format!("{duration} is out of range; {range}"));
    }
    let known = edit.doc.audio.files.iter().position(|f| f.path == path);
    let Some(index) = known else {
        let file = SoundFile {
            id: edit.mint()?,
            path: path.into(),
            duration,
        };
        edit.doc.audio.files.push(file.clone());
        return Ok(file);
    };
    let Audio { files, pieces, .. } = &mut edit.doc.audio;
    let file = &mut files[index];
    if (duration - file.duration).0.abs() >= Ticks::from_millis(1).0 {
        let media = SoundMedia::File { file: file.id };
        let others = pieces.iter().filter(|p| p.media == media);
        let others = others.filter(|p| Some(p.id) != replaced && p.end > duration);
        if let Some(longest) = others.max_by_key(|p| p.end) {
            let (id, end) = (longest.id, longest.end);
            let message = format!("{duration} is too short: {id} plays this file up to {end}");
            return fail("duration", format!("{message}; trim {id} first"));
        }
        file.duration = duration;
    }
    Ok(file.clone())
}

fn drop_unused(doc: &mut EditDocument, media: SoundMedia) {
    let SoundMedia::File { file } = media else {
        return;
    };
    if doc.audio.pieces.iter().all(|p| p.media != media) {
        doc.audio.files.retain(|f| f.id != file);
    }
}

impl ClipSoundSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<Clip>("clip", &self.clip)?;
        let audio_index = self.audio_index;
        edit.track(edit.doc.clips[index].span.source, audio_index)?;
        let sounds = &mut edit.doc.clips[index].sounds;
        let known = sounds.iter().position(|s| s.audio_index == audio_index);
        let place = known.unwrap_or(sounds.len());
        if known.is_none() {
            sounds.push(ClipTrack::new(audio_index));
        }
        let sound = &mut sounds[place];
        sound.volume = self.volume.unwrap_or(sound.volume);
        sound.mute = self.mute.unwrap_or(sound.mute);
        sound.removed = self.removed.unwrap_or(sound.removed);
        if *sound == ClipTrack::new(audio_index) {
            sounds.remove(place);
        }
        edit.place = format!("clips[{index}].sounds[{place}]");
        Ok(())
    }
}

impl SoundFree {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<Clip>("clip", &self.clip)?;
        let clip = edit.doc.clips[index].clone();
        let (id, audio_index, source) = (clip.id, self.audio_index, clip.span.source);
        edit.track(source, audio_index)?;
        if clip.sped_audio == SpedAudio::Mute {
            let fix = "set its sped_audio to keep_pitch with clip_set first";
            return fail("clip", format!("the sound of {id} is muted; {fix}"));
        }
        let own = clip.sounds.iter().find(|s| s.audio_index == audio_index);
        let own = own.copied().unwrap_or(ClipTrack::new(audio_index));
        if own.removed {
            let gone = format!("sound track {audio_index} of {id} is removed");
            let fix = "bring it back with clip_sound_set first";
            return fail("audio_index", format!("{gone}; {fix}"));
        }

        let media = SoundMedia::Track {
            source,
            audio_index,
        };
        let (at, end) = {
            let map = TimeMap::new(&edit.doc);
            let frames = map.clips()[index].output();
            let fps = map.fps();
            (fps.frame_start(frames.start), fps.frame_start(frames.end))
        };
        let mut piece = SoundPiece::new(edit.mint()?, media, clip.span.start, clip.span.end, at);
        piece.speed_percent = clip.speed_percent;
        piece.volume = own.volume;
        piece.mute = own.mute;
        // A clip is heard until its last frame ends, which can be half a frame off its span.
        if (at + piece.length() - end).0.abs() > NEAR {
            let heard = div_round((end - at).0 * percent(piece.speed_percent), 100);
            let least = piece.start + shortest(piece.speed_percent);
            let most = media_duration(&edit.doc, media);
            piece.end = (piece.start + Ticks(heard)).max(least).min(most);
        }

        let removed = ClipTrack {
            removed: true,
            ..own
        };
        let sounds = &mut edit.doc.clips[index].sounds;
        sounds.retain(|s| s.audio_index != audio_index);
        sounds.push(removed);
        tell_place(edit, &piece);
        edit.add(&self.r#as, piece)
    }
}

impl SoundAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let file = file_at(edit, &self.path, self.duration, MIN_CLIP, None)?;
        let all = (Ticks::ZERO, file.duration);
        let given = (self.start, self.end);
        let (start, end) = ends(given, all, Ticks::ZERO, file.duration, MIN_CLIP)?;
        let media = SoundMedia::File { file: file.id };
        let piece = SoundPiece::new(edit.mint()?, media, start, end, self.at);
        tell_place(edit, &piece);
        edit.add(&self.r#as, piece)
    }
}

impl SoundReplace {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<SoundPiece>("id", &self.id)?;
        let mut piece = edit.doc.audio.pieces[index].clone();
        let least = shortest(piece.speed_percent);
        let file = file_at(edit, &self.path, self.duration, least, Some(piece.id))?;
        let old = std::mem::replace(&mut piece.media, SoundMedia::File { file: file.id });
        piece.end = (piece.end - piece.start).min(file.duration);
        piece.start = Ticks::ZERO;
        fit_fades(&mut piece);
        put(edit, index, piece);
        drop_unused(&mut edit.doc, old);
        Ok(())
    }
}

impl SoundMove {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<SoundPiece>("id", &self.id)?;
        let mut piece = edit.doc.audio.pieces[index].clone();
        piece.at = self.at;
        put(edit, index, piece);
        Ok(())
    }
}

impl SoundTrim {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<SoundPiece>("id", &self.id)?;
        let given = (self.start, self.end);
        if given == (None, None) {
            return fail("", "give start, end or both");
        }
        let mut piece = edit.doc.audio.pieces[index].clone();
        let speed = piece.speed_percent;
        let before_it = Ticks(piece.at.0 * percent(speed) / 100);
        let first = (piece.start - before_it).max(Ticks::ZERO);
        let duration = media_duration(&edit.doc, piece.media);
        let now = (piece.start, piece.end);
        let (start, end) = ends(given, now, first, duration, shortest(speed))?;
        let stays = piece.at + piece.length();
        piece.start = start;
        piece.at = stays - piece.length();
        piece.end = end;
        fit_fades(&mut piece);
        put(edit, index, piece);
        Ok(())
    }
}

impl SoundSplit {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<SoundPiece>("id", &self.id)?;
        let mut first = edit.doc.audio.pieces[index].clone();
        let percent = percent(first.speed_percent);
        let least = shortest(first.speed_percent);
        let earliest = first.at - Ticks((-least.0 * 100).div_euclid(percent));
        let most = first.end - first.start - least;
        let latest = first.at + Ticks((most.0 * 100).div_euclid(percent));
        if latest < earliest {
            let (id, length) = (first.id, first.length());
            let message = format!("{id} is {length} long, too short to divide");
            let rule = format!("each half needs {}", earliest - first.at);
            return fail("id", format!("{message}; {rule}"));
        }
        let cut = reach("output_at", self.output_at, earliest, latest)?;
        let middle = first.start + Ticks(div_round((cut - first.at).0 * percent, 100));

        let mut second = SoundPiece {
            id: edit.mint()?,
            start: middle,
            at: cut,
            fade_in: Ticks::ZERO,
            ..first.clone()
        };
        first.end = middle;
        first.fade_out = Ticks::ZERO;
        fit_fades(&mut first);
        fit_fades(&mut second);
        put(edit, index, first);
        edit.times.output.clear();
        edit.times.output_at = Some(cut);
        edit.add(&self.r#as, second)
    }
}

impl SoundSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<SoundPiece>("id", &self.id)?;
        let mut piece = edit.doc.audio.pieces[index].clone();
        self.change(&mut piece);
        let media = piece.end - piece.start;
        if media < shortest(piece.speed_percent) {
            let fastest = media.0 * 100 / MIN_CLIP.0;
            let message = format!("the sound would be {} long", piece.length());
            let fix = format!("use a speed up to {fastest}");
            return fail("speed_percent", format!("{message}; {fix}"));
        }
        fit_fades(&mut piece);
        let length = piece.length();
        if let Some(fade_in) = self.fade_in {
            let taken = self.fade_out.map_or(piece.fade_out, |_| Ticks::ZERO);
            piece.fade_in = reach("fade_in", fade_in, Ticks::ZERO, length - taken)?;
        }
        if let Some(fade_out) = self.fade_out {
            let room = length - piece.fade_in;
            piece.fade_out = reach("fade_out", fade_out, Ticks::ZERO, room)?;
        }
        put(edit, index, piece);
        Ok(())
    }
}

impl SoundRemove {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<SoundPiece>("id", &self.id)?;
        let gone = edit.doc.audio.pieces.remove(index);
        drop_unused(&mut edit.doc, gone.media);
        Ok(())
    }
}
