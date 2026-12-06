use std::io::{BufRead as _, BufReader, ErrorKind, Read as _, Write as _};
use std::net::Shutdown;
use std::os::fd::AsRawFd as _;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use gpui::{Application, QuitMode, WindowingModes};

use crate::linux::LinuxPlatform;

const SCENARIO_ENV: &str = "GPUI_LINUX_FATAL_ERROR_SCENARIO";
const MISSING_WAYLAND_DISPLAY: &str = "/gpui-test/wayland-display-does-not-exist";
const CHILD_DEADLINE: Duration = Duration::from_secs(10);
const GLOBALS: &[(&str, u32)] = &[
    ("wl_compositor", 6),
    ("wl_shm", 1),
    ("wl_seat", 5),
    ("xdg_wm_base", 6),
];

#[test]
fn a_fatal_protocol_error_ends_the_event_loop() {
    const NAME: &str = "a_fatal_protocol_error_ends_the_event_loop";
    if std::env::var(SCENARIO_ENV).as_deref() == Ok(NAME) {
        log::set_logger(&StderrLogger).expect("install the logger");
        log::set_max_level(log::LevelFilter::Error);
        let platform = Rc::new(LinuxPlatform::new(WindowingModes::all()));
        Application::with_platform(platform)
            .with_quit_mode(QuitMode::Explicit)
            .run(|_| {});
        return;
    }

    let (server, client) = UnixStream::pair().expect("socket pair");
    let client_fd = client.as_raw_fd();
    // SAFETY: `client_fd` is open for the whole call; clearing close-on-exec lets the child inherit
    // it as `WAYLAND_SOCKET`.
    assert_ne!(unsafe { libc::fcntl(client_fd, libc::F_SETFD, 0) }, -1);
    let module = module_path!()
        .split_once("::")
        .map_or(module_path!(), |(_, module)| module);
    let mut child = Command::new(std::env::current_exe().expect("current test executable"))
        .args(["--exact", &format!("{module}::{NAME}"), "--nocapture"])
        .env(SCENARIO_ENV, NAME)
        .env("WAYLAND_SOCKET", client_fd.to_string())
        .env("WAYLAND_DISPLAY", MISSING_WAYLAND_DISPLAY)
        .env_remove("DISPLAY")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run the scenario in a child process");
    drop(client);
    let server = thread::spawn(move || serve_then_fail(server));

    let mut stdout = child.stdout.take().expect("child stdout");
    let stdout = thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).ok();
        text
    });
    let stderr = BufReader::new(child.stderr.take().expect("child stderr"));
    let error_lines = Arc::new(Mutex::new((0usize, Vec::new())));
    let stderr = thread::spawn({
        let error_lines = error_lines.clone();
        move || {
            for line in stderr.lines().map_while(Result::ok) {
                let mut lines = error_lines.lock().expect("stderr lines");
                lines.0 += 1;
                if lines.1.len() < 10 {
                    lines.1.push(line);
                }
            }
        }
    });

    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll the child") {
            break Some(status);
        }
        if started.elapsed() > CHILD_DEADLINE {
            child.kill().ok();
            child.wait().ok();
            break None;
        }
        thread::sleep(Duration::from_millis(50));
    };
    server.join().expect("fake compositor");
    let stdout = stdout.join().expect("stdout reader");
    stderr.join().expect("stderr reader");
    let (count, first) = &*error_lines.lock().expect("stderr lines");
    let first = first.join("\n");
    let Some(status) = status else {
        panic!(
            "the app still ran {CHILD_DEADLINE:?} after its compositor sent a fatal protocol \
             error, and logged {count} lines:\n{first}"
        );
    };
    assert!(
        status.success() && stdout.contains("1 passed"),
        "scenario failed\nstdout:\n{stdout}\nstderr:\n{first}"
    );
    assert!(
        *count <= 10,
        "a fatal error logged {count} lines, starting:\n{first}"
    );
}

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Error
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}: {}", record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

/// Plays a compositor that answers the registry and every sync, then, once the client has gone
/// quiet after its start-up roundtrips, sends a fatal error and hangs up as a compositor does.
fn serve_then_fail(mut stream: UnixStream) {
    stream
        .set_read_timeout(Some(Duration::from_millis(50)))
        .expect("read timeout");
    let mut pending = Vec::new();
    let mut syncs = 0;
    let mut registry = None;
    let mut last_request = Instant::now();
    let mut buffer = [0u8; 4096];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => return,
            Ok(read) => {
                pending.extend_from_slice(&buffer[..read]);
                last_request = Instant::now();
            }
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
        while let Some((object, opcode, args, size)) = next_message(&pending) {
            if object == 1 {
                let new_id = u32::from_ne_bytes(args[..4].try_into().expect("new_id"));
                match opcode {
                    0 => {
                        send(&mut stream, new_id, 0, &uint(0));
                        send(&mut stream, 1, 1, &uint(new_id));
                        syncs += 1;
                    }
                    1 => {
                        registry = Some(new_id);
                        for (name, (interface, version)) in GLOBALS.iter().enumerate() {
                            let mut args = uint(name as u32 + 1);
                            args.extend(string(interface));
                            args.extend(uint(*version));
                            send(&mut stream, new_id, 0, &args);
                        }
                    }
                    _ => {}
                }
            }
            pending.drain(..size);
        }
        if let Some(registry) = registry
            && syncs >= 2
            && last_request.elapsed() > Duration::from_millis(300)
        {
            // An error on the display itself reaches the client as an I/O error; one on any other
            // object is a protocol error, as a compositor rejecting a request sends.
            let mut args = uint(registry);
            args.extend(uint(0));
            args.extend(string("the test compositor rejects this client"));
            send(&mut stream, 1, 0, &args);
            stream.shutdown(Shutdown::Both).ok();
            return;
        }
    }
}

fn next_message(bytes: &[u8]) -> Option<(u32, u16, &[u8], usize)> {
    let word = |at: usize| Some(u32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let object = word(0)?;
    let header = word(4)?;
    let size = (header >> 16) as usize;
    let args = bytes.get(8..size)?;
    Some((object, (header & 0xffff) as u16, args, size))
}

fn send(stream: &mut UnixStream, object: u32, opcode: u16, args: &[u8]) {
    let mut message = uint(object);
    message.extend(uint((((8 + args.len()) as u32) << 16) | u32::from(opcode)));
    message.extend_from_slice(args);
    stream.write_all(&message).ok();
}

fn uint(value: u32) -> Vec<u8> {
    value.to_ne_bytes().to_vec()
}

fn string(value: &str) -> Vec<u8> {
    let mut bytes = uint(value.len() as u32 + 1);
    bytes.extend_from_slice(value.as_bytes());
    bytes.push(0);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}
