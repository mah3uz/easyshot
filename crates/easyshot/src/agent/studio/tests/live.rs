use super::*;
use crate::run_tests::{PrivateBus, serve};
use es_desktop::dbus::{Callbacks, Incoming, Service};
use es_protocol::agent::StudioAsk;
use es_protocol::{JobStatus, Route};
use std::sync::{Arc, mpsc};

pub(crate) fn run_in(paths: es_store::Paths, bus: Endpoint, verb: StudioVerb) -> (i32, Value) {
    let host = Host {
        config: Some(paths.config_file()),
        paths: Some(paths),
        bus: Some(bus),
        ..Host::user()
    };
    let call = StudioCall { verb, json: true };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = futures::executor::block_on(async { run_on(&host, &call, &mut out, &mut err) });
    (code, serde_json::from_slice(&out).unwrap())
}

impl Fixture {
    fn held(&self) -> EditLock {
        match EditLock::take(&self.dir, HeldBy::Window).unwrap() {
            LockAttempt::Taken(lock) => lock,
            LockAttempt::Held(_) => panic!("free"),
        }
    }

    fn ask_over(&self, bus: &PrivateBus, verb: StudioVerb) -> (i32, Value) {
        run_in(self.paths(), bus.endpoint(), verb)
    }

    fn adding(&self, names: &[&str]) -> StudioVerb {
        let ops: Vec<Value> = names.iter().map(|name| marker(name)).collect();
        StudioVerb::Apply {
            project: self.dir.clone(),
            ops: self.file("ops.json", &json!({"ops": ops, "base_rev": 4}).to_string()),
            dry_run: false,
            base_rev: None,
        }
    }

    fn is_refused(&self, (code, reply): (i32, Value)) {
        let message = reply["error"]["message"].as_str().unwrap();
        assert_eq!(code, 1);
        assert!(message.contains("held by the window since 2"), "{message}");
        assert!(reply["error"]["hint"].is_string());
        assert!(!self.saved());
    }
}

#[test]
fn an_edit_goes_whole_to_the_window_and_its_answer_comes_back() {
    let (f, bus) = (Fixture::new(), PrivateBus::start());
    let _lock = f.held();
    let answer = r#"{"schema":1,"ok":true,"kind":"studio","studio":{"rev":5,"dry_run":false}}"#;
    let server = serve(&bus, 1, JobStatus::Ok, answer);
    let (code, reply) = f.ask_over(&bus, f.adding(&["a", "b"]));
    assert_eq!((code, &reply["rev"]), (0, &json!(5)), "{reply}");
    assert!(reply.get("studio").is_none());
    let [Route::Agent(es_protocol::AgentRoute::Studio(asked))] = &server.finish()[..] else {
        panic!("one question");
    };
    assert_eq!(asked.project, f.dir.canonicalize().unwrap());
    let StudioAsk::Apply(batch) = &asked.ask else {
        panic!("{asked:?}");
    };
    let batch = Batch::from_json(batch).unwrap();
    assert_eq!((batch.ops.len(), batch.base_rev), (2, Some(4)));
    assert!(!f.saved(), "only the window writes");
}

#[test]
fn an_error_of_the_window_is_the_commands_error() {
    let (f, bus) = (Fixture::new(), PrivateBus::start());
    let _lock = f.held();
    let answer = r#"{"schema":1,"ok":false,"kind":"studio","error":{"code":"failed","message":"in a drag"}}"#;
    let server = serve(&bus, 1, JobStatus::Error, answer);
    let (code, reply) = f.ask_over(&bus, f.adding(&["a"]));
    server.finish();
    assert_eq!((code, &reply["error"]["message"]), (1, &json!("in a drag")));
}

#[test]
fn without_a_window_to_ask_the_edit_is_refused_as_before() {
    let (f, bus) = (Fixture::new(), PrivateBus::start());
    let _lock = f.held();
    f.is_refused(f.ask_over(&bus, f.adding(&["a"])));

    let none =
        r#"{"schema":1,"ok":false,"kind":"studio","error":{"code":"not_found","message":"no"}}"#;
    let server = serve(&bus, 1, JobStatus::Error, none);
    f.is_refused(f.ask_over(&bus, f.adding(&["a"])));
    server.finish();

    // A daemon that does not take the request answers as one that does not know it.
    let server = serve(&bus, 0, JobStatus::Ok, "");
    let unknown = StudioVerb::Undo {
        project: f.dir.clone(),
        steps: 0,
        base_rev: None,
    };
    f.is_refused(f.ask_over(&bus, unknown));
    server.finish();
}

#[test]
fn a_daemon_that_stops_half_way_is_told_apart_from_a_refusal() {
    let (f, bus) = (Fixture::new(), PrivateBus::start());
    let _lock = f.held();
    let endpoint = bus.endpoint();
    let (ready, is_ready) = mpsc::channel();
    let daemon = std::thread::spawn(move || {
        futures::executor::block_on(async {
            let callbacks = Callbacks {
                doctor: Arc::new(|| Box::pin(async { String::new() })),
                dump: Arc::new(|| Box::pin(async { String::new() })),
            };
            let service = Service::start(endpoint, callbacks).await.unwrap();
            ready.send(()).unwrap();
            let asked = service.incoming().recv().await.unwrap();
            assert!(matches!(asked, Incoming::Command { .. }));
        });
    });
    is_ready.recv().unwrap();
    let (code, reply) = f.ask_over(&bus, f.adding(&["a"]));
    daemon.join().unwrap();
    assert_eq!(
        (code, &reply["error"]["code"]),
        (3, &json!("no_daemon")),
        "{reply}"
    );
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(message.contains("whole or not at all"), "{message}");
    assert!(!f.saved());
}

#[test]
fn a_batch_over_the_limit_is_not_sent() {
    let (f, bus) = (Fixture::new(), PrivateBus::start());
    let _lock = f.held();
    let host = Host {
        bus: Some(bus.endpoint()),
        ..f.own_host()
    };
    let mut batch = Batch::from_json(&json!({"ops": [marker("a")]}).to_string()).unwrap();
    batch.label = Some("x".repeat(1 << 20));
    let refused = apply::apply(&host, &f.dir, &batch, false, || {})
        .err()
        .unwrap();
    assert!(
        refused.message.contains("over 1 MiB"),
        "{}",
        refused.message
    );
}
