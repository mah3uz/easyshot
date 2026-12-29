use super::support::{cut, document, source};
use crate::export::tests::captions::said;
use crate::player::Records;
use crate::player::timeline::{Edit, Timeline};
use es_model::studio::{FrameRate, Transcript};
use std::path::Path;
use std::sync::Arc;

#[test]
fn a_caption_is_in_the_plan_the_player_draws() {
    let mut doc = document(FrameRate::FPS_30);
    let a = source(&mut doc, "a.mkv", 30, 60);
    cut(&mut doc, a, 0, 2000, 100);
    doc.captions.enabled = true;
    let has_caption = |transcript: Option<Transcript>| {
        let records = Records {
            transcript,
            ..Records::default()
        };
        let edit = Edit {
            doc: Arc::new(doc.clone()),
            records: Arc::new(records),
            short_side: 360,
        };
        let timeline = Timeline::new(&edit, Path::new("/"));
        timeline.planner.plan(20).captions.is_some()
    };
    assert!(has_caption(Some(said(a, &[("Hello", 500, 1500)]))));
    assert!(!has_caption(None), "no transcript is no error");
}
