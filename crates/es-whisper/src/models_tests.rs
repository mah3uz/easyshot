use super::*;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::Instant;
use tempfile::TempDir;

const LOCAL: Rules = Rules {
    https_only: false,
    ..Rules::REAL
};
const SIZE: usize = 300_000;

struct Server {
    url: &'static str,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start(answer: impl Fn(&str, &mut TcpStream) + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let answer = Arc::new(answer);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (seen, answer) = (seen.clone(), answer.clone());
                std::thread::spawn(move || {
                    let mut stream = stream.unwrap();
                    let request: Vec<String> = BufReader::new(&stream)
                        .lines()
                        .map(Result::unwrap)
                        .take_while(|line| !line.is_empty())
                        .collect();
                    let request = request.join("\n").to_lowercase();
                    seen.lock().unwrap().push(request.clone());
                    answer(&request, &mut stream);
                });
            }
        });
        Self {
            url: url.leak(),
            requests,
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn content() -> Vec<u8> {
    (0..SIZE).map(|i| (i * i / 7) as u8).collect()
}

fn source(url: &'static str) -> Source {
    let sha256: String = Sha256::digest(content())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Source {
        file: "model.bin",
        size: SIZE as u64,
        sha256: sha256.leak(),
        url,
    }
}

fn folder() -> (TempDir, Paths) {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::rooted(root.path());
    (root, paths)
}

fn seed_part(paths: &Paths, bytes: &[u8]) {
    let mut part = Part::open(paths, "model.bin").unwrap().unwrap();
    part.append(bytes).unwrap();
}

fn files_in(paths: &Paths) -> usize {
    std::fs::read_dir(paths.speech_models_dir())
        .unwrap()
        .count()
}

fn send(stream: &mut TcpStream, head: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn send_whole(stream: &mut TcpStream) {
    send(
        stream,
        &format!("200 OK\r\nContent-Length: {SIZE}"),
        &content(),
    );
}

fn range_start(request: &str) -> Option<usize> {
    let (_, range) = request.split_once("range: bytes=")?;
    range.split('-').next()?.parse().ok()
}

fn send_from(stream: &mut TcpStream, from: usize) {
    let head = format!(
        "206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{SIZE}",
        SIZE - from,
        SIZE - 1
    );
    send(stream, &head, &content()[from..]);
}

fn run(paths: &Paths, source: Source) -> Result<(), Error> {
    download_of(paths, source, LOCAL, &Cancel::default(), |_, _| {})
}

fn assert_ready(paths: &Paths, source: &Source) {
    assert_eq!(state_of(paths, source).unwrap(), State::Ready);
    let found = std::fs::read(files::file(paths, source.file)).unwrap();
    assert!(found == content());
    assert_eq!(files_in(paths), 1);
}

#[test]
fn every_listed_model_comes_over_https_from_a_fixed_commit() {
    assert_eq!(Model::default(), Model::Standard);
    for model in Model::ALL {
        let Source {
            file, url, sha256, ..
        } = model.source();
        let rest = url
            .strip_prefix("https://huggingface.co/ggerganov/whisper.cpp/resolve/")
            .unwrap();
        let (commit, name) = rest.split_once('/').unwrap();
        assert!(commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(name, file);
        assert_eq!(sha256.len(), 64);
    }
}

#[test]
fn the_rules_of_the_real_list_refuse_plain_http() {
    let (_root, paths) = folder();
    let server = Server::start(|_, stream| send_whole(stream));
    let result = download_of(
        &paths,
        source(server.url),
        Rules::REAL,
        &Cancel::default(),
        |_, _| {},
    );
    assert!(matches!(result, Err(Error::Server(_))), "{result:?}");
    assert!(server.requests().is_empty());
}

#[test]
fn a_whole_download_is_ready_and_tells_the_server_nothing_about_the_user() {
    let (_root, paths) = folder();
    let server = Server::start(|_, stream| send_whole(stream));
    let source = source(server.url);
    assert_eq!(state_of(&paths, &source).unwrap(), State::Absent);

    let mut seen = Vec::new();
    download_of(&paths, source, LOCAL, &Cancel::default(), |done, all| {
        assert_eq!(all, SIZE as u64);
        seen.push(done);
    })
    .unwrap();
    assert_ready(&paths, &source);
    assert!(seen.is_sorted());
    assert_eq!((seen[0], seen[seen.len() - 1]), (0, SIZE as u64));

    run(&paths, source).unwrap();
    assert_ready(&paths, &source);
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "a ready model is not fetched again");
    let mut names: Vec<&str> = requests[0]
        .lines()
        .skip(1)
        .map(|line| line.split(':').next().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["accept", "accept-encoding", "host", "user-agent"]);
    assert!(!requests[0].contains("easyshot"));
}

#[test]
fn a_download_cut_in_the_middle_goes_on_from_there_through_a_redirect() {
    const CUT: usize = 100_000;
    let (_root, paths) = folder();
    let server = Server::start(|request, stream| {
        if !request.starts_with("get /signed") {
            send(
                stream,
                "302 Found\r\nLocation: /signed\r\nContent-Length: 0",
                b"",
            );
        } else if let Some(from) = range_start(request) {
            send_from(stream, from);
        } else {
            let head = format!("200 OK\r\nContent-Length: {SIZE}");
            send(stream, &head, &content()[..CUT]);
        }
    });
    let source = source(server.url);
    let cut = run(&paths, source);
    assert!(matches!(cut, Err(Error::Offline(_))), "{cut:?}");
    let bytes = CUT as u64;
    assert_eq!(state_of(&paths, &source).unwrap(), State::Partial { bytes });

    let mut first = None;
    download_of(&paths, source, LOCAL, &Cancel::default(), |done, _| {
        first.get_or_insert(done);
    })
    .unwrap();
    assert_eq!(first, Some(bytes));
    assert_ready(&paths, &source);
    assert_eq!(range_start(&server.requests()[3]), Some(CUT));
}

#[test]
fn a_server_that_can_not_continue_sends_it_all_again() {
    let whole: fn(&mut TcpStream) = send_whole;
    let elsewhere: fn(&mut TcpStream) = |stream| send_from(stream, 5);
    let refused: fn(&mut TcpStream) = |stream| {
        send(
            stream,
            "416 Range Not Satisfiable\r\nContent-Length: 0",
            b"",
        )
    };
    for answer_to_range in [whole, elsewhere, refused] {
        let (_root, paths) = folder();
        seed_part(&paths, &[7; 1000]);
        let server = Server::start(move |request, stream| match range_start(request) {
            Some(1000) => answer_to_range(stream),
            _ => send_whole(stream),
        });
        let source = source(server.url);
        run(&paths, source).unwrap();
        assert_ready(&paths, &source);
        assert_eq!(range_start(&server.requests()[0]), Some(1000));
    }
}

#[test]
fn a_part_that_is_whole_or_too_long_is_handled_without_trusting_it() {
    let (_root, paths) = folder();
    let server = Server::start(|_, stream| send_whole(stream));
    let source = source(server.url);
    seed_part(&paths, &content());
    run(&paths, source).unwrap();
    assert_ready(&paths, &source);
    assert!(server.requests().is_empty());

    delete_of(&paths, &source).unwrap();
    seed_part(&paths, &[7; SIZE + 1]);
    run(&paths, source).unwrap();
    assert_ready(&paths, &source);
    assert_eq!(range_start(&server.requests()[0]), None);
}

#[test]
fn a_wrong_file_leaves_nothing() {
    let changed: fn(&mut TcpStream) = |stream| {
        let mut body = content();
        body[SIZE / 2] ^= 1;
        send(stream, &format!("200 OK\r\nContent-Length: {SIZE}"), &body);
    };
    let endless: fn(&mut TcpStream) = |stream| send(stream, "200 OK", &content().repeat(4));
    for answer in [changed, endless] {
        let (_root, paths) = folder();
        let server = Server::start(move |_, stream| answer(stream));
        let source = source(server.url);
        let result = run(&paths, source);
        assert!(matches!(result, Err(Error::WrongHash)), "{result:?}");
        assert_eq!(files_in(&paths), 0);
        assert_eq!(state_of(&paths, &source).unwrap(), State::Absent);
    }
}

#[test]
fn an_answer_that_is_no_model_does_not_cost_the_part() {
    let missing: fn(&mut TcpStream) =
        |stream| send(stream, "404 Not Found\r\nContent-Length: 4", b"gone");
    let page: fn(&mut TcpStream) = |stream| send(stream, "200 OK\r\nContent-Length: 6", b"log in");
    for answer in [missing, page] {
        let (_root, paths) = folder();
        seed_part(&paths, &content()[..1000]);
        let server = Server::start(move |_, stream| answer(stream));
        let source = source(server.url);
        let result = run(&paths, source);
        assert!(
            matches!(result, Err(Error::Server(_) | Error::WrongHash)),
            "{result:?}"
        );
        let kept = State::Partial { bytes: 1000 };
        assert_eq!(state_of(&paths, &source).unwrap(), kept);
    }
    let (_root, paths) = folder();
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", closed.local_addr().unwrap()).leak();
    drop(closed);
    assert!(matches!(run(&paths, source(url)), Err(Error::Offline(_))));
}

fn stalling(
    silent: bool,
    closed: Sender<()>,
) -> impl Fn(&str, &mut TcpStream) + Send + Sync + 'static {
    let closed = Mutex::new(closed);
    move |_, stream| {
        if !silent {
            let head = format!("200 OK\r\nContent-Length: {SIZE}");
            send(stream, &head, &content()[..1000]);
        }
        let _ = std::io::copy(stream, &mut std::io::sink());
        let _ = closed.lock().unwrap().send(());
    }
}

#[test]
fn a_stalled_download_is_cancelled_within_a_second_and_keeps_its_part() {
    for (silent, kept) in [
        (false, State::Partial { bytes: 1000 }),
        (true, State::Absent),
    ] {
        let (_root, paths) = folder();
        let server = Server::start(stalling(silent, mpsc::channel().0));
        let source = source(server.url);
        let cancel = Cancel::default();
        let canceller = cancel.clone();
        let presser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            canceller.cancel();
            Instant::now()
        });
        let result = download_of(&paths, source, LOCAL, &cancel, |_, _| {});
        let pressed = presser.join().unwrap();
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert!(pressed.elapsed() < Duration::from_secs(1));
        assert_eq!(state_of(&paths, &source).unwrap(), kept);
        delete_of(&paths, &source).unwrap();
    }
}

#[test]
fn a_silent_line_is_given_up_and_closed() {
    let (_root, paths) = folder();
    let (closed, line_closed) = mpsc::channel();
    let server = Server::start(stalling(false, closed));
    let source = source(server.url);
    let rules = Rules {
        longest_silence: Duration::from_millis(300),
        ..LOCAL
    };
    let result = download_of(&paths, source, rules, &Cancel::default(), |_, _| {});
    assert!(matches!(result, Err(Error::Offline(_))), "{result:?}");
    line_closed.recv_timeout(Duration::from_secs(5)).unwrap();
    let kept = State::Partial { bytes: 1000 };
    assert_eq!(state_of(&paths, &source).unwrap(), kept);
}

#[test]
fn a_model_downloads_once_at_a_time_and_is_not_deleted_meanwhile() {
    let (_root, paths) = folder();
    let server = Server::start(stalling(false, mpsc::channel().0));
    let source = source(server.url);
    let cancel = Cancel::default();
    std::thread::scope(|scope| {
        let (started, wait) = mpsc::channel();
        let (first, paths) = (cancel.clone(), &paths);
        let running = scope.spawn(move || {
            download_of(paths, source, LOCAL, &first, |done, _| {
                let _ = started.send(done);
            })
        });
        while wait.recv_timeout(Duration::from_secs(5)).unwrap() == 0 {}
        assert!(matches!(run(paths, source), Err(Error::AlreadyDownloading)));
        assert!(matches!(
            delete_of(paths, &source),
            Err(Error::AlreadyDownloading)
        ));
        cancel.cancel();
        assert!(matches!(running.join().unwrap(), Err(Error::Cancelled)));
    });
    assert_eq!(server.requests().len(), 1);
    delete_of(&paths, &source).unwrap();
    assert_eq!(files_in(&paths), 0);
}

#[test]
fn a_model_that_does_not_fit_is_not_asked_for() {
    let (_root, paths) = folder();
    let server = Server::start(|_, stream| send_whole(stream));
    let source = Source {
        size: u64::MAX,
        ..source(server.url)
    };
    seed_part(&paths, &[7; 1000]);
    match run(&paths, source) {
        Err(Error::NoSpace { needed, free }) => {
            assert_eq!(needed, u64::MAX - 1000);
            assert!(free > 0 && free < needed);
        }
        other => panic!("{other:?}"),
    }
    assert!(server.requests().is_empty());
}

#[test]
fn delete_removes_the_model_and_its_part() {
    let (_root, paths) = folder();
    let source = source("http://127.0.0.1/");
    delete_of(&paths, &source).unwrap();
    seed_part(&paths, b"part");
    std::fs::write(files::file(&paths, source.file), content()).unwrap();
    assert_eq!(state_of(&paths, &source).unwrap(), State::Ready);
    delete_of(&paths, &source).unwrap();
    assert_eq!(files_in(&paths), 0);
    assert_eq!(state_of(&paths, &source).unwrap(), State::Absent);
}
