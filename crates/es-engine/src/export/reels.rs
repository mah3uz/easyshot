use super::wait::{apart, close, wait};
use super::{Error, Result};
use crate::player::Upright;
use es_media::{Decoder, Error as Broken, Frame, Playback, probe};
use es_model::studio::{EditDocument, Source, SourceId, Ticks};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Longer than the decoder's own wait, after which it tries again in software.
const PATIENCE: Duration = Duration::from_secs(60);
/// Decoding this many frames is quicker than a new start.
const AHEAD: usize = 120;
const OPEN: usize = 4;

pub(crate) struct Reel {
    source: Source,
    path: PathBuf,
    whole: bool,
    decoder: Decoder,
    playing: Option<(Playback, usize)>,
    shown: Option<(Ticks, Arc<Upright>)>,
}

pub(crate) struct Reels {
    check_length: bool,
    open: Vec<Reel>,
}

#[derive(Clone, Copy)]
pub(crate) struct Footage<'a> {
    pub doc: &'a EditDocument,
    pub folder: &'a Path,
    pub cancel: &'a AtomicBool,
}

fn broken(why: &str) -> Broken {
    Broken::Decode(why.to_owned())
}

impl Reels {
    pub fn new(check_length: bool) -> Reels {
        Reels {
            check_length,
            open: Vec::new(),
        }
    }

    pub fn take(&mut self) -> Vec<Reel> {
        std::mem::take(&mut self.open)
    }

    pub fn picture(
        &mut self,
        footage: Footage<'_>,
        source: SourceId,
        at: Ticks,
    ) -> Result<Arc<Upright>> {
        let cancel = footage.cancel;
        let check_length = self.check_length;
        let reel = self.reel(footage, source, at)?;
        let failed = |path: &PathBuf, why| Error::Source {
            path: path.clone(),
            at,
            why,
        };
        if check_length {
            reel.check_end(at, cancel)?
                .map_err(|why| failed(&reel.path, why))?;
        }
        let want = reel.decoder.index().nearest(at);
        let time = reel.decoder.index().time(want).unwrap_or_default();
        if let Some((shown, picture)) = &reel.shown
            && *shown == time
        {
            return Ok(picture.clone());
        }
        let frame = match reel.read(want, time, cancel)? {
            Err(why) if reel.decoder.uses_hardware() => {
                tracing::warn!(%why, file = %reel.path.display(), "decoding again in software");
                let path = reel.path.clone();
                let decoder = apart(cancel, move || Decoder::open_software(&path))?;
                let decoder = decoder.map_err(|why| failed(&reel.path, why))?;
                close(cancel, std::mem::replace(&mut reel.decoder, decoder));
                reel.playing = None;
                reel.read(want, time, cancel)?
            }
            read => read,
        };
        let frame = frame.map_err(|why| failed(&reel.path, why))?;
        let picture = Arc::new(Upright::new(frame, reel.source.rotation));
        reel.shown = Some((time, picture.clone()));
        Ok(picture)
    }

    fn reel(&mut self, footage: Footage<'_>, source: SourceId, at: Ticks) -> Result<&mut Reel> {
        let reel = match self.open.iter().position(|r| r.source.id == source) {
            Some(n) => self.open.remove(n),
            None => {
                if self.open.len() == OPEN {
                    close(footage.cancel, self.open.remove(0));
                }
                open_reel(footage, source, at)?
            }
        };
        Ok(self.open.push_mut(reel))
    }
}

fn open_reel(footage: Footage<'_>, source: SourceId, at: Ticks) -> Result<Reel> {
    let source = footage.doc.source(source).ok_or(Error::Empty)?.clone();
    let path = footage.folder.join(&source.path);
    let file = path.clone();
    let decoder = apart(footage.cancel, move || Decoder::open(&file))?;
    let decoder = decoder.map_err(|why| Error::Source {
        path: path.clone(),
        at,
        why,
    })?;
    Ok(Reel {
        source,
        path,
        whole: false,
        decoder,
        playing: None,
        shown: None,
    })
}

impl Reel {
    /// A file cut short since it was added would show its last picture for all of the rest.
    fn check_end(&mut self, at: Ticks, cancel: &AtomicBool) -> Result<Result<(), Broken>> {
        let index = self.decoder.index();
        let last = index.time(index.len() - 1).unwrap_or_default();
        let frame = self.source.fps.frame_start(1);
        if self.whole || at - last <= frame + frame {
            return Ok(Ok(()));
        }
        let path = self.path.clone();
        let found = match apart(cancel, move || probe(&path))? {
            Ok(info) => info.duration,
            Err(why) => return Ok(Err(why)),
        };
        self.whole = found + frame >= self.source.duration;
        Ok(match self.whole {
            true => Ok(()),
            false => Err(Broken::Damaged(format!(
                "it is {found} long, not {}",
                self.source.duration
            ))),
        })
    }

    fn read(
        &mut self,
        want: usize,
        time: Ticks,
        cancel: &AtomicBool,
    ) -> Result<Result<Frame, Broken>> {
        let playing = match self.playing.take() {
            Some((playing, at)) if at < want && want - at <= AHEAD => playing,
            _ => self.decoder.play(time),
        };
        loop {
            let frame = match wait(playing.recv(), PATIENCE, cancel)? {
                None => return Ok(Err(broken("no picture came in time"))),
                Some(None) => return Ok(Err(broken("the file ended early"))),
                Some(Some(Err(why))) => return Ok(Err(why)),
                Some(Some(Ok(frame))) => frame,
            };
            // Two frames can share a time, and only one of them is ever delivered.
            if frame.time > time {
                return Ok(Err(broken("a picture is missing")));
            }
            if frame.time == time {
                self.playing = Some((playing, want));
                return Ok(Ok(frame));
            }
        }
    }
}
