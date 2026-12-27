use super::{Error, Result};
use crate::tool;
use std::io;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

const CLOSING: Duration = Duration::from_millis(200);
const LOOK: Duration = Duration::from_millis(50);

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

pub(super) fn wait<T>(
    work: impl Future<Output = T>,
    limit: Duration,
    cancel: &AtomicBool,
) -> Result<Option<T>> {
    let mut work = pin!(work);
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let start = Instant::now();
    loop {
        tool::check(cancel)?;
        if let Poll::Ready(done) = work.as_mut().poll(&mut Context::from_waker(&waker)) {
            return Ok(Some(done));
        }
        if start.elapsed() > limit {
            return Ok(None);
        }
        thread::park_timeout(LOOK);
    }
}

/// For work that cannot be stopped: a cancelled job leaves it behind to end by itself.
pub(super) fn apart<T: Send + 'static>(
    cancel: &AtomicBool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T> {
    let (send, done) = async_channel::bounded(1);
    thread::Builder::new()
        .name("es-export".to_owned())
        .spawn(move || {
            let _ = send.send_blocking(work());
        })?;
    match wait(done.recv(), Duration::MAX, cancel)? {
        Some(Ok(done)) => Ok(done),
        _ => Err(Error::Io(io::Error::other("a part of the export crashed"))),
    }
}

/// Waits for it, since a decoder or GPU library still in use as the process ends crashes it; a cancelled job waits only a moment.
pub(crate) fn close<T: Send + 'static>(cancel: &AtomicBool, old: T) {
    let closing = thread::Builder::new()
        .name("es-export".to_owned())
        .spawn(move || drop(old));
    let start = Instant::now();
    while closing.as_ref().is_ok_and(|c| !c.is_finished()) {
        if cancel.load(Ordering::Relaxed) && start.elapsed() > CLOSING {
            return;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::future::pending;

    #[test]
    fn what_never_comes_ends_at_the_limit() {
        let start = Instant::now();
        let limit = Duration::from_millis(120);
        let came = wait(pending::<()>(), limit, &AtomicBool::new(false)).unwrap();
        assert_eq!(came, None);
        assert!((limit..limit * 3).contains(&start.elapsed()));
    }

    #[test]
    fn a_cancel_does_not_wait_for_work_that_cannot_be_stopped() {
        let cancel = AtomicBool::new(false);
        let start = Instant::now();
        let ended = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(50));
                cancel.store(true, Ordering::Relaxed);
            });
            apart(&cancel, || thread::sleep(Duration::from_secs(3)))
        });
        assert!(matches!(ended, Err(Error::Cancelled)));
        assert!(start.elapsed() < Duration::from_millis(500));
        let crashed = apart(&AtomicBool::new(false), || panic!("on purpose"));
        assert!(matches!(crashed, Err::<(), _>(Error::Io(_))));
    }
}
