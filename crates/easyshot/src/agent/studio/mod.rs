mod apply;
mod describe;
mod facts;
mod history;
#[cfg(test)]
mod tests;

use super::annotate::{Failure, failed, invalid, missing, read_ops};
use clap::{Subcommand, ValueEnum};
use es_model::studio::EditDocument;
use es_project::{Error, Project, Warning};
use es_protocol::agent::{AgentReply, ErrorCode, ReplyKind};
use es_studio::ops::Batch;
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
    match perform(call) {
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

fn perform(call: &StudioCall) -> Result<Output, Failure> {
    match &call.verb {
        StudioVerb::Open { project } => facts::open(&absolute(project)?),
        StudioVerb::Check { project } => facts::check(&absolute(project)?),
        StudioVerb::Describe { project, detail } => {
            let dir = absolute(project)?;
            let opened = open(&dir)?;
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
            apply::apply(&dir, &batch, *dry_run, || {})
        }
        StudioVerb::Undo {
            project,
            steps,
            base_rev,
        } => history::step(&absolute(project)?, history::Way::Undo, *steps, *base_rev),
        StudioVerb::Redo {
            project,
            steps,
            base_rev,
        } => history::step(&absolute(project)?, history::Way::Redo, *steps, *base_rev),
        StudioVerb::History { project } => history::list(&absolute(project)?),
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

fn open(dir: &Path) -> Result<Project, Failure> {
    es_project::open(dir).map_err(project_failure)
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
    };
    project.warnings.iter().map(text).collect()
}
