use super::Output;
use super::shared::{Event, Shared};
use es_model::studio::Ticks;
use gstreamer as gst;
use gstreamer::prelude::*;
use std::path::Path;
use std::sync::Arc;

const PATIENCE: gst::ClockTime = gst::ClockTime::from_seconds(5);

pub(super) type MakeSink = Arc<dyn Fn() -> Result<gst::Element, String> + Send + Sync>;

pub(super) fn sink(output: Output) -> MakeSink {
    Arc::new(move || match output {
        Output::Speakers => make("autoaudiosink"),
        Output::Silent => {
            let sink = make("fakesink")?;
            sink.set_property("sync", true);
            Ok(sink)
        }
    })
}

pub(super) fn make(element: &str) -> Result<gst::Element, String> {
    gst::ElementFactory::make(element)
        .build()
        .map_err(|_| format!("GStreamer element {element} is missing"))
}

fn ns(t: Ticks) -> gst::ClockTime {
    gst::ClockTime::from_nseconds((u128::from(t.0.max(0).unsigned_abs()) * 100_000 / 9) as u64)
}

fn ticks(t: gst::ClockTime) -> Ticks {
    Ticks((u128::from(t.nseconds()) * 9 / 100_000) as i64)
}

pub(super) struct Sound {
    pipeline: gst::Pipeline,
    length: Ticks,
}

impl Sound {
    pub fn open(
        wav: &Path,
        id: u64,
        sink: &MakeSink,
        shared: &Arc<Shared>,
    ) -> Result<Sound, String> {
        let text = |e: &dyn std::fmt::Display| e.to_string();
        gst::init().map_err(|e| text(&e))?;
        let file = make("filesrc")?;
        file.set_property("location", wav);
        let parts = [
            file,
            make("wavparse")?,
            make("audioconvert")?,
            make("scaletempo")?,
            make("audioconvert")?,
            make("audioresample")?,
            sink()?,
        ];
        let pipeline = gst::Pipeline::new();
        pipeline.add_many(&parts).map_err(|e| text(&e))?;
        gst::Element::link_many(&parts).map_err(|e| text(&e))?;
        let bus = pipeline.bus().ok_or("the pipeline has no bus")?;
        let mut sound = Sound {
            pipeline,
            length: Ticks::ZERO,
        };
        let shared = shared.clone();
        let (failed, failure) = std::sync::mpsc::channel();
        bus.set_sync_handler(move |_, message| {
            match message.view() {
                gst::MessageView::Eos(_) => shared.post(Event::SoundEnded(id)),
                gst::MessageView::Error(e) => {
                    let why = e.error().to_string();
                    let _ = failed.send(why.clone());
                    shared.post(Event::SoundFailed(id, why));
                }
                _ => {}
            }
            gst::BusSyncReply::Drop
        });
        let opened = sound
            .pipeline
            .set_state(gst::State::Paused)
            .and_then(|_| sound.pipeline.state(PATIENCE).0);
        match opened {
            Ok(gst::StateChangeSuccess::Success | gst::StateChangeSuccess::NoPreroll) => {}
            Ok(_) => return Err("the sound did not start in time".to_owned()),
            Err(e) => return Err(failure.try_recv().unwrap_or_else(|_| text(&e))),
        }
        sound.length = sound
            .pipeline
            .query_duration::<gst::ClockTime>()
            .map(ticks)
            .ok_or("the sound has no length")?;
        Ok(sound)
    }

    pub fn length(&self) -> Ticks {
        self.length
    }

    pub fn play_from(&self, at: Ticks, rate: u32) -> Result<(), String> {
        self.pipeline
            .seek(
                f64::from(rate),
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::SeekType::Set,
                ns(at),
                gst::SeekType::None,
                gst::ClockTime::NONE,
            )
            .map_err(|e| e.to_string())?;
        self.pipeline
            .set_state(gst::State::Playing)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn pause(&self) {
        let _ = self.pipeline.set_state(gst::State::Paused);
    }

    pub fn position(&self) -> Option<Ticks> {
        self.pipeline.query_position::<gst::ClockTime>().map(ticks)
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}
