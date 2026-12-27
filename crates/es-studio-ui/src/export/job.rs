use async_channel::Sender;
use es_engine::export::{self, Done, Job, Result, Step};
use es_media::{Encoder, working_encoders};
use es_model::studio::EditDocument;
use es_store::naming;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const BETWEEN: Duration = Duration::from_millis(100);
const PICTURE_FROM: f64 = 0.1;
const PICTURE_TO: f64 = 0.98;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Now {
    pub step: Step,
    pub whole: f64,
}

pub(super) struct Order {
    pub doc: EditDocument,
    pub folder: PathBuf,
    pub videos: PathBuf,
    pub work: PathBuf,
    pub name: String,
    /// `None` when they are still being looked for.
    pub encoders: Option<Vec<Encoder>>,
    pub first_chapter: String,
}

pub(super) fn run(order: &Order, tell: Sender<Now>, cancel: &AtomicBool) -> Result<Done> {
    fs::create_dir_all(&order.videos)?;
    let encoders = order.encoders.clone().unwrap_or_else(working_encoders);
    let records = es_project::records(&order.folder, &order.doc);
    let mut telling = Telling::new(tell);
    let next = || naming::unique_path(&order.name, &order.videos, "-", naming::exists);
    let job = Job {
        doc: &order.doc,
        records: &records,
        folder: &order.folder,
        out: &next(),
        next: Some(&next),
        work: &order.work,
        encoders: &encoders,
        first_chapter: &order.first_chapter,
    };
    let done = export::run(&job, &mut |step, part| telling.tell(step, part), cancel)?;
    if let Err(error) = es_store::exports::remember(&order.folder, &done.path) {
        tracing::warn!(%error, "the export was not noted in its project");
    }
    Ok(done)
}

struct Telling {
    to: Sender<Now>,
    told: Option<(Step, Instant)>,
    whole: f64,
}

impl Telling {
    fn new(to: Sender<Now>) -> Telling {
        Telling {
            to,
            told: None,
            whole: 0.0,
        }
    }

    /// A step can start over, on another encoder; the whole then waits where it was.
    fn tell(&mut self, step: Step, part: f64) {
        let whole = match step {
            Step::Sound => part * PICTURE_FROM,
            Step::Picture => PICTURE_FROM + part * (PICTURE_TO - PICTURE_FROM),
            Step::Finishing => PICTURE_TO + part * (1.0 - PICTURE_TO),
        };
        self.whole = self.whole.max(whole);
        let too_soon = |(told, at): (Step, Instant)| told == step && at.elapsed() < BETWEEN;
        if !self.told.is_some_and(too_soon) {
            self.told = Some((step, Instant::now()));
            let whole = self.whole;
            let _ = self.to.try_send(Now { step, whole });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_never_goes_back_and_quick_news_is_left_out() {
        let (to, told) = async_channel::unbounded();
        let mut telling = Telling::new(to);
        telling.tell(Step::Sound, 0.0);
        for part in 0..100 {
            telling.tell(Step::Sound, f64::from(part) / 100.0);
        }
        telling.tell(Step::Picture, 0.5);
        std::thread::sleep(BETWEEN);
        telling.tell(Step::Picture, 0.0);
        telling.tell(Step::Finishing, 0.0);
        let told: Vec<Now> = std::iter::from_fn(|| told.try_recv().ok()).collect();
        let steps: Vec<Step> = told.iter().map(|now| now.step).collect();
        let picture = Step::Picture;
        assert_eq!(steps, [Step::Sound, picture, picture, Step::Finishing]);
        assert!(told.is_sorted_by(|a, b| a.whole <= b.whole), "{told:?}");
    }
}
