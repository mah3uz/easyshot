use super::cut_words::apply_cuts;
use super::facts::{length, tell_unheard};
use super::host::Host;
use super::transcript::{self, LIMIT};
use super::{Failure, Output, failed, invalid, open, project_failure};
use crate::strings::fl;
use es_media::{LaneError, Peaks};
use es_model::AudioTrack;
use es_model::studio::{EditDocument, Ticks, Transcript, WordId};
use es_studio::{Silence, SoundLevels, Spoken, plan_cut, plan_silence, review, spoken};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

const POLL: Duration = Duration::from_millis(20);

pub(super) fn fillers(
    host: &Host,
    dir: &Path,
    list: Option<&[String]>,
    dry_run: bool,
    base_rev: Option<u64>,
) -> Result<Output, Failure> {
    let project = open(host, dir)?;
    let doc = project.editor.document();
    let transcript = transcript::saved(dir)?;
    let found = es_studio::fillers(&transcript, list);
    let words = spoken(doc, &transcript);
    let plan = plan_cut(doc, &words, &found.words);
    let mut done = told(
        host,
        dir,
        doc,
        Some(&transcript),
        &words,
        &plan.cuts,
        "remove fillers",
        dry_run,
        base_rev,
    )?;
    if !found.other_language.is_empty() {
        done.value["needs_list"] = json!({
            "sources": found.other_language, "how": fl!("studio-fillers-need-list")
        });
        if plan.cuts.is_empty() {
            done.value["note"] = json!(fl!("studio-fillers-need-list"));
        }
    }
    Ok(done)
}

pub(super) fn silence(
    host: &Host,
    dir: &Path,
    ask: &Silence,
    dry_run: bool,
    base_rev: Option<u64>,
) -> Result<Output, Failure> {
    let project = open(host, dir)?;
    let doc = project.editor.document();
    let transcript = es_project::transcript(dir).map_err(project_failure)?;
    let words = transcript.as_ref().map(|t| spoken(doc, t));
    let words = words.unwrap_or_default();
    let (tracks, without) = levels(host, dir, doc)?;
    let cuts = plan_silence(doc, &tracks, &words, ask);
    let frames: i64 = cuts.iter().map(|c| c.end - c.start).sum();
    if !cuts.is_empty() && frames >= es_studio::TimeMap::new(doc).frames() {
        return Err(invalid(
            "the whole video is silence by these settings; try a lower --threshold",
        ));
    }
    let mut done = told(
        host,
        dir,
        doc,
        transcript.as_ref(),
        &words,
        &cuts,
        "remove silence",
        dry_run,
        base_rev,
    )?;
    done.value["not_measured"] = json!(without);
    Ok(done)
}

#[allow(clippy::too_many_arguments)]
fn told(
    host: &Host,
    dir: &Path,
    doc: &EditDocument,
    transcript: Option<&Transcript>,
    words: &[Spoken],
    cuts: &[Range<i64>],
    label: &str,
    dry_run: bool,
    base_rev: Option<u64>,
) -> Result<Output, Failure> {
    let (texts, redaction) = match transcript {
        Some(t) => {
            let (texts, redaction) = transcript::texts(host, t)?;
            (texts, Some(redaction))
        }
        None => (HashMap::<WordId, String>::new(), None),
    };
    let before = length(doc).to_seconds();
    let mut done = apply_cuts(host, dir, doc, cuts, label, dry_run, base_rev)?;
    // One op for each cut would double the answer, which `cuts` already tells.
    if let Some(fields) = done.value.as_object_mut() {
        fields.remove("ops");
    }
    done.value["length_before"] = json!(before);
    done.value["redaction"] = json!(redaction);

    let parts = review(doc, words, cuts);
    let seconds = |frame: i64| doc.fps.frame_start(frame).to_seconds();
    let mut listed: Vec<Value> = Vec::new();
    let mut size = 0;
    done.value["left_out"] = Value::Null;
    for (n, part) in parts.iter().enumerate() {
        let said: Vec<&str> = part.words.iter().map(|id| texts[id].as_str()).collect();
        let at = |t: Ticks| t.to_seconds();
        let value = json!({
            "start": seconds(part.frames.start), "end": seconds(part.frames.end),
            "source": part.source,
            "source_start": at(part.span.start), "source_end": at(part.span.end),
            "words": part.words, "text": said.join(" "),
        });
        size += value.to_string().len();
        if size > LIMIT && n > 0 {
            let cuts = parts.len() - n;
            let how = fl!("studio-cuts-more", cuts = cuts);
            done.value["left_out"] = json!({"cuts": cuts, "how": how});
            break;
        }
        listed.push(value);
    }
    done.value["cuts"] = json!(listed);
    if parts.is_empty() {
        done.value["note"] = json!(fl!("studio-nothing-to-cut"));
    }
    tell_unheard(doc, &mut done);
    Ok(done)
}

fn levels(
    host: &Host,
    dir: &Path,
    doc: &EditDocument,
) -> Result<(Vec<SoundLevels>, Vec<es_model::studio::SourceId>), Failure> {
    host.stop_on_signals()?;
    let mut tracks = Vec::new();
    let mut without = Vec::new();
    for source in &doc.sources {
        if !doc.clips.iter().any(|c| c.span.source == source.id) {
            continue;
        }
        let heard: Vec<_> = doc
            .audio
            .tracks
            .iter()
            .filter(|t| t.source == source.id && !t.mute && t.volume > 0.0)
            .collect();
        if heard.is_empty() {
            without.push(source.id);
        }
        for track in heard {
            let path = dir.join(&source.path);
            let peaks = read(host, &path, track.audio_index as usize, &dir.join("cache"))?;
            tracks.push(SoundLevels {
                source: source.id,
                later: match track.role {
                    Some(AudioTrack::Mic) => source.offsets.mic,
                    Some(AudioTrack::System) => source.offsets.system,
                    None => Ticks::ZERO,
                },
                bucket: Peaks::span(0),
                peaks,
            });
        }
    }
    if tracks.is_empty() {
        return Err(invalid("this video has no sound to find silence in"));
    }
    Ok((tracks, without))
}

fn read(host: &Host, source: &Path, track: usize, cache: &Path) -> Result<Vec<u16>, Failure> {
    let lane = |e: LaneError| match e {
        LaneError::NotFound(path) => super::missing(&path),
        e => failed(e.to_string()),
    };
    // Dropping it stops the ffmpeg behind it.
    let peaks = Peaks::open(source, track, cache, || {}).map_err(lane)?;
    while !peaks.is_complete() {
        if let Some(e) = peaks.error() {
            return Err(lane(e));
        }
        host.check()?;
        std::thread::sleep(POLL);
    }
    let all = peaks.read(0, 0..peaks.len(0));
    let loudest = |p: es_media::Peak| p.low.unsigned_abs().max(p.high.unsigned_abs());
    Ok(all.into_iter().map(loudest).collect())
}
