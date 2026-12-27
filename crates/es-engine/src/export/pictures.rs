use super::canvas::{Canvas, Drawing};
use super::reels::{Footage, Reels};
use super::wait::{apart, close};
use super::{Edit, Error, Result};
use crate::tool;
use es_compose::{Compositor, RING};
use es_studio::Planner;
use std::io::Write;
use std::ops::Range;
use std::sync::atomic::AtomicBool;

pub(super) struct Pictures<'a> {
    edit: &'a Edit,
    cancel: &'a AtomicBool,
    reels: Reels,
    canvas: Canvas<'a, Compositor>,
}

impl<'a> Pictures<'a> {
    pub fn new(edit: &'a Edit, planner: &'a Planner, cancel: &'a AtomicBool) -> Pictures<'a> {
        let open = move || apart(cancel, Compositor::new);
        Pictures {
            edit,
            cancel,
            reels: Reels::new(true),
            canvas: Canvas::new(planner, edit.doc.fps, Box::new(open)),
        }
    }

    pub fn write(&mut self, frames: Range<i64>, pipe: &mut dyn Write) -> Result<()> {
        let footage = Footage {
            doc: &self.edit.doc,
            folder: &self.edit.folder,
            cancel: self.cancel,
        };
        for frame in frames {
            tool::check(self.cancel)?;
            let (_, moment) = self.edit.map.source_at(frame).ok_or(Error::Empty)?;
            let picture = self.reels.picture(footage, moment.source, moment.at)?;
            if self.canvas.in_flight() == RING
                && let Some(drawn) = self.canvas.finish()?
            {
                pipe.write_all(&drawn)?;
            }
            self.canvas.start(Drawing {
                frame,
                source: moment.source,
                picture,
            })?;
        }
        while let Some(drawn) = self.canvas.finish()? {
            pipe.write_all(&drawn)?;
        }
        Ok(())
    }
}

impl Drop for Pictures<'_> {
    fn drop(&mut self) {
        close(self.cancel, (self.reels.take(), self.canvas.take()));
    }
}
