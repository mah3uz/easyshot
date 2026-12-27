use super::windows::Wiring;
use anyhow::{Result, bail};
use gpui::{App, Global, WeakEntity};
use std::cell::Cell;
use std::rc::Rc;

/// Set when the daemon quits on purpose: an event loop that ends without it lost its display.
#[derive(Clone, Default)]
pub struct Asked(Rc<Cell<bool>>);

impl Global for Asked {}

pub fn quit(cx: &mut App) {
    if let Some(asked) = cx.try_global::<Asked>() {
        asked.0.set(true);
    }
    cx.quit();
}

impl Wiring {
    /// Asks every editor and Studio to close, and quits only when none of them objects.
    pub fn quit(&self, cx: &mut App) {
        let editors: Vec<_> = self
            .editors
            .borrow()
            .iter()
            .filter_map(WeakEntity::upgrade)
            .collect();
        #[cfg(feature = "studio")]
        let studios = self.studios.open_windows();
        cx.spawn(async move |cx| {
            for editor in editors {
                let closing = editor.update(cx, |w, cx| w.request_close(cx));
                if !closing.await {
                    return;
                }
            }
            #[cfg(feature = "studio")]
            if !super::windows::studio::close_all(studios, cx).await {
                return;
            }
            cx.update(quit);
        })
        .detach();
    }
}

/// A non-zero exit, so the service manager restarts the daemon, unless it was asked to quit.
pub fn outcome(asked: &Asked, failed: Option<String>) -> Result<()> {
    if let Some(reason) = failed {
        bail!(reason);
    }
    if !asked.0.get() {
        tracing::error!("lost the connection to the display server; exiting");
        bail!("lost the connection to the display server");
    }
    Ok(())
}

#[cfg(test)]
#[path = "quit_tests.rs"]
mod tests;
