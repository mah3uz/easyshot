use super::{Wiring, handle, opened, studio};
use crate::daemon::pickers;
use es_app::errors::Result;
use es_app::windows::{WindowHandle, WindowKey, WindowKind};
use es_protocol::{ArgValue, PATH_ARG, Route, RouteArgs};
use es_shell::studio_start::{self, StudioStart, StudioStartDeps, StudioStartEvent};
use gpui::{App, Entity};
use std::path::Path;
use std::rc::Rc;

pub(super) fn open(w: &Rc<Wiring>, cx: &mut App) -> Result<Rc<dyn WindowHandle>> {
    let deps = StudioStartDeps {
        history: w.history.clone(),
        paths: w.paths.clone(),
        files: w.files.clone(),
        open_picker: pickers::offered(w, &w.studios.picker),
    };
    let window = opened(studio_start::open(deps, cx))?;
    let view = window
        .read(cx)
        .ok()
        .and_then(|root| root.view().clone().downcast::<StudioStart>().ok());
    if let Some(view) = view {
        w.studios.start.replace(Some(view.downgrade()));
        let w = w.clone();
        cx.subscribe(
            &view,
            move |view, event: &StudioStartEvent, cx| match event {
                StudioStartEvent::Open(file) => open_studio(&w, &view, file, cx),
                StudioStartEvent::Record => w.dispatch(Route::Record, cx),
            },
        )
        .detach();
    }
    Ok(handle(window))
}

fn open_studio(w: &Rc<Wiring>, view: &Entity<StudioStart>, file: &Path, cx: &mut App) {
    let mut args = RouteArgs::default();
    args.0
        .insert(PATH_ARG.to_owned(), ArgValue::Path(file.to_owned()));
    if let Err(error) = Route::parse("studio", &args) {
        tracing::info!(%error, file = %file.display(), "not for the Studio");
        studio::say_failed(cx);
        return view.update(cx, |v, cx| v.not_opened(cx));
    }
    let (w, view, opening) = (w.clone(), view.downgrade(), studio::opening(file, cx));
    cx.spawn(async move |cx| {
        let is_open = opening.await;
        cx.update(|cx| {
            if is_open {
                w.windows
                    .close(WindowKind::StudioStart, &WindowKey::Single, cx);
            } else {
                let _ = view.update(cx, |v, cx| v.not_opened(cx));
            }
        });
    })
    .detach();
}
