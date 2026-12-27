use crate::export::Error as Export;
use crate::export::reels::{Footage, Reels};
use crate::export::wait::close;
use crate::player::{Composer, Records};
use es_compose::{ComposeError, FrameFormat};
use es_model::studio::EditDocument;
use es_studio::{Planner, TimeMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no clip is shown at that time")]
    NoClip,
    #[error("the clip's source is not in the project")]
    NoSource,
    #[error("{0} is missing")]
    Missing(PathBuf),
    #[error("{}: {why}", path.display())]
    Source { path: PathBuf, why: es_media::Error },
    #[error("the picture cannot be drawn: {0}")]
    Drawing(ComposeError),
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    Io(io::Error),
}

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Still {
    doc: EditDocument,
    folder: PathBuf,
    map: TimeMap,
    planner: Planner,
    composer: Composer,
    reels: Reels,
}

impl Still {
    pub fn new(doc: &EditDocument, records: &Records, folder: &Path, size: (u32, u32)) -> Still {
        Still {
            map: TimeMap::new(doc),
            planner: Planner::new(doc, &records.borrowed(), size, folder),
            doc: doc.clone(),
            folder: folder.to_owned(),
            composer: Composer::default(),
            // A file cut short still shows what it has, where an export refuses it.
            reels: Reels::new(false),
        }
    }

    pub fn draw(&mut self, frame: i64, cancel: &AtomicBool) -> Result<Picture, Error> {
        let (_, moment) = self.map.source_at(frame).ok_or(Error::NoClip)?;
        let source = self.doc.source(moment.source).ok_or(Error::NoSource)?;
        let path = self.folder.join(&source.path);
        if !path.is_file() {
            return Err(Error::Missing(path));
        }
        let footage = Footage {
            doc: &self.doc,
            folder: &self.folder,
            cancel,
        };
        let upright = self
            .reels
            .picture(footage, moment.source, moment.at)
            .map_err(|e| match e {
                Export::Source { path, why, .. } => Error::Source { path, why },
                Export::Cancelled => Error::Cancelled,
                Export::Io(e) => Error::Io(e),
                other => Error::Io(io::Error::other(other.to_string())),
            })?;
        let plan = self.planner.plan(frame);
        let drawn = self
            .composer
            .draw(&plan, &[(moment.source, &upright)], FrameFormat::Bgra)
            .map_err(Error::Drawing)?;
        let mut rgba = drawn.data;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(Picture {
            width: drawn.width,
            height: drawn.height,
            rgba,
        })
    }
}

impl Drop for Still {
    fn drop(&mut self) {
        close(&AtomicBool::new(false), self.reels.take());
    }
}
