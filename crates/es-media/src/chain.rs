use crate::probe::Streams;
use crate::{Error, Result};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use std::path::Path;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

fn fail(e: impl std::fmt::Display) -> Error {
    Error::Decode(e.to_string())
}

fn demuxer(streams: &Streams) -> Option<&'static str> {
    match streams.container.split(',').next()? {
        "matroska" => Some("matroskademux"),
        "mov" => Some("qtdemux"),
        _ => None,
    }
}

fn has(element: &str) -> bool {
    gst::ElementFactory::find(element).is_some()
}

pub(crate) fn hardware_available(streams: &Streams) -> bool {
    streams.codec == "h264" && demuxer(streams).is_some() && has("nvh264dec") && has("cudadownload")
}

fn description(streams: &Streams, hardware: bool) -> String {
    let decode = match demuxer(streams).filter(|_| streams.codec == "h264") {
        // Without CUDA memory the frames skipped by a seek are downloaded too.
        Some(demux) if hardware => format!(
            "{demux} name=head ! h264parse ! nvh264dec max-display-delay=0 \
             ! video/x-raw(memory:CUDAMemory) ! cudadownload"
        ),
        // One thread per core is several times slower than eight.
        Some(demux) if has("avdec_h264") => {
            format!("{demux} name=head ! h264parse ! avdec_h264 max-threads=8")
        }
        _ => "decodebin3 name=head".to_owned(),
    };
    format!(
        "{decode} ! videoconvert n-threads=4 ! video/x-raw,format=NV12 \
         ! appsink name=sink sync=false max-buffers=4"
    )
}

pub(crate) struct Chain {
    pub pipeline: gst::Pipeline,
    sink: gst_app::AppSink,
}

impl Chain {
    pub fn open(path: &Path, streams: &Streams, hardware: bool) -> Result<Chain> {
        let pipeline = gst::parse::launch(&description(streams, hardware))
            .map_err(fail)?
            .downcast::<gst::Pipeline>()
            .map_err(|_| fail("not a pipeline"))?;
        let sink = pipeline
            .by_name("sink")
            .and_then(|s| s.downcast::<gst_app::AppSink>().ok())
            .ok_or_else(|| fail("appsink is missing"))?;
        let chain = Chain { pipeline, sink };
        // A `filesrc` written into the description is started, without its location, while parsing.
        let src = gst::ElementFactory::make("filesrc")
            .property("location", path)
            .build()
            .map_err(fail)?;
        let head = chain
            .pipeline
            .by_name("head")
            .ok_or_else(|| fail("the pipeline has no input"))?;
        chain.pipeline.add(&src).map_err(fail)?;
        src.link(&head).map_err(fail)?;
        chain
            .pipeline
            .set_state(gst::State::Playing)
            .map_err(|e| chain.error().unwrap_or_else(|| fail(e)))?;
        let (state, _, _) = chain
            .pipeline
            .state(gst::ClockTime::from_seconds(WAIT.as_secs()));
        state.map_err(|e| chain.error().unwrap_or_else(|| fail(e)))?;
        Ok(chain)
    }

    fn error(&self) -> Option<Error> {
        let message = self
            .pipeline
            .bus()?
            .pop_filtered(&[gst::MessageType::Error])?;
        match message.view() {
            gst::MessageView::Error(e) => Some(fail(e.error())),
            _ => None,
        }
    }

    pub fn seek(&self, ns: u64, keyframe: bool) -> Result<()> {
        let how = if keyframe {
            gst::SeekFlags::KEY_UNIT | gst::SeekFlags::SNAP_BEFORE
        } else {
            gst::SeekFlags::ACCURATE
        };
        self.pipeline
            .seek_simple(
                gst::SeekFlags::FLUSH | how,
                gst::ClockTime::from_nseconds(ns),
            )
            .map_err(|e| self.error().unwrap_or_else(|| fail(e)))
    }

    pub fn pull(&self, stop: impl Fn() -> bool) -> Result<Option<gst::Sample>> {
        let start = Instant::now();
        loop {
            if let Some(sample) = self.sink.try_pull_sample(gst::ClockTime::from_mseconds(50)) {
                return Ok(Some(sample));
            }
            if let Some(error) = self.error() {
                return Err(error);
            }
            if self.sink.is_eos() {
                return Ok(None);
            }
            if stop() {
                return Err(Error::Superseded);
            }
            if start.elapsed() > WAIT {
                return Err(fail("no frame arrived"));
            }
        }
    }
}

impl Drop for Chain {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}
