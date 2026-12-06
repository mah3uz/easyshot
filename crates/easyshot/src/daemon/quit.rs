use anyhow::{Result, bail};
use gpui::{App, Global};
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
