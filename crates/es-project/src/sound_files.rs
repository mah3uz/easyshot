use crate::error::{Error, Result};
use crate::import::{absolute, link};
use crate::sound::{not_run, tool, unreadable};
use es_model::studio::{EditDocument, MIN_CLIP, SoundFileId, SoundMedia, Ticks};
use es_studio::set_duration;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundFound {
    pub path: PathBuf,
    pub duration: Ticks,
}

pub fn check_sound(project: &Path, file: &Path) -> Result<SoundFound> {
    if file.is_dir() {
        return Err(Error::Folder(file.to_path_buf()));
    }
    let path = link(&absolute(file)?, Some(project))?;
    let duration = duration(file)?;
    if duration < MIN_CLIP {
        return Err(Error::ShortSound(file.to_path_buf()));
    }
    Ok(SoundFound { path, duration })
}

/// From the packets of the first track: what a file says about its own length can be a guess.
pub(crate) fn duration(file: &Path) -> Result<Ticks> {
    let name = "ffprobe";
    let entries = "format=start_time:packet=pts_time,duration_time";
    let out = tool(name, file)
        .args(["-select_streams", "a:0", "-show_entries", entries])
        .args(["-of", "compact=p=0"])
        .output()
        .map_err(not_run(name, file))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(unreadable(file, why));
    }
    let found = String::from_utf8_lossy(&out.stdout);
    let field = |line: &str, name: &str| {
        let mut fields = line.split('|');
        fields.find_map(|f| f.strip_prefix(name)?.strip_prefix('=')?.parse::<f64>().ok())
    };
    let ends = found.lines().filter_map(|line| {
        let start = field(line, "pts_time")?;
        Some(start + field(line, "duration_time").unwrap_or(0.0))
    });
    let end = ends.reduce(f64::max);
    let end = end.ok_or_else(|| Error::Silent(file.to_path_buf()))?;
    // The players of a file count from the start of the whole file, also in a video.
    let start = found.lines().find_map(|line| field(line, "start_time"));
    let length = Ticks::from_seconds(end - start.unwrap_or(0.0));
    Ok(length.unwrap_or_default())
}

pub(crate) fn relink(
    doc: &mut EditDocument,
    dir: &Path,
    id: SoundFileId,
    file: &Path,
) -> Result<()> {
    let found = check_sound(dir, file)?;
    let target = doc.audio.files.iter_mut().find(|f| f.id == id);
    let target = target.ok_or(Error::NoSuchSoundFile(id))?;
    target.path = found.path;
    set_duration(&mut doc.audio, id, found.duration);
    let pieces = doc.audio.pieces.iter();
    let played = pieces.filter(|p| p.media == SoundMedia::File { file: id });
    let needed = played.map(|p| p.end).max().unwrap_or_default();
    if found.duration < needed {
        return Err(Error::Shorter {
            needed,
            found: found.duration,
        });
    }
    Ok(())
}
