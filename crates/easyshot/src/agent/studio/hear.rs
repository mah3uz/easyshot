use super::host::{Host, cancelled};
use super::{Failure, SpeechModel, failed, invalid, open, project_failure};
use crate::strings::{self, fl};
use es_model::studio::SourceId;
use es_project::{Cancel, Error, HeldBy, ProjectFile, Worker};
use es_protocol::agent::ErrorCode;
use es_store::Paths;
use es_whisper::models::{self, Model, State};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const BETWEEN: Duration = Duration::from_secs(1);
const LOCK_WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(50);

pub(super) struct Options {
    pub language: Option<String>,
    pub model: Option<SpeechModel>,
    pub replace: bool,
}

fn name(model: Model) -> &'static str {
    match model {
        Model::Fast => "fast",
        Model::Standard => "standard",
        Model::Best => "best",
    }
}

fn model_file(paths: &Paths, asked: Option<SpeechModel>) -> Result<PathBuf, Failure> {
    let there: Vec<Model> = Model::ALL
        .into_iter()
        .filter(|&m| matches!(models::state(paths, m), Ok(State::Ready)))
        .collect();
    let asked = asked.map(|m| match m {
        SpeechModel::Fast => Model::Fast,
        SpeechModel::Standard => Model::Standard,
        SpeechModel::Best => Model::Best,
    });
    let found = match asked {
        Some(model) => there.contains(&model).then_some(model),
        None => [Model::Standard, Model::Best, Model::Fast]
            .into_iter()
            .find(|m| there.contains(m)),
    };
    if let Some(model) = found {
        return Ok(models::path(paths, model));
    }
    let wanted = asked.unwrap_or_default();
    let there: Vec<&str> = there.into_iter().map(name).collect();
    let there = match there.is_empty() {
        true => "none".to_owned(),
        false => there.join(", "),
    };
    Err(Failure {
        code: ErrorCode::NotFound,
        message: format!(
            "the {} speech model is not there; models that are: {there}",
            name(wanted)
        ),
        hint: Some(fl!(
            "agent-hint-speech-model",
            url = wanted.address(),
            path = models::path(paths, wanted).display().to_string()
        )),
    })
}

fn corrections_kept(dir: &Path, sources: &[SourceId], replace: bool) -> Result<(), Failure> {
    let old = es_project::transcript(dir).map_err(project_failure)?;
    let corrected = old.iter().flat_map(|t| &t.sources);
    let corrected = corrected
        .filter(|s| sources.contains(&s.source))
        .flat_map(|s| s.segments.iter().flat_map(|g| &g.words))
        .filter(|w| w.heard.is_some())
        .count();
    if replace || corrected == 0 {
        return Ok(());
    }
    Err(Failure {
        hint: Some(fl!("agent-hint-corrected")),
        ..invalid(format!(
            "{corrected} words of the transcript were corrected by hand"
        ))
    })
}

fn heard_failure(host: &Host, e: Error) -> Failure {
    match e {
        Error::Cancelled => cancelled(),
        e => host.check().err().unwrap_or_else(|| match e {
            Error::NoSound(_) => invalid(e.to_string()),
            e => project_failure(e),
        }),
    }
}

fn lock(file: &mut ProjectFile) -> Result<(), Error> {
    let until = Instant::now() + LOCK_WAIT;
    loop {
        match file.lock(HeldBy::Agent) {
            Err(Error::Locked(_)) if Instant::now() < until => std::thread::sleep(POLL),
            locked => return locked,
        }
    }
}

pub(super) fn build(
    host: &Host,
    dir: &Path,
    options: &Options,
    err: &mut dyn Write,
) -> Result<(), Failure> {
    host.stop_on_signals()?;
    let mut project = open(host, dir)?;
    let doc = project.editor.document();
    let mut sources: Vec<SourceId> = doc
        .sources
        .iter()
        .map(|s| s.id)
        .filter(|&id| doc.audio.tracks.iter().any(|t| t.source == id))
        .collect();
    // With no sound anywhere, the first source says so.
    if sources.is_empty() {
        sources.extend(doc.sources.first().map(|s| s.id));
    }
    let language = options.language.clone();
    let language = language.or_else(|| doc.captions.language.clone());
    corrections_kept(dir, &sources, options.replace)?;
    let paths = host.paths.as_ref();
    let paths = paths.ok_or_else(|| failed("there is no home folder"))?;
    let hearing = es_project::Options {
        model: model_file(paths, options.model)?,
        language,
        worker: match &host.worker {
            Some(worker) => worker.clone(),
            None => Worker::this_app().map_err(project_failure)?,
        },
    };
    // Found out now, not after the minutes of work.
    project.file.lock(HeldBy::Agent).map_err(project_failure)?;
    project.file.unlock();

    let cancel = Cancel::default();
    let done = AtomicBool::new(false);
    let mut said: Option<Instant> = None;
    let count = sources.len();
    let stop = &host.stop;
    let heard = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                if stop.load(Ordering::Relaxed) {
                    cancel.cancel();
                    break;
                }
                std::thread::sleep(POLL);
            }
        });
        let heard: Result<Vec<_>, Error> = sources
            .iter()
            .enumerate()
            .map(|(i, &source)| {
                es_project::hear(dir, source, &hearing, &cancel, &mut |part| {
                    if said.is_some_and(|at| at.elapsed() < BETWEEN) {
                        return;
                    }
                    said = Some(Instant::now());
                    let percent = (i * 100 + usize::from(part)) / count;
                    let line = fl!("studio-transcribe-progress", percent = percent);
                    let _ = writeln!(err, "{}", strings::line(line));
                })
            })
            .collect();
        done.store(true, Ordering::Relaxed);
        heard
    });
    let heard = heard.map_err(|e| heard_failure(host, e))?;
    host.check()?;
    lock(&mut project.file).map_err(project_failure)?;
    // Words may have been corrected while the sound was heard.
    corrections_kept(dir, &sources, options.replace)?;
    for heard in &heard {
        project
            .file
            .save_transcript(heard)
            .map_err(project_failure)?;
    }
    Ok(())
}
