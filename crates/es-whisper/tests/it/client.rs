use crate::request;
use es_whisper::Transcript;
use es_whisper::client::{Client, Error};
use es_whisper::engine::EngineError;
use std::path::Path;
use std::time::{Duration, Instant};

const DONE: &str = r#"echo '{"reply":"done","transcript":{"language":"en","segments":[]}}'"#;

fn start(script: &str) -> Client {
    let request = request(Path::new("/sound"), Path::new("/model"));
    Client::start(Path::new("/bin/sh"), &["-c", script], &request).unwrap()
}

fn outcome(script: &str) -> Result<Transcript, Error> {
    let began = Instant::now();
    let result = start(script).wait(|_| {});
    assert!(began.elapsed() < Duration::from_secs(20), "{script}");
    result
}

fn is_running(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.contains(") Z "))
}

fn ends(pid: &str) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while is_running(pid) {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// A worker that says its own process id and that of a child of its own as progress, then stays.
struct Stubborn {
    client: Client,
    pids: Vec<String>,
    _dir: tempfile::TempDir,
}

fn stubborn() -> Stubborn {
    let dir = tempfile::tempdir().unwrap();
    let pids = dir.path().join("pids");
    let client = start(&format!(
        "trap '' TERM INT HUP; sleep 600 & echo $$ $! > {0}.new; mv {0}.new {0}; wait",
        pids.display()
    ));
    let deadline = Instant::now() + Duration::from_secs(10);
    let text = loop {
        match std::fs::read_to_string(&pids) {
            Ok(text) => break text,
            Err(e) => assert!(Instant::now() < deadline, "{e}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let pids: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
    assert!(pids.len() == 2 && pids.iter().all(|p| is_running(p)));
    Stubborn {
        client,
        pids,
        _dir: dir,
    }
}

#[test]
fn progress_arrives_in_order_before_the_result() {
    let script = format!(
        r#"read -r request; case "$request" in *'"sound":"/sound"'*) ;; *) exit 9;; esac
        for p in 0 40 250; do echo "{{\"reply\":\"progress\",\"percent\":$p}}"; done; {DONE}"#
    );
    let mut seen = Vec::new();
    let transcript = start(&script).wait(|p| seen.push(p)).unwrap();
    assert_eq!(seen, [0, 40, 100]);
    assert_eq!(
        (transcript.language.as_str(), transcript.segments.len()),
        ("en", 0)
    );
}

#[test]
fn a_result_is_enough_even_when_the_worker_does_not_end() {
    assert!(outcome(&format!("{DONE}; sleep 600")).is_ok());
}

#[test]
fn a_crash_says_how_and_with_what_last_words() {
    for script in ["echo oops >&2; kill -SEGV $$", "echo oops >&2; exit 101"] {
        match outcome(script) {
            Err(Error::Crashed { stderr, .. }) => assert_eq!(stderr, "oops"),
            other => panic!("{script}: {other:?}"),
        }
    }
    let cut_short = r#"printf '{"reply":"done","transc'; kill -SEGV $$"#;
    assert!(matches!(outcome(cut_short), Err(Error::Crashed { .. })));
}

#[test]
fn running_out_of_memory_is_told_apart_from_a_crash() {
    for script in [
        "kill -KILL $$",
        "echo 'memory allocation of 99 bytes failed' >&2; kill -ABRT $$",
        "echo \"  what():  std::bad_alloc\" >&2; kill -ABRT $$",
    ] {
        let result = outcome(script);
        assert!(
            matches!(result, Err(Error::OutOfMemory)),
            "{script}: {result:?}"
        );
    }
}

#[test]
fn nonsense_is_an_error_and_never_a_wait() {
    for script in [
        "echo hello; sleep 600",
        r#"echo '{"reply":"done"}'; sleep 600"#,
        r#"echo '{"reply":"progress","percent":-1}'; sleep 600"#,
        "exit 0",
        "exec >&-; sleep 600",
        "head -c 70000000 /dev/zero; sleep 600",
    ] {
        let result = outcome(script);
        assert!(
            matches!(result, Err(Error::Nonsense(_))),
            "{script}: {result:?}"
        );
    }
}

#[test]
fn a_crash_is_seen_though_something_else_holds_the_output_open() {
    let result = outcome("setsid sleep 15 & exit 3");
    assert!(matches!(result, Err(Error::Crashed { .. })), "{result:?}");
}

#[test]
fn the_worker_s_own_error_reaches_the_caller() {
    let result = outcome(
        r#"echo '{"reply":"failed","error":{"kind":"language","detail":"xx"}}'; sleep 600"#,
    );
    assert!(
        matches!(&result, Err(Error::Engine(EngineError::Language(code))) if code == "xx"),
        "{result:?}"
    );
}

#[test]
fn a_program_that_is_not_there_does_not_start() {
    let request = request(Path::new("/sound"), Path::new("/model"));
    let started = Client::start(Path::new("/nonexistent/worker"), &[""; 0], &request);
    assert!(matches!(started, Err(Error::Start(_))));
}

#[test]
fn a_request_nobody_reads_holds_nothing_up() {
    let mut request = request(Path::new("/sound"), Path::new("/model"));
    request.options.words = vec!["x".repeat(1 << 20)];
    let client = Client::start(Path::new("/bin/sh"), &["-c", DONE], &request).unwrap();
    assert!(client.wait(|_| {}).is_ok());
}

#[test]
fn cancelling_ends_the_worker_and_what_it_started() {
    let Stubborn { client, pids, _dir } = stubborn();
    let canceller = client.canceller();
    let waiting = std::thread::spawn(move || client.wait(|_| {}));
    std::thread::sleep(Duration::from_millis(50));
    canceller.cancel();
    assert!(matches!(waiting.join().unwrap(), Err(Error::Cancelled)));
    assert!(pids.iter().all(|p| ends(p)));
    canceller.cancel();
}

#[test]
fn dropping_the_client_ends_the_worker_and_what_it_started() {
    let Stubborn { client, pids, _dir } = stubborn();
    drop(client);
    assert!(pids.iter().all(|p| ends(p)));
}

#[test]
fn the_worker_can_not_reach_the_display_or_the_session_bus() {
    // Set for the shell that stands in for the app, since a test must not change its own process's variables.
    let names = "DISPLAY|WAYLAND_DISPLAY|WAYLAND_SOCKET|DBUS_SESSION_BUS_ADDRESS|XDG_RUNTIME_DIR";
    let script = format!("if env | grep -qE '^({names})='; then exit 7; fi; {DONE}");
    if std::env::var_os("ES_WHISPER_TEST_SESSION").is_some() {
        outcome(&script).unwrap();
        return;
    }
    let mut again = std::process::Command::new(std::env::current_exe().unwrap());
    again
        .args([
            "--exact",
            "client::the_worker_can_not_reach_the_display_or_the_session_bus",
        ])
        .env("ES_WHISPER_TEST_SESSION", "1");
    for name in names.split('|') {
        again.env(name, "/nonexistent");
    }
    assert!(again.output().unwrap().status.success());
}
