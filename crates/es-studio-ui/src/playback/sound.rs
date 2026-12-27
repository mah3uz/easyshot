use super::{Playback, PlaybackEvent};
use crate::strings::fl;
use es_engine::sound::{self, Error};
use gpui::{AppContext, Context, SharedString, Task};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Several edits in a row make the sound once.
pub const SOUND_DELAY: Duration = Duration::from_millis(400);
/// A drag that never tells of its end must not leave the video without its sound.
const HELD_DELAY: Duration = Duration::from_secs(5);
pub(crate) const CACHE: &str = "cache";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoundState {
    Ready,
    Preparing(u8),
    Failed(SharedString),
}

/// Dropping it cancels the work.
pub(super) struct Making {
    cancel: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for Making {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn explain(error: &Error) -> SharedString {
    match error {
        Error::NotInstalled(tool) => fl!("studio-sound-needs", tool = (*tool)),
        Error::Missing(path) => {
            fl!("studio-file-missing", name = path.display().to_string())
        }
        Error::NoSpace => fl!("studio-sound-no-space"),
        error => fl!("studio-sound-failed", reason = error.to_string()),
    }
    .into()
}

impl Playback {
    pub(super) fn set_wav(&mut self, wav: Option<PathBuf>) {
        if let Some(player) = &self.player {
            player.set_sound(wav.clone());
        }
        self.wav = wav;
    }

    pub(super) fn make_sound(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.making = None;
        let wait = match &mut self.held {
            Some(is_changed) => {
                *is_changed = true;
                HELD_DELAY
            }
            None => wait,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let Ok(Some((document, folder))) = this.read_with(cx, |this, cx| {
                let folder = this.session.read(cx).dir().to_path_buf();
                Some((this.document(cx)?, folder))
            }) else {
                return;
            };
            let (percent, percents) = async_channel::unbounded();
            let work = cx.background_spawn(async move {
                let mut last = 0;
                let mut progress = |part: f64| {
                    let now = (part * 100.) as u8;
                    if now != last {
                        last = now;
                        let _ = percent.try_send(now);
                    }
                };
                let cache = folder.join(CACHE);
                sound::render(&document, &folder, &cache, &mut progress, &stop)
            });
            while let Ok(percent) = percents.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.set_sound_state(SoundState::Preparing(percent), cx);
                });
            }
            let made = work.await;
            let _ = this.update(cx, |this, cx| this.sound_made(made, cx));
        });
        self.making = Some(Making {
            cancel,
            _task: task,
        });
        self.set_sound_state(SoundState::Preparing(0), cx);
    }

    fn sound_made(&mut self, made: sound::Result<Option<PathBuf>>, cx: &mut Context<Self>) {
        match made {
            Ok(wav) => {
                self.set_wav(wav);
                self.set_sound_state(SoundState::Ready, cx);
            }
            Err(Error::Cancelled) => {}
            Err(error) => {
                tracing::warn!(%error, "the sound was not made");
                self.set_wav(None);
                self.set_sound_state(SoundState::Failed(explain(&error)), cx);
            }
        }
    }

    fn set_sound_state(&mut self, state: SoundState, cx: &mut Context<Self>) {
        if self.sound != state {
            self.sound = state;
            cx.emit(PlaybackEvent::Changed);
        }
    }

    pub(crate) fn hold_sound(&mut self) {
        self.held = Some(false);
    }

    pub(crate) fn release_sound(&mut self, cx: &mut Context<Self>) {
        if self.held.take() == Some(true) {
            self.make_sound(SOUND_DELAY, cx);
        }
    }

    pub(crate) fn make_sound_again(&mut self, cx: &mut Context<Self>) {
        self.make_sound(Duration::ZERO, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_run_stops_the_older_one() {
        let run = || Making {
            cancel: Arc::default(),
            _task: Task::ready(()),
        };
        let mut making = Some(run());
        let older = making
            .as_ref()
            .map(|m| m.cancel.clone())
            .unwrap_or_default();
        making.replace(run());
        assert!(older.load(Ordering::Relaxed));
        let newer = making
            .as_ref()
            .map(|m| m.cancel.clone())
            .unwrap_or_default();
        assert!(!newer.load(Ordering::Relaxed));
    }
}
