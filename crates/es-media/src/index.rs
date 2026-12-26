use crate::{Error, Result};
use es_model::studio::Ticks;
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameIndex {
    ns: Vec<u64>,
    keyframes: Vec<usize>,
}

pub(crate) fn stream_time(sample: &gst::Sample) -> Option<u64> {
    let buffer = sample.buffer()?;
    let at = buffer.pts().or_else(|| buffer.dts())?;
    let segment = sample.segment()?.downcast_ref::<gst::ClockTime>()?;
    Some(segment.to_stream_time(at).unwrap_or(at).nseconds())
}

fn ticks(ns: u64) -> Ticks {
    Ticks(((u128::from(ns) * 9 + 50_000) / 100_000) as i64)
}

impl FrameIndex {
    pub fn build(path: &Path) -> Result<FrameIndex> {
        let gst_err = |e: &dyn std::fmt::Display| Error::Decode(e.to_string());
        gst::init().map_err(|e| gst_err(&e))?;
        let pipeline = gst::parse::launch("filesrc name=src ! parsebin name=parse")
            .map_err(|e| gst_err(&e))?
            .downcast::<gst::Pipeline>()
            .map_err(|_| Error::Decode("not a pipeline".to_owned()))?;
        let sink = gst_app::AppSink::builder()
            .sync(false)
            .max_buffers(64)
            .build();
        pipeline.add(&sink).map_err(|e| gst_err(&e))?;
        let (Some(src), Some(parse)) = (pipeline.by_name("src"), pipeline.by_name("parse")) else {
            return Err(Error::Decode("parsebin is missing".to_owned()));
        };
        src.set_property("location", path);
        let input = sink.static_pad("sink");
        parse.connect_pad_added(move |_, pad| {
            let video = pad
                .current_caps()
                .unwrap_or_else(|| pad.query_caps(None))
                .structure(0)
                .is_some_and(|s| s.name().starts_with("video/"));
            if let Some(input) = input.as_ref().filter(|i| video && !i.is_linked()) {
                let _ = pad.link(input);
            }
        });
        let read = read(&pipeline, &sink);
        let _ = pipeline.set_state(gst::State::Null);
        let mut frames = read?;
        if frames.is_empty() {
            return Err(Error::Damaged("no video frames".to_owned()));
        }
        frames.sort_unstable();
        Ok(FrameIndex {
            keyframes: (0..frames.len()).filter(|&i| frames[i].1).collect(),
            ns: frames.into_iter().map(|(ns, _)| ns).collect(),
        })
    }

    pub fn len(&self) -> usize {
        self.ns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ns.is_empty()
    }

    fn at(&self, ns: u64) -> Ticks {
        ticks(ns - self.ns[0])
    }

    pub fn time(&self, frame: usize) -> Option<Ticks> {
        self.ns.get(frame).map(|&ns| self.at(ns))
    }

    pub fn at_or_before(&self, t: Ticks) -> usize {
        self.ns
            .partition_point(|&ns| self.at(ns) <= t)
            .saturating_sub(1)
    }

    pub fn nearest(&self, t: Ticks) -> usize {
        let before = self.at_or_before(t);
        match self.time(before + 1) {
            Some(after) if after - t <= t - self.at(self.ns[before]) => before + 1,
            _ => before,
        }
    }

    pub fn keyframe_near(&self, t: Ticks) -> usize {
        self.keyframes
            .iter()
            .copied()
            .min_by_key(|&k| (self.at(self.ns[k]) - t).0.unsigned_abs())
            .unwrap_or(0)
    }

    pub(crate) fn stream_ns(&self, frame: usize) -> u64 {
        self.ns[frame.min(self.ns.len() - 1)]
    }

    pub(crate) fn frame_of_stream_ns(&self, ns: u64) -> usize {
        let after = self.ns.partition_point(|&n| n < ns);
        match (after.checked_sub(1), self.ns.get(after)) {
            (Some(before), Some(&next)) if next - ns < ns - self.ns[before] => after,
            (Some(before), _) => before,
            (None, _) => 0,
        }
    }
}

fn read(pipeline: &gst::Pipeline, sink: &gst_app::AppSink) -> Result<Vec<(u64, bool)>> {
    let damaged = |why: String| Error::Damaged(why);
    let bus = pipeline
        .bus()
        .ok_or_else(|| Error::Decode("no bus".to_owned()))?;
    pipeline
        .set_state(gst::State::Playing)
        .map_err(|e| damaged(e.to_string()))?;
    let mut frames = Vec::new();
    let mut idle = 0;
    loop {
        if let Some(sample) = sink.try_pull_sample(gst::ClockTime::from_mseconds(100)) {
            idle = 0;
            if let (Some(ns), Some(buffer)) = (stream_time(&sample), sample.buffer()) {
                frames.push((ns, !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT)));
            }
            continue;
        }
        if let Some(message) = bus.pop_filtered(&[gst::MessageType::Error])
            && let gst::MessageView::Error(e) = message.view()
        {
            return Err(damaged(e.error().to_string()));
        }
        if sink.is_eos() {
            return Ok(frames);
        }
        idle += 1;
        if idle > 100 {
            return Err(damaged("reading stalled".to_owned()));
        }
    }
}
