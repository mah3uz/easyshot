use super::export::export_failure;
use super::host::Host;
use super::pictures::{new_file, save};
use super::transcript::{redacted, saved};
use super::{Failure, Output, Subtitles, open};
use es_project::not_transcribed;
use serde_json::json;
use std::path::Path;

pub(super) fn write(
    host: &Host,
    dir: &Path,
    format: Subtitles,
    out: Option<&Path>,
) -> Result<Output, Failure> {
    let (extension, written): (_, fn(&[es_studio::Cue]) -> String) = match format {
        Subtitles::Srt => ("srt", es_studio::srt),
        Subtitles::Vtt => ("vtt", es_studio::vtt),
    };
    let out = out.map(|out| new_file(out, extension)).transpose()?;
    let project = open(host, dir)?;
    let doc = project.editor.document();
    let (transcript, redaction) = redacted(host, saved(dir)?)?;
    let cues = es_engine::export::captions(doc, &transcript).map_err(|e| export_failure(&e))?;
    let text = written(&cues);
    let mut done = Output::ok(json!({
        "rev": doc.rev, "format": extension, "cues": cues.len(),
        "not_transcribed": not_transcribed(doc, &transcript), "redaction": redaction
    }));
    done.text = Some(match out {
        Some(out) => {
            save(&out, text.as_bytes())?;
            done.value["path"] = json!(out);
            out.display().to_string()
        }
        None => {
            done.value["text"] = json!(text);
            text.trim_end().to_owned()
        }
    });
    Ok(done)
}
