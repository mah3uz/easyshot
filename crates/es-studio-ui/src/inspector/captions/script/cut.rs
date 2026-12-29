use super::text::Text;
use es_model::studio::{ClipId, EditDocument, Transcript, WordId};
use es_studio::{TimeMap, plan_cut, spoken};
use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

/// A video can be on the timeline twice, and only the words chosen in one of them go.
pub(crate) fn cuts(
    document: &EditDocument,
    transcript: &Transcript,
    text: &Text,
    chosen: &HashSet<(WordId, ClipId)>,
) -> Vec<Range<i64>> {
    let words = spoken(document, transcript);
    let ids: HashSet<WordId> = chosen.iter().map(|(id, _)| *id).collect();
    let everywhere = plan_cut(document, &words, &ids).cuts;

    let all = text.words.iter().map(|w| (w.id, w.clip));
    let others = all.filter(|place| ids.contains(&place.0) && !chosen.contains(place));
    let partly: BTreeSet<ClipId> = others.map(|(_, clip)| clip).collect();
    if partly.is_empty() {
        return everywhere;
    }
    let map = TimeMap::new(document);
    let mut cuts = Vec::new();
    for clip in map.clips().iter().rev() {
        let frames = clip.output();
        let inside = |cut: &Range<i64>| frames.start <= cut.start && cut.end <= frames.end;
        if !partly.contains(&clip.id) {
            cuts.extend(everywhere.iter().filter(|cut| inside(cut)).cloned());
            continue;
        }
        let here = chosen.iter().filter(|(_, of)| *of == clip.id);
        let here: HashSet<WordId> = here.map(|(id, _)| *id).collect();
        if !here.is_empty() {
            let plan = plan_cut(document, &words, &here);
            cuts.extend(plan.cuts.into_iter().filter(inside));
        }
    }
    cuts
}
