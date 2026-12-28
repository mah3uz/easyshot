mod apply;
mod cut_words;
mod describe;
mod export;
mod facts;
mod film;
mod hear;
mod history;
mod host;
mod pictures;
#[cfg(test)]
mod tests;
mod transcript;
mod trim;

use super::annotate::{Failure, failed, invalid, missing, read_ops};
use clap::{Subcommand, ValueEnum};
use es_model::studio::{EditDocument, ExportFormat, ExportQuality, ExportSize, Ticks};
use es_project::{Error, Project, Warning};
use es_protocol::agent::{AgentReply, ErrorCode, ReplyKind};
use es_studio::ops::Batch;
use host::Host;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum StudioVerb {
    /// Print the facts about a recording
    Open {
        /// A recording folder
        project: PathBuf,
    },
    /// Print an outline of the edits
    Describe {
        /// A recording folder
        project: PathBuf,
        #[arg(long, value_enum, default_value = "summary")]
        detail: Detail,
    },
    /// Change a recording with a JSON batch of operations
    Apply {
        /// A recording folder
        project: PathBuf,
        /// A JSON file of operations, or - to read them from standard input
        #[arg(long, value_name = "FILE")]
        ops: PathBuf,
        /// Say what would change and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Refuse when the document's rev is another
        #[arg(long, value_name = "N")]
        base_rev: Option<u64>,
    },
    /// Take back changes that apply made
    Undo {
        /// A recording folder
        project: PathBuf,
        #[arg(long, value_name = "N", default_value_t = 1,
              value_parser = clap::value_parser!(u32).range(1..))]
        steps: u32,
        /// Refuse when the document's rev is another
        #[arg(long, value_name = "N")]
        base_rev: Option<u64>,
    },
    /// Make again changes that undo took back
    Redo {
        /// A recording folder
        project: PathBuf,
        #[arg(long, value_name = "N", default_value_t = 1,
              value_parser = clap::value_parser!(u32).range(1..))]
        steps: u32,
        /// Refuse when the document's rev is another
        #[arg(long, value_name = "N")]
        base_rev: Option<u64>,
    },
    /// List what undo and redo can do
    History {
        /// A recording folder
        project: PathBuf,
    },
    /// Write the finished picture at one time of the edited video
    Frame {
        /// A recording folder
        project: PathBuf,
        /// Seconds from the start of the edited video
        #[arg(long, value_name = "SECONDS", value_parser = seconds)]
        at: Ticks,
        /// The PNG file to write; it must not exist
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        #[arg(long, value_enum, default_value = "720")]
        size: Size,
    },
    /// Write frames spread over the edited video as one picture
    ContactSheet {
        /// A recording folder
        project: PathBuf,
        /// The PNG file to write; it must not exist
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        #[arg(long, value_name = "N", default_value_t = 12,
              value_parser = clap::value_parser!(u32).range(2..=24))]
        count: u32,
        #[arg(long, value_name = "SECONDS", value_parser = seconds)]
        from: Option<Ticks>,
        #[arg(long, value_name = "SECONDS", value_parser = seconds)]
        to: Option<Ticks>,
    },
    /// Print what is said, with its times in the edited video
    Transcript {
        /// A recording folder
        project: PathBuf,
        /// List each word with its id, times and confidence
        #[arg(long)]
        words: bool,
        /// List the words that were cut away too
        #[arg(long)]
        all: bool,
        #[arg(long, value_name = "SECONDS", value_parser = seconds)]
        from: Option<Ticks>,
        #[arg(long, value_name = "SECONDS", value_parser = seconds)]
        to: Option<Ticks>,
        /// Make the transcript from the recording's sound first
        #[arg(long)]
        build: bool,
        /// A code such as en; the model tells when not given
        #[arg(long, value_name = "CODE", requires = "build")]
        language: Option<String>,
        #[arg(long, value_enum, requires = "build")]
        model: Option<SpeechModel>,
        /// Make it again although words in it were corrected by hand
        #[arg(long, requires = "build")]
        replace: bool,
    },
    /// Cut words out of the video, with a little of the silence around them
    CutWords {
        /// A recording folder
        project: PathBuf,
        /// Word ids, as w_3,w_7 or a span such as w_3-w_7
        #[arg(long, value_name = "IDS")]
        words: String,
        /// Say what would change and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Refuse when the document's rev is another
        #[arg(long, value_name = "N")]
        base_rev: Option<u64>,
    },
    /// Cut out um, uh and other filler words
    RemoveFillers {
        /// A recording folder
        project: PathBuf,
        /// Words to cut instead of the built-in ones, as um,"you know"
        #[arg(long, value_name = "WORDS", value_delimiter = ',')]
        list: Option<Vec<String>>,
        /// Say what would change and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Refuse when the document's rev is another
        #[arg(long, value_name = "N")]
        base_rev: Option<u64>,
    },
    /// Cut out the parts without sound
    RemoveSilence {
        /// A recording folder
        project: PathBuf,
        /// Sound under this many dB is silence, -80 to -10
        #[arg(long, value_name = "DB", default_value = "-35",
              allow_negative_numbers = true, value_parser = threshold)]
        threshold: i32,
        /// The shortest silence to cut, 0.1 to 60 seconds
        #[arg(long, value_name = "SECONDS", default_value = "0.6", value_parser = shortest)]
        min: Ticks,
        /// How much of a silence stays at each side, 0 to 5 seconds
        #[arg(long, value_name = "SECONDS", default_value = "0.12", value_parser = kept)]
        keep: Ticks,
        /// Say what would change and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Refuse when the document's rev is another
        #[arg(long, value_name = "N")]
        base_rev: Option<u64>,
    },
    /// Print the chapters as text for YouTube
    Chapters {
        /// A recording folder
        project: PathBuf,
    },
    /// Make the video file of the edited recording
    Export {
        /// A recording folder
        project: PathBuf,
        /// The file to write; it must not exist
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Taken from the file's extension when not given
        #[arg(long, value_enum)]
        format: Option<Format>,
        #[arg(long, value_enum)]
        size: Option<Size>,
        #[arg(long, value_name = "N",
              value_parser = clap::value_parser!(u32).range(1..=240))]
        fps: Option<u32>,
        #[arg(long, value_enum)]
        quality: Option<Quality>,
    },
    /// Print the JSON schema of the edit document or of the operations
    Schema { what: SchemaOf },
    /// Say whether a recording's edits are valid, and what is wrong with its files
    Check {
        /// A recording folder
        project: PathBuf,
    },
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Summary,
    Full,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaOf {
    Edit,
    Ops,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechModel {
    Fast,
    Standard,
    Best,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    #[value(name = "720")]
    P720,
    #[value(name = "1080")]
    P1080,
    #[value(name = "4k")]
    P2160,
}

impl Size {
    fn export(self) -> ExportSize {
        match self {
            Size::P720 => ExportSize::P720,
            Size::P1080 => ExportSize::P1080,
            Size::P2160 => ExportSize::P2160,
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Mp4,
    Webm,
    WebmVp9,
    Gif,
}

impl Format {
    fn export(self) -> ExportFormat {
        match self {
            Format::Mp4 => ExportFormat::Mp4,
            Format::Webm => ExportFormat::WebmAv1,
            Format::WebmVp9 => ExportFormat::WebmVp9,
            Format::Gif => ExportFormat::Gif,
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Small,
    Balanced,
    High,
}

impl Quality {
    fn export(self) -> ExportQuality {
        match self {
            Quality::Small => ExportQuality::Small,
            Quality::Balanced => ExportQuality::Balanced,
            Quality::High => ExportQuality::High,
        }
    }
}

fn seconds(text: &str) -> Result<Ticks, String> {
    let seconds = text.parse::<f64>().ok().filter(|s| *s >= 0.0);
    seconds
        .and_then(Ticks::from_seconds)
        .ok_or_else(|| "a number of seconds, 0 or more".to_owned())
}

fn threshold(text: &str) -> Result<i32, String> {
    let db = text.parse().ok().filter(|db| (-80..=-10).contains(db));
    db.ok_or_else(|| "a whole number of dB from -80 to -10".to_owned())
}

fn shortest(text: &str) -> Result<Ticks, String> {
    within(text, 100, 60_000).ok_or_else(|| "from 0.1 to 60 seconds".to_owned())
}

fn kept(text: &str) -> Result<Ticks, String> {
    within(text, 0, 5_000).ok_or_else(|| "from 0 to 5 seconds".to_owned())
}

fn within(text: &str, from: i64, to: i64) -> Option<Ticks> {
    let range = Ticks::from_millis(from)..=Ticks::from_millis(to);
    seconds(text).ok().filter(|t| range.contains(t))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioCall {
    pub verb: StudioVerb,
    pub json: bool,
}

struct Output {
    value: Value,
    text: Option<String>,
    code: i32,
}

impl Output {
    fn ok(fields: Value) -> Output {
        Output {
            value: reply(true, fields),
            text: None,
            code: 0,
        }
    }
}

fn reply(ok: bool, fields: Value) -> Value {
    let mut all = json!({"ok": ok, "kind": ReplyKind::Studio});
    if let (Some(all), Value::Object(fields)) = (all.as_object_mut(), fields) {
        all.extend(fields);
    }
    all
}

pub fn run_studio(call: &StudioCall, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    run_on(&Host::user(), call, out, err)
}

fn run_on(host: &Host, call: &StudioCall, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match perform(host, call, err) {
        Ok(done) => {
            let _ = match done.text.filter(|_| !call.json) {
                Some(text) => writeln!(out, "{text}"),
                None => writeln!(out, "{}", done.value),
            };
            done.code
        }
        Err(f) => {
            let reply = AgentReply::failed(ReplyKind::Studio, f.code, f.message.clone())
                .hinted(f.hint.clone());
            if call.json {
                let _ = writeln!(out, "{}", reply.to_json());
            } else {
                let _ = writeln!(err, "easyshot: {}", f.message);
                if let Some(hint) = &f.hint {
                    let _ = writeln!(err, "{hint}");
                }
            }
            i32::from(reply.exit_code())
        }
    }
}

fn perform(host: &Host, call: &StudioCall, err: &mut dyn Write) -> Result<Output, Failure> {
    match &call.verb {
        StudioVerb::Frame {
            project,
            at,
            out,
            size,
        } => pictures::frame(host, &absolute(project)?, *at, out, *size),
        StudioVerb::ContactSheet {
            project,
            out,
            count,
            from,
            to,
        } => pictures::sheet(host, &absolute(project)?, *count, *from, *to, out),
        StudioVerb::Transcript {
            project,
            words,
            all,
            from,
            to,
            build,
            language,
            model,
            replace,
        } => {
            let dir = absolute(project)?;
            if *build {
                let options = hear::Options {
                    language: language.clone(),
                    model: *model,
                    replace: *replace,
                };
                hear::build(host, &dir, &options, err)?;
            }
            let asked = transcript::Asked {
                words: *words,
                all: *all,
                from: *from,
                to: *to,
            };
            transcript::read(host, &dir, &asked)
        }
        StudioVerb::CutWords {
            project,
            words,
            dry_run,
            base_rev,
        } => cut_words::cut(host, &absolute(project)?, words, *dry_run, *base_rev),
        StudioVerb::RemoveFillers {
            project,
            list,
            dry_run,
            base_rev,
        } => trim::fillers(
            host,
            &absolute(project)?,
            list.as_deref(),
            *dry_run,
            *base_rev,
        ),
        StudioVerb::RemoveSilence {
            project,
            threshold,
            min,
            keep,
            dry_run,
            base_rev,
        } => {
            let ask = es_studio::Silence {
                threshold_db: *threshold,
                min: *min,
                keep: *keep,
            };
            trim::silence(host, &absolute(project)?, &ask, *dry_run, *base_rev)
        }
        StudioVerb::Chapters { project } => export::chapters(host, &absolute(project)?),
        StudioVerb::Export {
            project,
            out,
            format,
            size,
            fps,
            quality,
        } => {
            let options = export::Options {
                format: *format,
                size: *size,
                fps: *fps,
                quality: *quality,
            };
            export::export(host, &absolute(project)?, out, &options, err)
        }
        StudioVerb::Open { project } => facts::open(host, &absolute(project)?),
        StudioVerb::Check { project } => facts::check(host, &absolute(project)?),
        StudioVerb::Describe { project, detail } => {
            let dir = absolute(project)?;
            let opened = open(host, &dir)?;
            let outline = describe::outline(&dir, &opened, *detail);
            let rev = opened.editor.document().rev;
            Ok(Output {
                text: Some(outline.clone()),
                ..Output::ok(json!({"rev": rev, "outline": outline}))
            })
        }
        StudioVerb::Apply {
            project,
            ops,
            dry_run,
            base_rev,
        } => {
            let dir = absolute(project)?;
            let mut batch =
                Batch::from_json(&read_ops(ops)?).map_err(|e| invalid(e.to_string()))?;
            batch.base_rev = base_rev.or(batch.base_rev);
            apply::apply(host, &dir, &batch, *dry_run, || {})
        }
        StudioVerb::Undo {
            project,
            steps,
            base_rev,
        } => history::step(
            host,
            &absolute(project)?,
            history::Way::Undo,
            *steps,
            *base_rev,
        ),
        StudioVerb::Redo {
            project,
            steps,
            base_rev,
        } => history::step(
            host,
            &absolute(project)?,
            history::Way::Redo,
            *steps,
            *base_rev,
        ),
        StudioVerb::History { project } => history::list(host, &absolute(project)?),
        StudioVerb::Schema { what } => {
            let schema = match what {
                SchemaOf::Edit => EditDocument::json_schema(),
                SchemaOf::Ops => Batch::json_schema(),
            };
            let schema = schema.to_value();
            Ok(Output {
                text: Some(schema.to_string()),
                ..Output::ok(json!({"schema": schema}))
            })
        }
    }
}

fn absolute(path: &Path) -> Result<PathBuf, Failure> {
    std::path::absolute(path).map_err(|e| invalid(format!("{}: {e}", path.display())))
}

fn open(host: &Host, dir: &Path) -> Result<Project, Failure> {
    project(host, dir).map_err(project_failure)
}

fn project(host: &Host, dir: &Path) -> es_project::Result<Project> {
    match &host.paths {
        Some(paths) => es_project::open_with_default_look(dir, paths),
        None => es_project::open(dir),
    }
}

fn project_failure(e: Error) -> Failure {
    let message = e.to_string();
    match e {
        Error::NotARecording(path) if !path.exists() => missing(&path),
        Error::NotARecording(_) => invalid(message),
        Error::MovieMissing(path) => Failure {
            message,
            ..missing(&path)
        },
        Error::Newer { .. } => Failure {
            code: ErrorCode::Unsupported,
            ..failed(message)
        },
        Error::Locked(holder) => {
            let who = serde_json::to_value(holder).unwrap_or_default();
            let message = match (who["by"].as_str(), who["since"].as_str()) {
                (Some(by), Some(since)) => format!("{message}: held by the {by} since {since}"),
                _ => message,
            };
            Failure {
                hint: Some(crate::hints::project_locked()),
                ..failed(message)
            }
        }
        _ => failed(message),
    }
}

fn warnings(project: &Project) -> Vec<String> {
    let text = |w: &Warning| match w {
        Warning::MissingFile { source, path } => {
            format!("{source}: the file {} is missing", path.display())
        }
        Warning::PointerData(why) => format!("the pointer data cannot be read: {why}"),
        Warning::PresetFile(path) => {
            format!("the preset's file {} is missing", path.display())
        }
        Warning::DefaultLook => {
            "the look for new videos cannot be used, so this video starts with the built-in one"
                .to_owned()
        }
    };
    project.warnings.iter().map(text).collect()
}
