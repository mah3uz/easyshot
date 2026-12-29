use crate::export::Ended;
use crate::inspector::Inspector;
use crate::session::explain;
use crate::strings::fl;
use es_project::{Error, HeardTrack, Result, sound_levels};
use es_studio::SoundLevels;
use futures::FutureExt;
use futures::channel::oneshot;
use gpui::{Context, SharedString, Task};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

type Progress<'a> = &'a mut dyn FnMut(f64) -> ControlFlow<()>;
type Levels = Result<Vec<SoundLevels>>;

/// Tests give the window one that waits, or that knows the levels without a file.
pub type LevelReader = Arc<dyn Fn(&Path, &[HeardTrack], Progress) -> Levels + Send + Sync>;

pub(super) fn from_the_files() -> LevelReader {
    Arc::new(|dir, tracks, progress| sound_levels(dir, tracks, progress))
}

enum Told {
    Done(f64),
    End(Levels),
}

pub(super) struct Reading {
    pub done: f64,
    pub ended: Ended,
    stop: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub(super) enum Heard {
    Reading(Reading),
    Read(Vec<SoundLevels>),
    Failed(SharedString),
}

fn trouble(result: Option<Error>) -> SharedString {
    match result {
        None => fl!("studio-silence-unread").into(),
        Some(Error::ToolMissing(tool)) => fl!("studio-silence-needs", tool = tool).into(),
        Some(error) => explain(&error),
    }
}

impl Reading {
    pub fn start(
        reader: LevelReader,
        dir: PathBuf,
        tracks: Vec<HeardTrack>,
        cx: &mut Context<Inspector>,
    ) -> Reading {
        let (tell, told) = async_channel::unbounded();
        let (end, ended) = oneshot::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let is_stopped = stop.clone();
        let work = move || {
            let mut percent = None;
            let levels = reader(&dir, &tracks, &mut |done| {
                if is_stopped.load(Ordering::Relaxed) {
                    return ControlFlow::Break(());
                }
                let now = (done * 100.) as u8;
                if percent.replace(now) != Some(now) {
                    let _ = tell.try_send(Told::Done(done));
                }
                ControlFlow::Continue(())
            });
            let _ = tell.try_send(Told::End(levels));
            let _ = end.send(());
        };
        let thread = std::thread::Builder::new().name("es-levels".to_owned());
        if let Err(error) = thread.spawn(work) {
            tracing::warn!(%error, "the sound is not read");
        }
        let task = cx.spawn(async move |this, cx| {
            let mut heard = Heard::Failed(trouble(None));
            while let Ok(told) = told.recv().await {
                match told {
                    Told::Done(done) => {
                        let _ = this.update(cx, |this, cx| this.sound_is_read_to(done, cx));
                    }
                    Told::End(Ok(levels)) => heard = Heard::Read(levels),
                    Told::End(Err(error)) => {
                        tracing::warn!(%error, "the sound was not read");
                        heard = Heard::Failed(trouble(Some(error)));
                    }
                }
            }
            let _ = this.update(cx, |this, cx| this.sound_was_read(heard, cx));
        });
        Reading {
            done: 0.,
            ended: ended.shared(),
            stop,
            _task: task,
        }
    }
}
