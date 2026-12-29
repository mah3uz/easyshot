use crate::agent::{Failure, serve};
use crate::daemon::windows::studio::{OpenProject, open_projects};
use es_protocol::agent::{AgentReply, ErrorCode, ReplyKind, StudioAsk, StudioRoute};
use es_studio_ui::window::AgentRefused;
use gpui::{App, AppContext as _, AsyncApp, Task};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

const TRIES: usize = 3;
/// A longer message could get the daemon thrown off the bus.
const MAX_ANSWER_BYTES: usize = 16 << 20;

fn failed(message: impl Into<String>) -> Failure {
    Failure {
        code: ErrorCode::Failed,
        message: message.into(),
        hint: None,
    }
}

fn refused(why: AgentRefused) -> Failure {
    failed(why.to_string())
}

fn not_open() -> Failure {
    Failure {
        code: ErrorCode::NotFound,
        ..failed("no window has this project open")
    }
}

pub(super) fn run(route: StudioRoute, cx: &mut App) -> Task<AgentReply> {
    cx.spawn(async move |cx| {
        let kind = ReplyKind::Studio;
        match answer(route, cx).await {
            Ok(said) => AgentReply {
                studio: Some(said),
                ..AgentReply::ok(kind)
            },
            Err(why) => AgentReply::failed(kind, why.code, why.message).hinted(why.hint),
        }
    })
}

async fn answer(route: StudioRoute, cx: &mut AsyncApp) -> Result<Value, Failure> {
    let StudioRoute { project, ask } = route;
    let OpenProject { dir, view, .. } = find(project, cx).await.ok_or_else(not_open)?;
    let ask = Arc::new(ask);
    let is_read = *ask == StudioAsk::Read;
    for _ in 0..TRIES {
        let work = view.read_with(cx, |view, cx| match is_read {
            true => view.agent_may_read(cx).ok_or_else(not_open),
            false => view.agent_may_change(cx).map_err(refused),
        });
        let mut work = work.map_err(|_| not_open())??;
        let (dir, ask) = (dir.clone(), ask.clone());
        let done = cx.background_spawn(async move {
            let (said, change) = serve(&dir, &mut work, &ask)?;
            if said.to_string().len() > MAX_ANSWER_BYTES {
                return Err(failed("the answer is too long; ask for less at a time"));
            }
            Ok((said, change, work))
        });
        let (said, change, work) = done.await?;
        let Some(change) = change else {
            return Ok(said);
        };
        let taken = view.update(cx, |view, cx| view.take_from_agent(work, change, cx));
        match taken.map_err(|_| not_open())? {
            Ok(()) => return Ok(said),
            Err(AgentRefused::Changed) => {}
            Err(why) => return Err(refused(why)),
        }
    }
    Err(refused(AgentRefused::Changed))
}

async fn find(project: PathBuf, cx: &mut AsyncApp) -> Option<OpenProject> {
    let open = cx.update(|cx| open_projects(cx));
    let folders: Vec<PathBuf> = open.iter().map(|o| o.dir.clone()).collect();
    let same = cx.background_spawn(async move {
        let asked = project.canonicalize().ok()?;
        let is_asked = |dir: &PathBuf| dir.canonicalize().is_ok_and(|dir| dir == asked);
        Some(folders.iter().map(is_asked).collect::<Vec<bool>>())
    });
    let same = same.await?;
    let found = open.into_iter().zip(same).filter(|(_, is_same)| *is_same);
    // A second window on one folder can only read it.
    found.map(|(open, _)| open).max_by_key(|open| open.is_ready)
}
