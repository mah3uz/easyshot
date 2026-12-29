use super::text::Text;
use es_model::studio::{EditDocument, Transcript, WordId};
use es_studio::{TimeMap, plan_cut, spoken};
use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

/// A video can be on the timeline twice, and only the words chosen in one of them go.
pub fn cuts(
    document: &EditDocument,
    transcript: &Transcript,
    text: &Text,
    chosen: Range<usize>,
) -> Vec<Range<i64>> {
    let words = spoken(document, transcript);
    let ids: HashSet<WordId> = text.words[chosen.clone()].iter().map(|w| w.id).collect();
    let everywhere = plan_cut(document, &words, &ids).cuts;

    let is_chosen = |i: usize| chosen.contains(&i);
    let others = text.words.iter().enumerate();
    let others = others.filter(|(i, w)| !is_chosen(*i) && ids.contains(&w.id));
    let partly: BTreeSet<_> = others.map(|(_, w)| w.clip).collect();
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
        let here = text.words[chosen.clone()].iter();
        let here: HashSet<WordId> = here.filter(|w| w.clip == clip.id).map(|w| w.id).collect();
        if !here.is_empty() {
            let plan = plan_cut(document, &words, &here);
            cuts.extend(plan.cuts.into_iter().filter(inside));
        }
    }
    cuts
}
