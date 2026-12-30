use super::*;
use crate::agent::{StudioVerb, run_in};
use crate::daemon::agent::gate::tests::{GateRig, ME, sources};
use crate::run_tests::PrivateBus;
use es_desktop::dbus::{Callbacks, Incoming, Service};
use es_model::AgentCfg;
use es_protocol::agent::{StudioAsk, StudioRoute};
use es_protocol::{AgentRoute, JobStatus};
use es_studio_ui::window::AGENT_LINE;
use serde_json::{Value, json};
use std::time::Duration;

struct Desk {
    rig: Rig,
    gate: GateRig,
    view: Entity<StudioWindow>,
    project: PathBuf,
}

impl Desk {
    fn new(cx: &mut TestAppContext) -> Desk {
        let on = AgentCfg {
            enabled: true,
            ..AgentCfg::default()
        };
        Desk::with(on, cx)
    }

    fn with(access: AgentCfg, cx: &mut TestAppContext) -> Desk {
        let rig = start(cx);
        let view = studio(&video(&rig, "clip.mp4"), &rig, cx);
        Desk {
            project: project_of(&view, &rig, cx),
            gate: GateRig::new(access, cx),
            rig,
            view,
        }
    }

    fn ask_as(
        &self,
        uid: u32,
        project: &Path,
        ask: StudioAsk,
        cx: &mut TestAppContext,
    ) -> (JobStatus, Value) {
        let route = AgentRoute::Studio(StudioRoute {
            project: project.to_path_buf(),
            ask,
        });
        let sources = sources().sources;
        self.gate.ask(&sources, route, Origin::DBus, Some(uid), cx)
    }

    fn ask(&self, ask: StudioAsk, cx: &mut TestAppContext) -> std::result::Result<Value, String> {
        let (status, reply) = self.ask_as(ME, &self.project, ask, cx);
        match status {
            JobStatus::Ok => Ok(reply["studio"].clone()),
            _ => Err(reply["error"]["message"].as_str().unwrap().to_owned()),
        }
    }

    fn apply(&self, batch: &Value, cx: &mut TestAppContext) -> std::result::Result<Value, String> {
        self.ask(StudioAsk::Apply(batch.to_string()), cx)
    }

    fn undo(&self, steps: u32, cx: &mut TestAppContext) -> std::result::Result<Value, String> {
        let base_rev = None;
        self.ask(StudioAsk::Undo { steps, base_rev }, cx)
    }

    fn redo(&self, steps: u32, cx: &mut TestAppContext) -> std::result::Result<Value, String> {
        let base_rev = None;
        self.ask(StudioAsk::Redo { steps, base_rev }, cx)
    }

    fn rev(&self, cx: &mut TestAppContext) -> u64 {
        self.document(cx).rev
    }

    fn document(&self, cx: &mut TestAppContext) -> Arc<es_model::studio::EditDocument> {
        cx.update(|cx| {
            let session = self.view.read(cx).session().read(cx);
            session.document().unwrap().clone()
        })
    }

    fn names(&self, cx: &mut TestAppContext) -> Vec<String> {
        let document = self.document(cx);
        document.markers.iter().map(|m| m.name.clone()).collect()
    }

    fn end(self, cx: &mut TestAppContext) {
        drop(self.view);
        assert!(quit(&self.rig, cx));
    }
}

fn marker(name: &str) -> Value {
    json!({"op": "marker_add", "time": {"source": "src_1", "at": 1}, "name": name})
}

#[gpui::test]
fn a_batch_is_one_step_of_the_open_window_and_is_saved(cx: &mut TestAppContext) {
    let desk = Desk::new(cx);
    let link = desk.rig.dir.path().join("link.easyshot");
    std::os::unix::fs::symlink(&desk.project, &link).unwrap();
    let batch = json!({"ops": [marker("a"), marker("b")], "label": "Two"}).to_string();
    let (status, reply) = desk.ask_as(ME, &link, StudioAsk::Apply(batch), cx);
    assert_eq!(status, JobStatus::Ok, "{reply}");
    assert_eq!(reply["studio"]["dry_run"], false);
    assert_eq!(reply["studio"]["rev"], json!(desk.rev(cx)));
    assert_eq!(desk.names(cx), ["a", "b"]);
    assert_eq!(
        desk.gate.log(cx),
        [("agent/studio-apply".into(), "ok".into())]
    );
    cx.executor()
        .advance_clock(es_studio_ui::AUTOSAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    assert_eq!(markers(&desk.project), 2);

    assert!(cx.update(|cx| desk.view.read(cx).says_agent_changed(cx)));
    cx.executor().advance_clock(AGENT_LINE);
    cx.run_until_parked();
    assert!(!cx.update(|cx| desk.view.read(cx).says_agent_changed(cx)));
    cx.update(|cx| {
        let session = desk.view.read(cx).session().clone();
        session.update(cx, |s, cx| s.undo(cx));
    });
    assert!(desk.names(cx).is_empty(), "one undo takes both away");
    desk.end(cx);
}

#[gpui::test]
fn what_an_edit_is_checked_for_holds_in_the_window_too(cx: &mut TestAppContext) {
    let desk = Desk::new(cx);
    let before = desk.document(cx);
    std::fs::write(desk.rig.dir.path().join("out.png"), "x").unwrap();
    let watermark = |path: &str| json!({"op": "watermark_set", "image": path});
    let refused = |batch: &Value, words: &str, cx: &mut TestAppContext| {
        let why = desk.apply(batch, cx).unwrap_err();
        assert!(why.contains(words), "{why}");
    };
    let stale = json!({"ops": [marker("a")], "base_rev": before.rev + 1});
    refused(&stale, "rev", cx);
    let half = json!({"ops": [marker("a"), watermark("gone.png")]});
    refused(&half, "ops[1].image", cx);
    std::os::unix::fs::symlink(
        desk.rig.dir.path().join("out.png"),
        desk.project.join("link.png"),
    )
    .unwrap();
    refused(&json!({"ops": [watermark("link.png")]}), "leads out of", cx);
    let half = json!({"ops": [marker("a"), {"op": "marker_remove", "id": "mrk_99"}]});
    assert!(desk.apply(&half, cx).is_err());
    assert!(desk.apply(&json!({"cmd": "x"}), cx).is_err());
    assert!(Arc::ptr_eq(&before, &desk.document(cx)), "nothing changed");
    desk.end(cx);
}

#[gpui::test]
fn an_agent_undoes_only_its_own_last_steps(cx: &mut TestAppContext) {
    let desk = Desk::new(cx);
    edit(&desk.view, cx);
    let why = desk.undo(1, cx).unwrap_err();
    assert!(why.contains("changed since"), "the user's step: {why}");

    for name in ["a", "b"] {
        desk.apply(&json!({"ops": [marker(name)], "label": name}), cx)
            .unwrap();
    }
    let said = desk.undo(1, cx).unwrap();
    assert_eq!(
        (&said["undone"], &said["undo_left"], &said["redo_left"]),
        (&json!(["b"]), &json!(1), &json!(1))
    );
    assert_eq!(desk.redo(1, cx).unwrap()["redone"], json!(["b"]));
    assert!(desk.undo(3, cx).unwrap_err().contains("is 2, not 3"));
    assert_eq!(desk.undo(2, cx).unwrap()["undone"], json!(["b", "a"]));
    assert_eq!(desk.names(cx), ["kept"], "the user's own stays");
    desk.redo(2, cx).unwrap();

    edit(&desk.view, cx);
    let why = desk.undo(1, cx).unwrap_err();
    assert!(why.contains("changed since"), "{why}");
    cx.update(|cx| {
        let session = desk.view.read(cx).session().clone();
        session.update(cx, |s, cx| s.undo(cx));
    });
    let why = desk.undo(1, cx).unwrap_err();
    assert!(why.contains("changed since"), "an undone edit too: {why}");
    assert_eq!(desk.names(cx), ["kept", "a", "b"]);
    desk.end(cx);
}

#[gpui::test]
fn another_user_and_another_folder_change_nothing(cx: &mut TestAppContext) {
    let desk = Desk::new(cx);
    let batch = || StudioAsk::Apply(json!({"ops": [marker("a")]}).to_string());
    let (_, reply) = desk.ask_as(ME + 1, &desk.project, batch(), cx);
    assert_eq!(reply["error"]["code"], "access_denied");
    let elsewhere = desk.rig.dir.path().to_path_buf();
    for folder in [elsewhere.clone(), elsewhere.join("gone.easyshot")] {
        let (_, reply) = desk.ask_as(ME, &folder, batch(), cx);
        assert_eq!(reply["error"]["code"], "not_found");
    }
    assert!(desk.names(cx).is_empty());
    desk.end(cx);
}

#[gpui::test]
fn an_open_video_is_neither_read_nor_edited_while_agent_access_is_off(cx: &mut TestAppContext) {
    let desk = Desk::with(AgentCfg::default(), cx);
    let before = desk.rev(cx);
    let batch = json!({"ops": [marker("a")]}).to_string();
    for ask in [StudioAsk::Read, StudioAsk::Apply(batch)] {
        let (_, reply) = desk.ask_as(ME, &desk.project, ask, cx);
        assert_eq!(reply["error"]["code"], json!("access_off"), "{reply}");
    }
    assert_eq!(desk.rev(cx), before);
}

#[gpui::test]
fn the_command_line_reads_and_edits_what_the_window_shows(cx: &mut TestAppContext) {
    let desk = Desk::new(cx);
    edit(&desk.view, cx);
    let bus = PrivateBus::start();
    let (to_daemon, asked) = async_channel::unbounded();
    let (to_bus, answers) = async_channel::unbounded::<(u64, JobStatus, String)>();
    let endpoint = bus.endpoint();
    let (ready, is_ready) = std::sync::mpsc::channel();
    let service = std::thread::spawn(move || {
        futures::executor::block_on(async {
            let callbacks = Callbacks {
                doctor: Arc::new(|| Box::pin(async { String::new() })),
                dump: Arc::new(|| Box::pin(async { String::new() })),
            };
            let service = Service::start(endpoint, callbacks).await.unwrap();
            ready.send(()).unwrap();
            let incoming = service.incoming();
            while let Ok(Incoming::Command { job, route, .. }) = incoming.recv().await {
                to_daemon.send((job, route)).await.unwrap();
                let Ok((job, status, said)) = answers.recv().await else {
                    return;
                };
                service.finish(job, status, &said).await.unwrap();
            }
        });
    });
    is_ready.recv().unwrap();

    let run = |verb: StudioVerb, cx: &mut TestAppContext| {
        let (paths, endpoint) = (desk.rig.paths.clone(), bus.endpoint());
        let command = std::thread::spawn(move || run_in(paths, endpoint, verb));
        while !command.is_finished() {
            cx.run_until_parked();
            if let Ok((job, Route::Agent(route))) = asked.try_recv() {
                let sources = sources().sources;
                let (status, said) = desk.gate.ask(&sources, route, Origin::DBus, Some(ME), cx);
                let _ = to_bus.try_send((job, status, said.to_string()));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        command.join().unwrap()
    };
    let config = desk.rig.paths.config_file();
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(config, "[agent]\nenabled = true\n").unwrap();
    let ops = desk.rig.dir.path().join("ops.json");
    std::fs::write(&ops, json!({"ops": [marker("a")]}).to_string()).unwrap();
    let project = desk.project.clone();
    let apply = |dry_run, base_rev| StudioVerb::Apply {
        project: project.clone(),
        ops: ops.clone(),
        dry_run,
        base_rev,
    };

    let live = desk.rev(cx);
    assert!(
        es_store::edit::read(&desk.project)
            .unwrap()
            .is_none_or(|f| f.document.rev < live)
    );
    let (code, tried) = run(apply(true, Some(live)), cx);
    assert_eq!((code, &tried["rev"]), (0, &json!(live + 1)), "{tried}");
    assert_eq!(desk.names(cx), ["kept"], "a dry run changes nothing");
    let (code, done) = run(apply(false, Some(live)), cx);
    assert_eq!((code, &done["rev"]), (0, &json!(live + 1)), "{done}");
    assert_eq!(desk.names(cx), ["kept", "a"]);
    let history = || StudioVerb::History {
        project: project.clone(),
    };
    let (_, said) = run(history(), cx);
    assert_eq!(said["undo"].as_array().unwrap().len(), 1, "{said}");
    let undo = StudioVerb::Undo {
        project: project.clone(),
        steps: 1,
        base_rev: None,
    };
    let (code, said) = run(undo, cx);
    assert_eq!((code, &said["undo_left"]), (0, &json!(0)), "{said}");
    assert_eq!(desk.names(cx), ["kept"]);

    to_bus.close();
    let (code, said) = run(history(), cx);
    assert_eq!(code, 0, "read from the disk when the daemon stops: {said}");
    service.join().unwrap();
    desk.end(cx);
}
