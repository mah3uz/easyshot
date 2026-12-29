use super::film::{Film, drawing_failure, source_missing, source_there};
use super::host::{Host, cancelled};
use super::{Failure, Format, Output, Quality, Size, absolute, failed, invalid};
use crate::strings::{self, fl};
use es_engine::export::{self, Chapter, Done, Error, Job, LeftOut, Step};
use es_media::Encoder;
use es_model::studio::{EditDocument, ExportFormat, FrameRate};
use es_protocol::agent::ErrorCode;
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

const BETWEEN: Duration = Duration::from_secs(1);

fn start_name() -> String {
    fl!("studio-chapter-start")
}

fn chapter(c: &Chapter) -> Value {
    json!({"name": c.name, "at": c.at.to_seconds()})
}

pub(super) fn chapters(host: &Host, dir: &Path) -> Result<Output, Failure> {
    let film = Film::open(host, dir)?;
    let made = export::chapters(film.doc(), &start_name()).map_err(|e| export_failure(&e))?;
    let too_close: Vec<_> = made.too_close.iter().map(chapter).collect();
    Ok(Output {
        text: Some(made.text.clone()),
        ..Output::ok(json!({"text": made.text, "too_close": too_close, "enough": made.enough}))
    })
}

pub(super) struct Options {
    pub format: Option<Format>,
    pub size: Option<Size>,
    pub fps: Option<u32>,
    pub quality: Option<Quality>,
}

fn extension(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Mp4 => "mp4",
        ExportFormat::WebmAv1 | ExportFormat::WebmVp9 => "webm",
        ExportFormat::Gif => "gif",
    }
}

fn format_of(
    out: &Path,
    asked: Option<Format>,
    saved: ExportFormat,
) -> Result<ExportFormat, Failure> {
    let ends = out
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let fits = |f: ExportFormat| ends.as_deref() == Some(extension(f));
    match asked.map(Format::export) {
        Some(format) if fits(format) => Ok(format),
        Some(format) => Err(invalid(format!(
            "{}: that format needs a file ending in .{}",
            out.display(),
            extension(format)
        ))),
        None => [
            saved,
            ExportFormat::Mp4,
            ExportFormat::WebmAv1,
            ExportFormat::Gif,
        ]
        .into_iter()
        .find(|&f| fits(f))
        .ok_or_else(|| {
            invalid(format!(
                "{}: the file must end in .mp4, .webm or .gif",
                out.display()
            ))
        }),
    }
}

fn with_options(
    mut doc: EditDocument,
    out: &Path,
    options: &Options,
) -> Result<EditDocument, Failure> {
    doc.export.format = format_of(out, options.format, doc.export.format)?;
    if let Some(size) = options.size {
        doc.export.size = size.export();
    }
    if let Some(fps) = options.fps {
        doc.export.fps = FrameRate::new(fps, 1).map_err(|e| invalid(e.to_string()))?;
    }
    if let Some(quality) = options.quality {
        doc.export.quality = quality.export();
    }
    Ok(doc)
}

pub(super) fn export(
    host: &Host,
    dir: &Path,
    out: &Path,
    options: &Options,
    err: &mut dyn Write,
) -> Result<Output, Failure> {
    host.stop_on_signals()?;
    let out = absolute(out)?;
    let film = Film::open(host, dir)?;
    let doc = with_options(film.doc().clone(), &out, options)?;
    source_there(dir, &doc, &film.map)?;
    let records = es_project::records(dir, &doc);
    let encoders = es_media::working_encoders();
    let start = start_name();
    let folder = out.parent().unwrap_or(Path::new("/"));
    let job = Job {
        doc: &doc,
        records: &records,
        folder: dir,
        out: &out,
        next: None,
        work: folder,
        encoders: &encoders,
        first_chapter: &start,
    };
    let mut said: Option<Instant> = None;
    let mut progress = |step, part: f64| {
        if said.is_some_and(|at| at.elapsed() < BETWEEN) {
            return;
        }
        said = Some(Instant::now());
        let percent = (part.clamp(0.0, 1.0) * 100.0) as i64;
        let line = match step {
            Step::Sound => fl!("studio-export-sound", percent = percent),
            Step::Picture => fl!("studio-export-picture", percent = percent),
            Step::Finishing => fl!("studio-export-finishing"),
        };
        let _ = writeln!(err, "{}", strings::line(line));
    };
    // Ctrl+C reaches ffmpeg too, which may fail before the flag is looked at.
    let done = export::run(&job, &mut progress, &host.stop)
        .map_err(|e| host.check().err().unwrap_or_else(|| export_failure(&e)))?;
    if let Err(error) = es_store::exports::remember(dir, &done.path) {
        tracing::warn!(%error, "the export was not noted in its project");
    }
    Ok(answered(&done, doc.export.format))
}

fn answered(done: &Done, format: ExportFormat) -> Output {
    let encoder = done.encoder.as_ref().map(|e| match e {
        Encoder::X264 => "x264",
        Encoder::NvencH264 => "nvenc_h264",
        Encoder::VaapiH264(_) => "vaapi_h264",
        Encoder::SvtAv1 => "svt_av1",
        Encoder::Vp9 => "vp9",
    });
    let left_out: Vec<_> = done
        .left_out
        .iter()
        .map(|left| match left {
            LeftOut::ChapterOnSameFrame(c) => {
                json!({"what": "chapter_on_same_frame", "chapter": chapter(c)})
            }
            LeftOut::ChaptersNotInFormat => json!({"what": "chapters_not_in_format"}),
            LeftOut::CoverNotInFormat => json!({"what": "cover_not_in_format"}),
            LeftOut::CoverNotInVideo => json!({"what": "cover_not_in_video"}),
        })
        .collect();
    Output {
        text: Some(done.path.display().to_string()),
        ..Output::ok(json!({
            "path": done.path, "length": done.length.to_seconds(), "bytes": done.bytes,
            "format": format, "encoder": encoder, "nvenc_failed": done.nvenc_failed,
            "left_out": left_out
        }))
    }
}

pub(super) fn export_failure(e: &Error) -> Failure {
    let message = e.to_string();
    match *e {
        Error::Cancelled => cancelled(),
        Error::Document(_)
        | Error::Empty
        | Error::Range(_)
        | Error::Exists(_)
        | Error::NoFolder(_) => invalid(message),
        Error::NoEncoder(_) => Failure {
            code: ErrorCode::Unsupported,
            ..failed(message)
        },
        Error::Source { ref path, .. } if !path.is_file() => source_missing(path),
        Error::Drawing { ref why, .. } => drawing_failure(message, why),
        _ => failed(message),
    }
}
