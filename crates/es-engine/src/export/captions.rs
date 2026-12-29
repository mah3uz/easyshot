use super::{Edit, Result};
use es_model::studio::{EditDocument, Ticks, Transcript};
use es_studio::{Cue, cues};
use std::path::Path;

/// The captions in the time of the exported file, also when the video does not show them.
pub fn captions(doc: &EditDocument, transcript: &Transcript) -> Result<Vec<Cue>> {
    let edit = Edit::new(doc, Path::new("/"))?;
    let at = |frame| edit.doc.fps.frame_start(frame);
    let (first, last) = (at(edit.frames.start), at(edit.frames.end));
    let within = |t: Ticks| t.clamp(first, last) - first;
    let mut all = cues(&edit.doc, &edit.map, transcript);
    for cue in &mut all {
        (cue.start, cue.end) = (within(cue.start), within(cue.end));
        for word in cue.lines.iter_mut().flatten() {
            (word.start, word.end) = (within(word.start), within(word.end));
        }
    }
    all.retain(Cue::is_seen);
    Ok(all)
}
