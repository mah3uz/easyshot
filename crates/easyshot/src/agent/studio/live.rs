use super::host::Host;
use super::{Failure, Output, failed, invalid};
use es_desktop::dbus::{Client, ClientError, Endpoint, JobOutcome};
use es_model::FormatKind;
use es_model::studio::EditDocument;
use es_project::{HeldBy, ProjectFile};
use es_protocol::agent::{AgentReply, ErrorCode, MAX_BATCH_BYTES, StudioAsk, StudioRoute};
use es_protocol::{AgentRoute, JobStatus};
use es_studio::ops::Editor;
use serde_json::Value;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(30);

pub(super) enum Locked {
    Here(Box<Editor>, ProjectFile),
    InWindow(Failure),
}

pub(super) struct Live {
    pub editor: Editor,
    pub undo: Value,
    pub redo: Value,
}

/// `None` also for an older or stopped daemon: the saved document is then the best there is.
pub(super) fn read(host: &Host, dir: &Path) -> Option<Live> {
    let holder = es_store::edit::named_holder(dir)?;
    if holder.by != HeldBy::Window {
        return None;
    }
    let mut said = ask(host, dir, StudioAsk::Read).ok()??;
    if said["version"] != FormatKind::Edit.version() {
        return None;
    }
    let document: EditDocument = serde_json::from_value(said["document"].take()).ok()?;
    Some(Live {
        editor: Editor::new(document).ok()?,
        undo: said["undo"].take(),
        redo: said["redo"].take(),
    })
}

pub(super) fn change(
    host: &Host,
    dir: &Path,
    what: StudioAsk,
    refusal: Failure,
) -> Result<Output, Failure> {
    if matches!(&what, StudioAsk::Apply(batch) if batch.len() > MAX_BATCH_BYTES) {
        return Err(invalid(
            "the operations are over 1 MiB, which is too much for a video that is open in a window",
        ));
    }
    ask(host, dir, what)?.map(Output::ok).ok_or(refusal)
}

/// `None` when no window took the question, so nothing was changed.
fn ask(host: &Host, dir: &Path, ask: StudioAsk) -> Result<Option<Value>, Failure> {
    let (Some(bus), Ok(project)) = (host.bus.clone(), dir.canonicalize()) else {
        return Ok(None);
    };
    let route = AgentRoute::Studio(StudioRoute { project, ask });
    let (said, answer) = mpsc::channel();
    // The command runs inside an executor, and a second one cannot run on its thread.
    std::thread::spawn(move || {
        let _ = said.send(futures::executor::block_on(send(&bus, &route)));
    });
    let outcome = match answer.recv_timeout(PATIENCE) {
        Ok(Ok(Some(outcome))) => outcome,
        Ok(Ok(None) | Err(ClientError::Rejected(_))) => return Ok(None),
        Ok(Err(e)) => return Err(unanswered(&e.to_string())),
        Err(_) => return Err(unanswered("it took too long")),
    };
    if outcome.status == JobStatus::Cancelled {
        return Err(super::host::cancelled());
    }
    let reply = AgentReply::from_json(&outcome.result)
        .map_err(|e| failed(format!("the answer of the window was not understood: {e}")))?;
    match reply.error {
        None => Ok(reply.studio),
        Some(e) if e.code == ErrorCode::NotFound => Ok(None),
        Some(e) => Err(Failure {
            code: e.code,
            message: e.message,
            hint: e.hint,
        }),
    }
}

fn unanswered(why: &str) -> Failure {
    Failure {
        code: ErrorCode::NoDaemon,
        message: format!(
            "easyshot did not answer ({why}). A change is made whole or not at all: read the \
             video again to see which"
        ),
        hint: None,
    }
}

async fn send(bus: &Endpoint, route: &AgentRoute) -> Result<Option<JobOutcome>, ClientError> {
    let Ok(client) = Client::connect_running(bus).await else {
        return Ok(None);
    };
    let args = route.args();
    let outcome = client.run(route.route_name(), &args, std::future::pending());
    outcome.await.map(Some)
}
