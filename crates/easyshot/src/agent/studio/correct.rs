use super::host::Host;
use super::transcript::{LIMIT, saved, texts};
use super::{Failure, Output, invalid, open, project_failure};
use crate::strings::fl;
use es_model::studio::{EditDocument, Transcript, WordId};
use es_project::HeldBy;
use es_protocol::agent::Redaction;
use es_studio::{FindOptions, TimeMap, shown, spoken};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(clap::Args, Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// A recording folder
    pub(super) project: PathBuf,
    /// Whole words to look for everywhere
    #[arg(
        long,
        value_name = "TEXT",
        required_unless_present = "word",
        conflicts_with = "word"
    )]
    find: Option<String>,
    /// One word, by its id such as w_3
    #[arg(long, value_name = "ID")]
    word: Option<String>,
    /// What it says instead
    #[arg(long, value_name = "TEXT")]
    with: String,
    /// Find only words written in the same case
    #[arg(long, conflicts_with = "word")]
    match_case: bool,
    /// Say what would change and write nothing
    #[arg(long)]
    dry_run: bool,
}

pub(super) fn run(host: &Host, dir: &Path, args: &Args) -> Result<Output, Failure> {
    let mut project = open(host, dir)?;
    project.file.lock(HeldBy::Agent).map_err(project_failure)?;
    let on_disk = project.file.reread().map_err(project_failure)?;
    let doc = on_disk.unwrap_or_else(|| project.editor.document().clone());
    let before = saved(dir)?;
    let mut after = before.clone();
    let (with, dry_run) = (args.with.as_str(), args.dry_run);
    let places: Vec<Vec<WordId>> = match &args.word {
        None => {
            let options = FindOptions {
                match_case: args.match_case,
            };
            let text = args.find.as_deref().unwrap_or_default();
            let matches = es_studio::find(&before, text, options);
            es_studio::replace(&mut after, &matches, with);
            matches.into_iter().map(|m| m.words).collect()
        }
        Some(id) => {
            let id: WordId = id
                .parse()
                .map_err(|e: es_model::studio::IdError| invalid(e.to_string()))?;
            es_studio::correct(&mut after, id, with)
                .ok_or_else(|| invalid(format!("there is no word {id}")))?;
            vec![vec![id]]
        }
    };
    let (found, redaction) = told(host, &doc, &before, &after, &places)?;
    if !dry_run && after != before {
        project
            .file
            .write_transcript(&after)
            .map_err(project_failure)?;
    }

    let mut rows: Vec<String> = found.iter().map(row).collect();
    let mut value = json!({
        "rev": doc.rev, "places": places.len(), "found": found,
        "dry_run": dry_run, "redaction": redaction
    });
    if found.len() < places.len() {
        value["not_listed"] = json!(places.len() - found.len());
    }
    if places.is_empty() {
        value["note"] = json!(fl!("studio-correct-none"));
        rows.push(fl!("studio-correct-none"));
    }
    Ok(Output {
        text: Some(rows.join("\n")),
        ..Output::ok(value)
    })
}

fn row(place: &Value) -> String {
    let time = match place["start"].as_f64() {
        Some(start) => format!("{start:.2}"),
        None => "cut".to_owned(),
    };
    let line = |key: &str| place[key].as_str().unwrap_or_default().to_owned();
    format!("{time}  {} -> {}", line("before"), line("after"))
}

fn told(
    host: &Host,
    doc: &EditDocument,
    before: &Transcript,
    after: &Transcript,
    places: &[Vec<WordId>],
) -> Result<(Vec<Value>, Redaction), Failure> {
    let (mut old, redaction) = texts(host, before)?;
    let (mut new, _) = texts(host, after)?;
    // A correction can break up a secret, so a word hidden on either side is hidden on both.
    let hidden = fl!("studio-word-hidden");
    for (id, text) in &mut old {
        let Some(other) = new.get_mut(id) else {
            continue;
        };
        if (*text == hidden || *other == hidden) && !other.is_empty() {
            other.clone_from(&hidden);
            text.clone_from(&hidden);
        }
    }

    let words = spoken(doc, before);
    let played = shown(&TimeMap::new(doc), &words);
    let segments: HashMap<WordId, (usize, usize)> = before
        .sources
        .iter()
        .enumerate()
        .flat_map(|(s, source)| {
            let segments = source.segments.iter().enumerate();
            segments.flat_map(move |(g, segment)| segment.words.iter().map(move |w| (w.id, (s, g))))
        })
        .collect();

    let mut found = Vec::new();
    let mut size = 0;
    for place in places {
        let (Some(first), Some(last)) = (place.first(), place.last()) else {
            continue;
        };
        let ((source, from), (_, to)) = (segments[first], segments[last]);
        let ids: Vec<WordId> = before.sources[source].segments[from..=to]
            .iter()
            .flat_map(|g| &g.words)
            .map(|w| w.id)
            .collect();
        let line = |texts: &HashMap<WordId, String>| {
            let said = ids.iter().map(|id| texts[id].as_str());
            said.filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
        };
        let mut value = json!({
            "source": before.sources[source].source, "words": place,
            "before": line(&old), "after": line(&new),
        });
        let mut there = played
            .iter()
            .filter(|s| place.contains(&words[s.word].id))
            .peekable();
        match there.peek().copied() {
            Some(at) => {
                let same = there.filter(|s| s.clip == at.clip);
                let end = same.map(|s| s.end).max().unwrap_or(at.end);
                value["start"] = json!(at.start.to_seconds());
                value["end"] = json!(end.to_seconds());
            }
            None => value["cut"] = json!(true),
        }
        size += value.to_string().len();
        if size > LIMIT && !found.is_empty() {
            break;
        }
        found.push(value);
    }
    Ok((found, redaction))
}
