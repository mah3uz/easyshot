use crate::error::{Error, Result, reading};
use crate::image_files;
use crate::import::{Keep, Video};
use crate::music;
use crate::open::Project;
use crate::save::ProjectFile;
use crate::sound_files;
use es_model::studio::{
    EditDocument, ImageId, Problem, SoundFileId, Source, SourceId, SourceKind, Ticks,
};
use es_store::edit::{self, EDIT, HeldBy};
use es_store::sources;
use es_studio::TimeMap;
use es_studio::ops::{Answer, Batch, ClipAdd, Op, SourceAdd, Span, Split};
use std::ops::ControlFlow;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    End,
    Output(Ticks),
}

#[derive(Debug)]
pub struct Appended {
    pub source: SourceId,
    pub answer: Answer,
}

// Saving is left to the caller, who owns the undo history.
pub fn append(
    project: &mut Project,
    video: &Path,
    keep: Keep,
    at: At,
    progress: &mut dyn FnMut(u64, u64) -> ControlFlow<()>,
) -> Result<Appended> {
    if !project.file.is_locked() {
        return Err(Error::NotLocked);
    }
    let dir = project.file.dir().to_path_buf();
    let video = Video::check(video)?;
    let doc = project.editor.document();
    let (split, index) = place(doc, at)?;
    let known = known(&dir, doc, &video.path)?;
    let mut copied = None;
    let added = match known {
        Some(_) => None,
        None => {
            let path = match keep {
                Keep::Link => video.link(Some(&dir))?,
                Keep::Copy => {
                    let path = sources::copy_in(&dir, &video.path, progress)?;
                    copied = Some(path.clone());
                    path
                }
            };
            let info = &video.info;
            let (width, height) = shown(info.width, info.height, info.rotation);
            Some(Op::SourceAdd(SourceAdd {
                kind: SourceKind::Imported,
                path,
                camera_path: None,
                duration: info.duration,
                width,
                height,
                rotation: info.rotation,
                fps: info.fps,
                sound_tracks: vec![None; info.audio.len()],
                r#as: Some("appended".into()),
            }))
        }
    };
    let (source, duration) = match known.and_then(|id| doc.source(id)) {
        Some(source) => (source.id.into(), source.duration),
        None => (
            es_studio::ops::Ref::Name("appended".into()),
            video.info.duration,
        ),
    };
    let split = split.map(|output_at| {
        Op::Split(Split {
            output_at: Some(output_at),
            ..Split::default()
        })
    });
    let clip = Op::ClipAdd(ClipAdd {
        range: Span {
            source,
            start: Ticks::ZERO,
            end: duration,
        },
        index: Some(index),
        r#as: None,
    });
    let batch = Batch {
        ops: added.into_iter().chain(split).chain([clip]).collect(),
        base_rev: None,
        client_id: None,
        label: None,
    };
    let answer = project.editor.apply(&batch).map_err(|e| {
        if let Some(copy) = &copied {
            sources::remove_copy(&dir, copy);
        }
        Error::Edit(e)
    })?;
    let clip = &project.editor.document().clips[index];
    Ok(Appended {
        source: clip.span.source,
        answer,
    })
}

fn place(doc: &EditDocument, at: At) -> Result<(Option<Ticks>, usize)> {
    let At::Output(time) = at else {
        return Ok((None, doc.clips.len()));
    };
    let map = TimeMap::new(doc);
    let frame = doc.fps.nearest_frame(time);
    if time < Ticks::ZERO || frame > map.frames() {
        return Err(Error::OutsideVideo(time));
    }
    Ok(match map.clip_at(frame) {
        None => (None, doc.clips.len()),
        Some((i, clip)) if frame - clip.output().start <= 1 => (None, i),
        Some((i, clip)) if clip.output().end - frame <= 1 => (None, i + 1),
        Some((i, _)) => (Some(doc.fps.frame_start(frame)), i + 1),
    })
}

fn known(dir: &Path, doc: &EditDocument, video: &Path) -> Result<Option<SourceId>> {
    for source in &doc.sources {
        let path = dir.join(&source.path);
        if path.is_file() && sources::same_contents(&path, video).map_err(Error::Store)? {
            return Ok(Some(source.id));
        }
    }
    Ok(None)
}

pub(crate) fn shown(width: u32, height: u32, rotation: u16) -> (u32, u32) {
    if rotation % 180 == 90 {
        (height, width)
    } else {
        (width, height)
    }
}

// `open` refuses a project whose first movie is missing, so relinking needs the ids without it.
pub fn sources_of(dir: &Path) -> Result<Vec<Source>> {
    Ok(saved(dir)?.sources)
}

pub(crate) fn saved(dir: &Path) -> Result<EditDocument> {
    let file = edit::read(dir).map_err(reading(EDIT))?;
    let file = file.ok_or_else(|| Error::NotARecording(dir.to_path_buf()))?;
    match file.newer {
        Some(version) => Err(Error::Newer {
            file: EDIT,
            version,
        }),
        None => Ok(file.document),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lost {
    Source(SourceId),
    Sound(SoundFileId),
    Image(ImageId),
}

impl From<SourceId> for Lost {
    fn from(id: SourceId) -> Lost {
        Lost::Source(id)
    }
}

impl From<SoundFileId> for Lost {
    fn from(id: SoundFileId) -> Lost {
        Lost::Sound(id)
    }
}

impl From<ImageId> for Lost {
    fn from(id: ImageId) -> Lost {
        Lost::Image(id)
    }
}

// Takes the lock itself: the project must not be open for editing.
pub fn relink(dir: &Path, by: HeldBy, lost: impl Into<Lost>, new_path: &Path) -> Result<()> {
    let mut doc = saved(dir)?;
    let mut file = ProjectFile::new(dir, Some(doc.rev));
    file.lock(by)?;
    doc = music::as_piece(dir, doc);
    match lost.into() {
        Lost::Source(id) => relink_source(&mut doc, dir, id, new_path)?,
        Lost::Sound(id) => sound_files::relink(&mut doc, dir, id, new_path)?,
        Lost::Image(id) => image_files::relink(&mut doc, dir, id, new_path)?,
    }
    doc.rev += 1;
    file.save(&doc)
}

fn relink_source(
    doc: &mut EditDocument,
    dir: &Path,
    source: SourceId,
    new_path: &Path,
) -> Result<()> {
    let video = Video::check(new_path)?;
    let path = video.link(Some(dir))?;
    let used = doc.clips.iter().filter(|c| c.span.source == source);
    let used = used.map(|c| c.span.end).max().unwrap_or_default();
    let tracks = doc.audio.tracks.iter().filter(|t| t.source == source);
    let tracks = tracks.map(|t| t.audio_index + 1).max().unwrap_or(0);
    let target = doc.sources.iter_mut().find(|s| s.id == source);
    let target = target.ok_or(Error::NoSuchSource(source))?;
    let info = &video.info;
    let (width, height) = shown(info.width, info.height, info.rotation);
    let shorter = || Error::Shorter {
        needed: used,
        found: info.duration,
    };
    if info.duration < used {
        return Err(shorter());
    }
    let wide = f64::from(width) / f64::from(height);
    let was = f64::from(target.width) / f64::from(target.height);
    // Half a percent allows for the even sizes a scaled copy is rounded to.
    if (wide / was - 1.0).abs() > 0.005 {
        return Err(Error::OtherShape { width, height });
    }
    if info.audio.len() < tracks as usize {
        return Err(Error::FewerSoundTracks {
            needed: tracks,
            found: info.audio.len(),
        });
    }
    target.path = path;
    target.duration = info.duration;
    (target.width, target.height) = (width, height);
    target.rotation = info.rotation;
    target.fps = info.fps;
    // A mask, zoom or marker may reach further than any clip does.
    if let Err(errors) = doc.check() {
        let past = |p: &Problem| matches!(p, Problem::OutsideSource { .. });
        return Err(if errors.iter().any(|e| past(&e.problem)) {
            shorter()
        } else {
            Error::Invalid(errors)
        });
    }
    Ok(())
}
