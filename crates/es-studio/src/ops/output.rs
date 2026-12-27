use super::change::Change;
use super::edit::{Edit, Result, fail, listed};
use super::look::with_file;
use super::wire::{As, Fps, Given, Hex, Moment, Nullable, OrNull, Ref, Secs};
use es_geom::Rgba;
use es_model::studio::*;
use es_model::{AudioTrack, FontFamily};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

changes! {
    OffsetChange of Offsets {
        mic: Ticks = "Given::<Secs>",
        system: Ticks = "Given::<Secs>",
        camera: Ticks = "Given::<Secs>",
    }

    DuckingChange of Ducking {
        enabled: bool = "Given::<bool>",
        ratio: f64 = "Given::<f64>",
        threshold: f64 = "Given::<f64>",
    }

    LoudnessSet of Loudness {
        enabled: bool = "Given::<bool>",
        target_lufs: f64 = "Given::<f64>",
    }

    CaptionStyleSet of CaptionStyle {
        font_family: FontFamily = "Given::<FontFamily>",
        size: f64 = "Given::<f64>",
        color: Rgba = "Given::<Hex>",
        background: Rgba = "Given::<Hex>",
        spoken_word_color: Option<Rgba> = "Nullable::<Hex>",
        position: CaptionPosition = "Given::<CaptionPosition>",
        max_chars: u32 = "Given::<u32>",
        max_lines: u32 = "Given::<u32>",
    }

    ExportSet of ExportSettings {
        format: ExportFormat = "Given::<ExportFormat>",
        size: ExportSize = "Given::<ExportSize>",
        fps: FrameRate = "Given::<Fps>",
        quality: ExportQuality = "Given::<ExportQuality>",
        chapters: bool = "Given::<bool>",
    }
}

settings! {
    LoudnessSet, "audio.loudness", audio.loudness;
    CaptionStyleSet, "captions.style", captions.style;
    ExportSet, "export", export;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceAdd {
    pub kind: SourceKind,
    pub path: PathBuf,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<PathBuf>"
    )]
    pub camera_path: Option<PathBuf>,
    #[serde(with = "As::<Secs>")]
    pub duration: Ticks,
    pub width: u32,
    pub height: u32,
    /// Degrees clockwise the stored picture is turned; width and height are as shown.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: u16,
    #[serde(with = "As::<Fps>")]
    pub fps: FrameRate,
    /// What each sound track of the file holds, in the file's order; null when unknown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sound_tracks: Vec<Option<AudioTrack>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<String>"
    )]
    pub r#as: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceOffset {
    pub id: Ref<SourceId>,
    pub offsets: OffsetChange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AudioSet {
    pub source: Ref<SourceId>,
    pub audio_index: u32,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<f64>"
    )]
    pub volume: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<bool>"
    )]
    pub mute: Option<bool>,
}

/// A null path takes the music away.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MusicSet {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Nullable::<PathBuf>"
    )]
    pub path: Option<Option<PathBuf>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<f64>"
    )]
    pub volume: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<DuckingChange>"
    )]
    pub ducking: Option<DuckingChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DenoiseSet {
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MonoSet {
    pub enabled: bool,
}

/// A null language is found from the speech.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptionsEnable {
    pub enabled: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Nullable::<String>"
    )]
    pub language: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WordListSet {
    pub words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoverSet {
    #[serde(with = "OrNull::<Moment>")]
    pub time: Option<Moment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ends {
    pub start: Moment,
    pub end: Moment,
}

/// The part to export; null is the whole video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RangeSet {
    #[serde(with = "OrNull::<Ends>")]
    pub range: Option<Ends>,
}

fn is_zero(rotation: &u16) -> bool {
    *rotation == 0
}

impl SourceAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let source = Source {
            id: edit.mint()?,
            kind: self.kind,
            path: self.path.clone(),
            camera_path: self.camera_path.clone(),
            duration: self.duration,
            width: self.width,
            height: self.height,
            rotation: self.rotation,
            fps: self.fps,
            offsets: Offsets::default(),
        };
        let tracks = (0..).zip(&self.sound_tracks);
        let tracks = tracks.map(|(index, role)| SoundTrack::new(source.id, index, *role));
        edit.doc.audio.tracks.extend(tracks);
        edit.add(&self.r#as, source)
    }
}

impl SourceOffset {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let source: &mut Source = edit.change(&self.id)?;
        self.offsets.apply(&mut source.offsets);
        Ok(())
    }
}

impl AudioSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let source = edit.find::<Source>("source", &self.source)?;
        let source = edit.doc.sources[source].id;
        let tracks = &mut edit.doc.audio.tracks;
        let wanted = |t: &SoundTrack| t.source == source && t.audio_index == self.audio_index;
        let Some(index) = tracks.iter().position(wanted) else {
            let own = tracks.iter().filter(|t| t.source == source);
            let own: Vec<String> = own.map(|t| t.audio_index.to_string()).collect();
            let unknown = format!("{source} has no sound track {}", self.audio_index);
            return fail(
                "audio_index",
                format!("{unknown}; {}", listed(own.into_iter())),
            );
        };
        let track = &mut tracks[index];
        track.volume = self.volume.unwrap_or(track.volume);
        track.mute = self.mute.unwrap_or(track.mute);
        edit.place = format!("audio.tracks[{index}]");
        Ok(())
    }
}

impl MusicSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.place = "audio.music".into();
        let slot = &mut edit.doc.audio.music;
        let others = self.volume.is_some() || self.ducking.is_some();
        let old = slot.take();
        *slot = with_file("path", &self.path, old, others, Music::new, |m| &mut m.path)?;
        if let Some(music) = slot {
            music.volume = self.volume.unwrap_or(music.volume);
            if let Some(ducking) = &self.ducking {
                ducking.apply(&mut music.ducking);
            }
        }
        Ok(())
    }
}

impl DenoiseSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.doc.audio.denoise = self.enabled;
        Ok(())
    }
}

impl MonoSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.doc.audio.mono = self.enabled;
        Ok(())
    }
}

impl CaptionsEnable {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.doc.captions.enabled = self.enabled;
        if let Some(language) = &self.language {
            edit.doc.captions.language.clone_from(language);
        }
        Ok(())
    }
}

impl WordListSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.doc.captions.word_list.clone_from(&self.words);
        Ok(())
    }
}

impl CoverSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let time = self.time.as_ref().map(|t| edit.moment("time", t));
        edit.doc.cover_frame = time.transpose()?;
        Ok(())
    }
}

impl RangeSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let Some(ends) = &self.range else {
            edit.doc.range = None;
            return Ok(());
        };
        let start = edit.moment("range.start", &ends.start)?;
        let end = edit.moment("range.end", &ends.end)?;
        edit.times.time = None;
        edit.times.range_start = Some(start.into());
        edit.times.range_end = Some(end.into());
        edit.doc.range = Some(EditRange { start, end });
        Ok(())
    }
}
