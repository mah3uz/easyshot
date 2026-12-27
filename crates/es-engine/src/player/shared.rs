use super::sound::Sound;
use super::timeline::{Records, Timeline};
use super::{Seek, Shown, State};
use es_media::Decoder;
use es_model::studio::{EditDocument, SourceId};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::Wake;
use std::thread::JoinHandle;
use std::time::Instant;

pub(super) enum Transport {
    Play,
    Pause,
    Seek(i64, Seek),
}

pub(super) enum Event {
    Planned(Box<Timeline>),
    Opened {
        source: SourceId,
        path: PathBuf,
        decoder: es_media::Result<Decoder>,
    },
    Sound {
        id: u64,
        sound: Result<Sound, String>,
    },
    SoundEnded(u64),
    SoundFailed(u64, String),
}

#[derive(Default)]
pub(super) struct Inbox {
    pub edit: Option<(Arc<EditDocument>, Arc<Records>)>,
    pub sound: Option<Option<PathBuf>>,
    pub short_side: Option<u32>,
    pub rate: Option<u32>,
    pub transport: Vec<Transport>,
    pub events: Vec<Event>,
    woken: bool,
    quit: bool,
}

impl Inbox {
    pub fn transport(&mut self, next: Transport) {
        if matches!(
            (self.transport.last(), &next),
            (Some(Transport::Seek(..)), Transport::Seek(..))
        ) {
            self.transport.pop();
        }
        self.transport.push(next);
    }
}

#[derive(Default)]
pub(super) struct View {
    pub latest: Option<Arc<Shown>>,
    pub state: State,
}

pub(super) struct Shared {
    inbox: Mutex<Inbox>,
    posted: Condvar,
    view: Mutex<View>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    notify: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn new(notify: Box<dyn Fn() + Send + Sync>) -> Shared {
        Shared {
            inbox: Mutex::default(),
            posted: Condvar::new(),
            view: Mutex::default(),
            workers: Mutex::default(),
            notify,
        }
    }

    fn inbox(&self) -> MutexGuard<'_, Inbox> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn view(&self) -> MutexGuard<'_, View> {
        self.view.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn mail(&self, write: impl FnOnce(&mut Inbox)) {
        let mut inbox = self.inbox();
        write(&mut inbox);
        inbox.woken = true;
        self.posted.notify_one();
    }

    pub fn post(&self, event: Event) {
        let mut inbox = self.inbox();
        if inbox.quit {
            // Closing a decoder or a sound takes time, so not under the lock.
            drop(inbox);
            drop(event);
            return;
        }
        inbox.events.push(event);
        inbox.woken = true;
        self.posted.notify_one();
    }

    pub fn quit(&self) {
        self.mail(|inbox| inbox.quit = true);
    }

    pub fn wait(&self, until: Option<Instant>) -> Option<Inbox> {
        let mut inbox = self.inbox();
        loop {
            if inbox.quit {
                let left = std::mem::take(&mut *inbox);
                inbox.quit = true;
                drop(inbox);
                drop(left);
                return None;
            }
            if inbox.woken {
                return Some(std::mem::take(&mut *inbox));
            }
            inbox = match until {
                None => self
                    .posted
                    .wait(inbox)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(until) => {
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Some(Inbox::default());
                    }
                    self.posted
                        .wait_timeout(inbox, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
            };
        }
    }

    pub fn show(&self, state: State, latest: Option<Arc<Shown>>) {
        {
            let mut view = self.view();
            let same = match (&view.latest, &latest) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if same && view.state == state {
                return;
            }
            *view = View { latest, state };
        }
        if !self.inbox().quit {
            (self.notify)();
        }
    }

    pub fn background(
        self: &Arc<Self>,
        job: impl FnOnce(&Arc<Shared>) -> Option<Event> + Send + 'static,
    ) -> std::io::Result<()> {
        let shared = self.clone();
        let worker = std::thread::Builder::new()
            .name("es-play-work".to_owned())
            .spawn(move || {
                if let Some(event) = job(&shared) {
                    shared.post(event);
                }
            })?;
        let mut workers = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        workers.retain(|w| !w.is_finished());
        workers.push(worker);
        Ok(())
    }

    pub fn join(&self) {
        let workers =
            std::mem::take(&mut *self.workers.lock().unwrap_or_else(PoisonError::into_inner));
        for worker in workers {
            let _ = worker.join();
        }
    }

    pub fn close<T: Send + 'static>(self: &Arc<Self>, old: T) {
        let _ = self.background(move |_| {
            drop(old);
            None
        });
    }
}

impl Wake for Shared {
    fn wake(self: Arc<Self>) {
        self.mail(|_| {});
    }
}
