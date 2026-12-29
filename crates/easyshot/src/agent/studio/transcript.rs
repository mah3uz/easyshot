use super::facts::tell_unheard;
use super::host::Host;
use super::{Failure, Output, failed, invalid, open, project_failure};
use crate::strings::fl;
use es_model::studio::{ClipId, EditDocument, SourceId, Ticks, Transcript, TranscriptWord, WordId};
use es_protocol::agent::{ErrorCode, Redaction};
use es_studio::{Spoken, TimeMap, shown, spoken};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(super) const LIMIT: usize = 40_000;

pub(super) struct Asked {
    pub words: bool,
    pub all: bool,
    pub from: Option<Ticks>,
    pub to: Option<Ticks>,
}

#[derive(Clone, Copy)]
struct Line {
    word: usize,
    clip: Option<ClipId>,
    start: Ticks,
    end: Ticks,
}

pub(super) fn saved(dir: &Path) -> Result<Transcript, Failure> {
    let found = es_project::transcript(dir).map_err(project_failure)?;
    found.ok_or_else(|| Failure {
        code: ErrorCode::NotFound,
        message: "this recording has no transcript".to_owned(),
        hint: Some(fl!("agent-hint-no-transcript")),
    })
}

pub(super) fn read(host: &Host, dir: &Path, asked: &Asked) -> Result<Output, Failure> {
    let project = open(host, dir)?;
    let doc = project.editor.document();
    let transcript = saved(dir)?;
    let words = spoken(doc, &transcript);
    let (text, redaction) = texts(host, &transcript)?;
    let segments: HashMap<WordId, (SourceId, usize)> = transcript
        .sources
        .iter()
        .flat_map(|s| {
            let segments = s.segments.iter().enumerate();
            segments.flat_map(move |(i, g)| g.words.iter().map(move |w| (w.id, (s.source, i))))
        })
        .collect();
    let confidence: HashMap<WordId, f32> = all_words(&transcript)
        .map(|w| (w.id, w.confidence))
        .collect();

    let map = TimeMap::new(doc);
    let lines = lines(&map, &words, asked);
    let mut runs: Vec<&[Line]> = Vec::new();
    let mut start = 0;
    for i in 1..=lines.len() {
        let goes_on = lines.get(i).is_some_and(|next| {
            let last = lines[i - 1];
            next.clip == last.clip
                && next.word == last.word + 1
                && segments[&words[next.word].id] == segments[&words[last.word].id]
        });
        if !goes_on {
            runs.push(&lines[start..i]);
            start = i;
        }
    }

    let mut told = Vec::new();
    let mut plain = Vec::new();
    let mut size = 0;
    let mut left_out = Value::Null;
    for (n, run) in runs.iter().enumerate() {
        let (first, last) = (run[0], run[run.len() - 1]);
        let (a, b) = (words[first.word], words[last.word]);
        let said: Vec<&str> = run
            .iter()
            .map(|l| text[&words[l.word].id].as_str())
            .collect();
        let said = said.join(" ");
        let mut value = json!({
            "source": a.source, "first": a.id, "last": b.id,
            "source_start": a.start.to_seconds(), "source_end": b.end.to_seconds(),
            "text": said,
        });
        let time = match first.clip {
            Some(_) => {
                value["start"] = json!(first.start.to_seconds());
                value["end"] = json!(last.end.to_seconds());
                format!(
                    "{:.2}-{:.2}",
                    first.start.to_seconds(),
                    last.end.to_seconds()
                )
            }
            None => {
                value["cut"] = json!(true);
                "cut".to_owned()
            }
        };
        let mut rows = vec![format!("{time}  {said}")];
        if asked.words {
            let each: Vec<Value> = run
                .iter()
                .map(|line| {
                    let word = words[line.word];
                    let mut value = json!({
                        "id": word.id, "text": text[&word.id],
                        "source_start": word.start.to_seconds(),
                        "source_end": word.end.to_seconds(),
                        "confidence": confidence[&word.id],
                    });
                    if line.clip.is_some() {
                        value["start"] = json!(line.start.to_seconds());
                        value["end"] = json!(line.end.to_seconds());
                    }
                    rows.push(format!("  {}  {}", word.id, text[&word.id]));
                    value
                })
                .collect();
            value["words"] = json!(each);
        }
        size += value.to_string().len();
        // Words cut at one moment share its time, so going on from there would tell them again.
        if size > LIMIT && first.start > runs[0][0].start {
            let words: usize = runs[n..].iter().map(|r| r.len()).sum();
            let from = first.start.to_seconds();
            let how = fl!(
                "studio-transcript-more",
                words = words,
                from = from.to_string()
            );
            left_out = json!({"words": words, "from": from, "how": how});
            plain.push(how);
            break;
        }
        told.push(value);
        plain.extend(rows);
    }

    let mut done = Output {
        text: Some(plain.join("\n")),
        ..Output::ok(json!({
            "rev": doc.rev, "runs": told, "left_out": left_out,
            "not_transcribed": not_transcribed(doc, &transcript), "redaction": redaction
        }))
    };
    tell_unheard(doc, &mut done);
    Ok(done)
}

pub(super) fn not_transcribed(doc: &EditDocument, transcript: &Transcript) -> Vec<SourceId> {
    let sources = doc.sources.iter().map(|s| s.id);
    sources
        .filter(|&id| transcript.source(id).is_none())
        .filter(|&id| doc.audio.tracks.iter().any(|t| t.source == id))
        .collect()
}

fn lines(map: &TimeMap, words: &[Spoken], asked: &Asked) -> Vec<Line> {
    let played = shown(map, words);
    let mut lines: Vec<Line> = played
        .iter()
        .map(|s| Line {
            word: s.word,
            clip: Some(s.clip),
            start: s.start,
            end: s.end,
        })
        .collect();
    if asked.all {
        let visible: HashSet<usize> = played.iter().map(|s| s.word).collect();
        let length = map.fps().frame_start(map.frames());
        let mut next: HashMap<SourceId, Ticks> = HashMap::new();
        let mut gone = Vec::new();
        for (word, w) in words.iter().enumerate().rev() {
            if visible.contains(&word) {
                let first = played.iter().find(|s| s.word == word);
                next.insert(w.source, first.map_or(length, |s| s.start));
            } else {
                let at = next.get(&w.source).copied().unwrap_or(length);
                gone.push(Line {
                    word,
                    clip: None,
                    start: at,
                    end: at,
                });
            }
        }
        gone.reverse();
        gone.append(&mut lines);
        // Stable: at one moment the words cut before it come first.
        gone.sort_by_key(|l| l.start);
        lines = gone;
    }
    lines.retain(|l| {
        let after = asked
            .from
            .is_none_or(|from| l.end > from || (l.clip.is_none() && l.end >= from));
        after && asked.to.is_none_or(|to| l.start < to)
    });
    lines
}

fn all_words(transcript: &Transcript) -> impl Iterator<Item = &TranscriptWord> {
    let segments = transcript.sources.iter().flat_map(|s| &s.segments);
    segments.flat_map(|s| &s.words)
}

pub(super) fn texts(
    host: &Host,
    transcript: &Transcript,
) -> Result<(HashMap<WordId, String>, Redaction), Failure> {
    let mut texts: HashMap<WordId, String> = all_words(transcript)
        .map(|w| (w.id, w.text.clone()))
        .collect();
    if !host.settings().agent.redact_secrets {
        return Ok((texts, Redaction::skipped("off")));
    }
    let mut hidden = 0;
    for source in &transcript.sources {
        // Looked for in the whole of what was said, as a secret can take several words.
        let mut said = String::new();
        let mut places = Vec::new();
        for word in source.segments.iter().flat_map(|s| &s.words) {
            if !said.is_empty() {
                said.push(' ');
            }
            let start = said.len();
            said.push_str(&word.text);
            places.push((word.id, start..said.len()));
        }
        for found in secrets(&said)? {
            hidden += 1;
            for (id, place) in &places {
                if place.start < found.end && found.start < place.end {
                    texts.insert(*id, fl!("studio-word-hidden"));
                }
            }
        }
    }
    Ok((texts, Redaction::applied(hidden)))
}

pub(super) fn redacted(
    host: &Host,
    mut transcript: Transcript,
) -> Result<(Transcript, Redaction), Failure> {
    let (mut texts, redaction) = texts(host, &transcript)?;
    let segments = transcript.sources.iter_mut().flat_map(|s| &mut s.segments);
    for word in segments.flat_map(|s| &mut s.words) {
        if let Some(text) = texts.remove(&word.id) {
            word.text = text;
        }
    }
    Ok((transcript, redaction))
}

#[cfg(feature = "gui")]
fn secrets(text: &str) -> Result<Vec<std::ops::Range<usize>>, Failure> {
    Ok(es_ocr::redact::sensitive_ranges(text))
}

#[cfg(not(feature = "gui"))]
fn secrets(_: &str) -> Result<Vec<std::ops::Range<usize>>, Failure> {
    Err(Failure {
        code: ErrorCode::Unsupported,
        message: "secrets cannot be hidden in a transcript by this build".to_owned(),
        hint: Some(crate::hints::redact_unavailable()),
    })
}

pub(super) fn named(transcript: &Transcript, list: &str) -> Result<HashSet<WordId>, Failure> {
    let words: Vec<(SourceId, WordId)> = transcript
        .sources
        .iter()
        .flat_map(|s| {
            let words = s.segments.iter().flat_map(|g| &g.words);
            words.map(move |w| (s.source, w.id))
        })
        .collect();
    let place = |text: &str| {
        let id: WordId = text
            .trim()
            .parse()
            .map_err(|e: es_model::studio::IdError| invalid(e.to_string()))?;
        let at = words.iter().position(|&(_, w)| w == id);
        at.ok_or_else(|| invalid(format!("there is no word {id}")))
    };
    let mut named = HashSet::new();
    for part in list.split(',') {
        let (first, last) = match part.split_once('-') {
            Some((a, b)) => (place(a)?, place(b)?),
            None => (place(part)?, place(part)?),
        };
        if first > last || words[first].0 != words[last].0 {
            return Err(invalid(format!(
                "{}: a span runs forward through one source",
                part.trim()
            )));
        }
        named.extend(words[first..=last].iter().map(|&(_, id)| id));
    }
    if named.is_empty() {
        return Err(failed("no words were named"));
    }
    Ok(named)
}
