use super::{Error, Result};
use crate::player::{Upright, layers};
use es_compose::{ComposeError, Compositor, FrameFormat};
use es_model::studio::{FramePlan, FrameRate, SourceId};
use es_studio::Planner;
use std::collections::VecDeque;
use std::sync::Arc;

pub(super) trait Gpu {
    fn submit(&mut self, plan: &FramePlan, drawing: &Drawing) -> Result<(), ComposeError>;
    fn finish(&mut self) -> Result<Option<Vec<u8>>, ComposeError>;
}

impl Gpu for Compositor {
    fn submit(&mut self, plan: &FramePlan, drawing: &Drawing) -> Result<(), ComposeError> {
        let pictures = [(drawing.source, &*drawing.picture)];
        Compositor::submit(self, plan, &layers(plan, &pictures), &[], FrameFormat::Nv12)
    }

    fn finish(&mut self) -> Result<Option<Vec<u8>>, ComposeError> {
        Ok(Compositor::finish(self)?.map(|frame| frame.data))
    }
}

pub(super) struct Drawing {
    pub frame: i64,
    pub source: SourceId,
    pub picture: Arc<Upright>,
}

type Open<'a, G> = Box<dyn Fn() -> Result<Result<G, ComposeError>> + Send + 'a>;

pub(super) struct Canvas<'a, G> {
    planner: &'a Planner,
    fps: FrameRate,
    open: Open<'a, G>,
    gpu: Option<G>,
    drawing: VecDeque<Drawing>,
    lost: bool,
}

impl<'a, G: Gpu> Canvas<'a, G> {
    pub fn new(planner: &'a Planner, fps: FrameRate, open: Open<'a, G>) -> Canvas<'a, G> {
        Canvas {
            planner,
            fps,
            open,
            gpu: None,
            drawing: VecDeque::new(),
            lost: false,
        }
    }

    pub fn take(&mut self) -> Option<G> {
        self.gpu.take()
    }

    pub fn in_flight(&self) -> usize {
        self.drawing.len()
    }

    pub fn start(&mut self, drawing: Drawing) -> Result<()> {
        self.drawing.push_back(drawing);
        self.submit_from(self.drawing.len() - 1)
    }

    pub fn finish(&mut self) -> Result<Option<Vec<u8>>> {
        while let Some(oldest) = self.drawing.front().map(|d| d.frame) {
            let finished = match &mut self.gpu {
                Some(gpu) => gpu.finish(),
                None => Ok(None),
            };
            match finished {
                Ok(Some(drawn)) => {
                    self.drawing.pop_front();
                    return Ok(Some(drawn));
                }
                Ok(None) => {
                    let why = ComposeError::Gpu("no frame came back".to_owned());
                    return Err(self.failed(oldest, why));
                }
                Err(why) => {
                    self.lose(oldest, why)?;
                    self.submit_from(0)?;
                }
            }
        }
        Ok(None)
    }

    fn submit_from(&mut self, first: usize) -> Result<()> {
        let mut next = first;
        while let Some(drawing) = self.drawing.get(next) {
            let frame = drawing.frame;
            if self.gpu.is_none() {
                let opened = (self.open)()?;
                self.gpu = Some(opened.map_err(|why| self.failed(frame, why))?);
            }
            let plan = self.planner.plan(frame);
            let submitted = self.gpu.as_mut().map(|gpu| gpu.submit(&plan, drawing));
            match submitted {
                Some(Err(why)) => {
                    self.lose(frame, why)?;
                    next = 0;
                }
                _ => next += 1,
            }
        }
        Ok(())
    }

    fn lose(&mut self, frame: i64, why: ComposeError) -> Result<()> {
        if self.lost || !matches!(why, ComposeError::DeviceLost(_)) {
            return Err(self.failed(frame, why));
        }
        tracing::warn!(%why, "the GPU was lost, opening it again");
        self.lost = true;
        self.gpu = None;
        Ok(())
    }

    fn failed(&self, frame: i64, why: ComposeError) -> Error {
        Error::Drawing {
            at: self.fps.frame_start(frame),
            why,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::player::tests::support::document;
    use es_compose::RING;
    use es_model::studio::IdCounter;
    use std::cell::Cell;
    use std::path::Path;
    use std::rc::Rc;

    struct Fake {
        works: Rc<Cell<u32>>,
        waiting: VecDeque<i64>,
    }

    impl Fake {
        fn use_once(&self) -> Result<(), ComposeError> {
            match self.works.get() {
                0 => Err(ComposeError::DeviceLost("gone".to_owned())),
                n => {
                    self.works.set(n - 1);
                    Ok(())
                }
            }
        }
    }

    impl Gpu for Fake {
        fn submit(&mut self, _: &FramePlan, drawing: &Drawing) -> Result<(), ComposeError> {
            assert!(self.waiting.len() < RING);
            self.use_once()?;
            self.waiting.push_back(drawing.frame);
            Ok(())
        }

        fn finish(&mut self) -> Result<Option<Vec<u8>>, ComposeError> {
            let frame = self.waiting.pop_front();
            self.use_once()?;
            Ok(frame.map(|f| vec![f as u8]))
        }
    }

    fn drawn(first_works: u32, second_works: u32) -> Result<Vec<u8>> {
        let doc = document(FrameRate::FPS_60);
        let planner = Planner::new(&doc, &[], (64, 36), Path::new("/"));
        let next = Cell::new(Some(first_works));
        let open = move || {
            let works = next.replace(Some(second_works)).unwrap();
            Ok(Ok(Fake {
                works: Rc::new(Cell::new(works)),
                waiting: VecDeque::new(),
            }))
        };
        let mut canvas = Canvas::new(&planner, doc.fps, Box::new(open));
        let source = IdCounter::default().mint();
        let mut out = Vec::new();
        for frame in 0..10 {
            if canvas.in_flight() == RING {
                out.extend(canvas.finish()?.unwrap());
            }
            canvas.start(Drawing {
                frame,
                source,
                picture: Arc::new(Upright::black()),
            })?;
        }
        while let Some(frame) = canvas.finish()? {
            out.extend(frame);
        }
        Ok(out)
    }

    #[test]
    fn a_gpu_lost_at_any_moment_leaves_every_frame_once_and_in_order() {
        for works in 0..20 {
            let whole: Vec<u8> = (0..10).collect();
            assert_eq!(drawn(works, 1000).unwrap(), whole, "lost after {works}");
        }
    }

    #[test]
    fn a_gpu_lost_twice_ends_the_export() {
        let ended = drawn(7, 5);
        let lost = |e: &Error| {
            matches!(
                e,
                Error::Drawing {
                    why: ComposeError::DeviceLost(_),
                    ..
                }
            )
        };
        assert!(ended.is_err_and(|e| lost(&e)));
    }
}
