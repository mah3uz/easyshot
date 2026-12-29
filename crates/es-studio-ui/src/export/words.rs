use crate::strings::fl;
use crate::window::clock;
use es_compose::{ComposeError, PictureProblem};
use es_engine::export::{Error, LeftOut, Step};
use es_engine::sound;
use es_model::studio::{EditDocument, ExportFormat, FrameRate, SourceTime, Ticks};
use es_studio::{RangeError, TimeMap};
use std::io;
use std::path::Path;

pub(super) fn step(step: Step) -> String {
    match step {
        Step::Sound => fl!("studio-export-sound"),
        Step::Picture => fl!("studio-export-picture"),
        Step::Finishing => fl!("studio-export-finishing"),
    }
}

pub(super) fn extension(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Mp4 => "mp4",
        ExportFormat::WebmAv1 | ExportFormat::WebmVp9 => "webm",
        ExportFormat::Gif => "gif",
    }
}

pub(super) fn no_encoder(format: ExportFormat) -> String {
    match format {
        ExportFormat::Mp4 => fl!("studio-export-needs-h264"),
        ExportFormat::WebmAv1 => fl!("studio-export-needs-av1"),
        ExportFormat::WebmVp9 => fl!("studio-export-needs-vp9"),
        ExportFormat::Gif => fl!("studio-export-needs-tool", tool = "ffmpeg"),
    }
}

pub(super) fn frame_rate(fps: FrameRate) -> String {
    let hundredths = (fps.as_f64() * 100.).round() / 100.;
    hundredths.to_string()
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// A folder as people write it, with the home folder as `~`.
pub(super) fn place(folder: &Path) -> String {
    let home = std::env::home_dir().filter(|h| h.parent().is_some());
    match home.and_then(|h| folder.strip_prefix(h).ok().map(Path::to_owned)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

pub(crate) fn bytes(bytes: u64) -> String {
    const STEP: f64 = 1000.;
    let kb = bytes as f64 / STEP;
    let short = |v: f64| match v < 10. {
        true => format!("{v:.1}"),
        false => format!("{v:.0}"),
    };
    if kb < STEP {
        fl!("studio-bytes-kb", size = format!("{:.0}", kb.ceil()))
    } else if kb < STEP * STEP {
        fl!("studio-bytes-mb", size = short(kb / STEP))
    } else {
        fl!("studio-bytes-gb", size = short(kb / STEP / STEP))
    }
}

/// One line for each kind of thing that is not in the file.
pub(super) fn left_out(left_out: &[LeftOut]) -> Vec<String> {
    let mut same = Vec::new();
    let mut lines = Vec::new();
    for left in left_out {
        match left {
            LeftOut::ChapterOnSameFrame(chapter) => same.push(chapter.name.clone()),
            LeftOut::ChaptersNotInFormat => lines.push(fl!("studio-export-no-chapters")),
            LeftOut::CoverNotInFormat => lines.push(fl!("studio-export-no-cover")),
            LeftOut::CoverNotInVideo => lines.push(fl!("studio-export-cover-cut")),
        }
    }
    if let Some(first) = same.first() {
        lines.push(fl!(
            "studio-export-same-chapter",
            chapters = same.len(),
            name = first.clone()
        ));
    }
    lines
}

/// Never the words of ffmpeg or the driver, which are in the log.
pub(crate) fn sentence(error: &Error, doc: &EditDocument) -> String {
    match error {
        Error::Document(_) => fl!("studio-export-bad-edits"),
        Error::Empty => fl!("studio-export-empty"),
        Error::Range(RangeError::StartCutAway) => fl!("studio-export-range-start"),
        Error::Range(RangeError::EndCutAway) => fl!("studio-export-range-end"),
        Error::Range(RangeError::EndNotAfterStart) => fl!("studio-export-range-order"),
        Error::NoFolder(folder) => fl!("studio-export-no-folder", folder = place(folder)),
        Error::Exists(path) => fl!("studio-export-exists", name = name(path)),
        Error::NoEncoder(_) => no_encoder(doc.export.format),
        Error::Source { path, at, why } => {
            let missing = matches!(why, es_media::Error::NotFound(_));
            match (missing, video_time(doc, path, *at)) {
                (true, Some(at)) => {
                    let time = clock(at);
                    fl!("studio-export-missing-at", name = name(path), time = time)
                }
                (true, None) => fl!("studio-file-missing", name = name(path)),
                (false, Some(at)) => {
                    let time = clock(at);
                    fl!(
                        "studio-export-unreadable-at",
                        name = name(path),
                        time = time
                    )
                }
                (false, None) => fl!("studio-export-unreadable", name = name(path)),
            }
        }
        Error::Drawing { at, why } => drawing(*at, why),
        Error::Tool(why) => tool(why),
        Error::Frames { .. } => fl!("studio-export-incomplete"),
        Error::NoSpace => fl!("studio-export-no-space"),
        Error::Cancelled => fl!("studio-export-cancelled"),
        Error::Io(why) => io(why),
    }
}

fn drawing(at: Ticks, why: &ComposeError) -> String {
    let time = clock(at);
    match why {
        ComposeError::NoGpu { .. }
        | ComposeError::NoAdapter(_)
        | ComposeError::NoDevice(_)
        | ComposeError::WrongColours => fl!("studio-export-no-gpu"),
        ComposeError::DeviceLost(_) | ComposeError::Timeout => {
            fl!("studio-export-gpu-stopped", time = time)
        }
        ComposeError::Picture {
            path,
            why: PictureProblem::File(io::ErrorKind::NotFound),
        } => fl!("studio-export-missing-at", name = name(path), time = time),
        ComposeError::Picture { path, .. } => {
            fl!(
                "studio-export-unreadable-at",
                name = name(path),
                time = time
            )
        }
        _ => fl!("studio-export-undrawable", time = time),
    }
}

fn tool(why: &sound::Error) -> String {
    match why {
        sound::Error::NotInstalled(tool) => fl!("studio-export-needs-tool", tool = (*tool)),
        sound::Error::Missing(path) => fl!("studio-file-missing", name = name(path)),
        sound::Error::NoSound(path) => fl!("studio-export-no-sound", name = name(path)),
        sound::Error::Failed { .. } => fl!("studio-export-tool-failed"),
        sound::Error::NoSpace => fl!("studio-export-no-space"),
        sound::Error::Cancelled => fl!("studio-export-cancelled"),
        sound::Error::Io(why) => io(why),
    }
}

fn io(why: &io::Error) -> String {
    match why.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            fl!("studio-export-no-access")
        }
        _ => fl!("studio-export-not-written"),
    }
}

/// The error has the time in the file, which is not where the timeline shows it.
fn video_time(doc: &EditDocument, path: &Path, at: Ticks) -> Option<Ticks> {
    let source = doc.sources.iter().find(|s| path.ends_with(&s.path))?.id;
    let map = TimeMap::new(doc);
    let frame = map.frames_of(SourceTime { source, at }).next()?;
    Some(doc.fps.frame_start(frame))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use es_model::studio::{Clip, Source, SourceKind, SourceSpan};
    use std::io::ErrorKind;

    const RAW: &str = "raw words of a tool";

    fn document() -> EditDocument {
        let mut doc = EditDocument::default();
        let source = Source {
            id: doc.next_id.mint(),
            kind: SourceKind::Recorded,
            path: "screen.mkv".into(),
            camera_path: None,
            duration: Ticks::from_millis(9_000),
            width: 320,
            height: 180,
            rotation: 0,
            fps: FrameRate::FPS_30,
            offsets: Default::default(),
        };
        let span = SourceSpan {
            source: source.id,
            start: Ticks::from_millis(4_000),
            end: Ticks::from_millis(9_000),
        };
        doc.clips.push(Clip::new(doc.next_id.mint(), span));
        doc.sources.push(source);
        doc
    }

    #[test]
    fn every_kind_of_error_has_a_sentence_of_its_own_without_raw_words() {
        let at = Ticks::from_millis(6_000);
        let source = |why| Error::Source {
            path: "/videos/demo/screen.mkv".into(),
            at,
            why,
        };
        let drawing = |why| Error::Drawing { at, why };
        let raw = || RAW.to_owned();
        let failed = sound::Error::Failed {
            tool: "ffmpeg",
            why: raw(),
        };
        let errors = [
            Error::Document(Vec::new()),
            Error::Empty,
            Error::Range(RangeError::StartCutAway),
            Error::Range(RangeError::EndCutAway),
            Error::Range(RangeError::EndNotAfterStart),
            Error::NoFolder("/away".into()),
            Error::Exists("/videos/a.mp4".into()),
            Error::NoEncoder("libx264"),
            source(es_media::Error::NotFound("screen.mkv".into())),
            source(es_media::Error::Damaged(raw())),
            drawing(ComposeError::NoAdapter(raw())),
            drawing(ComposeError::DeviceLost(raw())),
            drawing(ComposeError::Gpu(raw())),
            Error::Tool(failed),
            Error::Tool(sound::Error::NotInstalled("ffmpeg")),
            Error::Tool(sound::Error::Missing("/music.mp3".into())),
            Error::Tool(sound::Error::NoSound("/music.mp3".into())),
            Error::Frames {
                written: 1,
                planned: 2,
            },
            Error::NoSpace,
            Error::Cancelled,
            Error::Io(io::Error::other(RAW)),
            Error::Io(ErrorKind::PermissionDenied.into()),
        ];
        let doc = document();
        let mut said = std::collections::BTreeSet::new();
        for error in &errors {
            let sentence = sentence(error, &doc);
            assert!(sentence.ends_with('.'), "{error:?}: {sentence}");
            assert!(!sentence.contains(RAW), "{error:?}: {sentence}");
            assert!(said.insert(sentence), "{error:?} is told as another is");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_told_at_the_time_the_timeline_shows() {
        let error = Error::Source {
            path: "/videos/demo/screen.mkv".into(),
            at: Ticks::from_millis(6_000),
            why: es_media::Error::NoVideo,
        };
        let told = sentence(&error, &document());
        assert_eq!(told, "screen.mkv can't be read at 00:02.00 in the video.");
    }
}
