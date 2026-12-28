use super::host::Host;
use super::{Failure, Output, apply, invalid, open, transcript};
use es_model::studio::{EditDocument, WordId};
use es_studio::ops::{ApplyError, Batch, Cut, Op, OutputSpan};
use es_studio::{TimeMap, plan_cut, spoken};
use serde_json::json;
use std::ops::Range;
use std::path::Path;

pub(super) fn cut(
    host: &Host,
    dir: &Path,
    words: &str,
    dry_run: bool,
    base_rev: Option<u64>,
) -> Result<Output, Failure> {
    let project = open(host, dir)?;
    let doc = project.editor.document();
    let transcript = transcript::saved(dir)?;
    let chosen = transcript::named(&transcript, words)?;
    let plan = plan_cut(doc, &spoken(doc, &transcript), &chosen);
    let sorted = |mut ids: Vec<WordId>| {
        ids.sort();
        ids
    };
    let mut done = apply_cuts(host, dir, doc, &plan.cuts, "cut words", dry_run, base_rev)?;
    done.value["cut"] = json!(sorted(plan.cut));
    done.value["already_cut"] = json!(sorted(plan.already));
    done.value["also_cut"] = json!(sorted(plan.lost));
    Ok(done)
}

/// `cuts` run from the last to the first, so that none moves another.
pub(super) fn apply_cuts(
    host: &Host,
    dir: &Path,
    doc: &EditDocument,
    cuts: &[Range<i64>],
    label: &str,
    dry_run: bool,
    base_rev: Option<u64>,
) -> Result<Output, Failure> {
    if cuts.is_empty() {
        let current = doc.rev;
        if let Some(given) = base_rev.filter(|&given| given != current) {
            return Err(invalid(ApplyError::Stale { given, current }.to_string()));
        }
        let length = doc.fps.frame_start(TimeMap::new(doc).frames()).to_seconds();
        return Ok(Output::ok(json!({
            "rev": current, "ops": [], "warnings": [], "dry_run": dry_run,
            "length_before": length, "length_after": length
        })));
    }
    let fps = doc.fps;
    let mut batch = Batch::new(cuts.iter().map(|frames| {
        Op::from(Cut {
            range: None,
            output_range: Some(OutputSpan {
                start: fps.frame_start(frames.start),
                end: fps.frame_start(frames.end),
            }),
        })
    }));
    // The frames were counted in this document.
    batch.base_rev = base_rev.or(Some(doc.rev));
    batch.label = Some(label.to_owned());
    apply::apply(host, dir, &batch, dry_run, || {})
}
