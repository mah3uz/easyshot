use super::super::host::Host;
use super::super::transcript::LIMIT;
use super::super::values::{kept, shortest, threshold};
use super::*;
use es_model::studio::{
    SourceId, SourceTranscript, Ticks, Transcript, TranscriptSegment, TranscriptWord,
};
use es_project::{At, Keep, Worker};
use es_store::Paths;
use es_whisper::models::{self, Model};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(super) type Said<'a> = &'a [(&'a str, i64, i64)];
type Run = (Option<(f64, f64)>, f64, String);

fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

impl Fixture {
    pub(super) fn first_source(&self) -> SourceId {
        let project = es_project::open(&self.dir).unwrap();
        project.editor.document().sources[0].id
    }

    pub(super) fn lock(&self) -> EditLock {
        let LockAttempt::Taken(lock) = EditLock::take(&self.dir, HeldBy::Window).unwrap() else {
            panic!("the project is held");
        };
        lock
    }

    pub(super) fn say(&self, sources: &[(SourceId, Said)]) {
        let mut transcript = Transcript::default();
        for &(source, said) in sources {
            let words = said.iter().map(|&(text, start, end)| TranscriptWord {
                id: transcript.next_word.mint(),
                text: text.into(),
                heard: None,
                start: ms(start),
                end: ms(end),
                confidence: 0.5,
            });
            let words = words.collect();
            transcript.sources.push(SourceTranscript {
                source,
                duration: ms(2000),
                language: "en".into(),
                model: "test".into(),
                segments: vec![TranscriptSegment { words }],
            });
        }
        self.lock().write_transcript(&transcript).unwrap();
    }

    pub(super) fn said(&self, said: Said) {
        self.say(&[(self.first_source(), said)]);
    }

    pub(super) fn change(&self, change: impl FnOnce(&mut es_model::studio::EditDocument)) {
        let mut project = es_project::open(&self.dir).unwrap();
        project.file.lock(es_project::HeldBy::Window).unwrap();
        let mut document = project.editor.document().clone();
        change(&mut document);
        document.rev += 1;
        project.file.save(&document).unwrap();
    }

    pub(super) fn teller(&self, redact: bool, script: &str) -> Host {
        let config = self.root.path().join("config.toml");
        fs::write(
            &config,
            format!("[agent]\nenabled = true\nredact_secrets = {redact}\n"),
        )
        .unwrap();
        Host {
            bus: None,
            config: Some(config),
            paths: Some(Paths::rooted(self.root.path())),
            worker: Some(Worker {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), script.into()],
            }),
            stop: Arc::new(AtomicBool::new(false)),
            recognize: Box::new(|_, _| Ok(Default::default())),
        }
    }

    fn model(&self) {
        let path = models::path(&Paths::rooted(self.root.path()), Model::Fast);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = fs::File::create(path).unwrap();
        file.set_len(Model::Fast.size()).unwrap();
    }

    pub(super) fn ask(&self, host: &Host, args: &[&str]) -> (i32, Value, String) {
        let line = ["easyshot", "agent", "--json", "studio"];
        let cli = Cli::try_parse_from(line.iter().chain(args)).unwrap();
        let Some(crate::cli::Request::Studio(call)) = cli.request().ok() else {
            panic!("not a studio call: {args:?}");
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_on(host, &call, &mut out, &mut err);
        let out = serde_json::from_slice(&out).unwrap();
        (code, out, String::from_utf8(err).unwrap())
    }

    pub(super) fn words(&self, redact: bool, more: &[&str]) -> Value {
        let dir = self.dir.to_str().unwrap();
        let args = [&["transcript", dir], more].concat();
        let (code, reply, _) = self.ask(&self.teller(redact, ""), &args);
        assert_eq!(code, 0, "{reply}");
        reply
    }

    fn cut(&self, words: &str, more: &[&str]) -> (i32, Value) {
        let dir = self.dir.to_str().unwrap();
        let args = [&["cut-words", dir, "--words", words], more].concat();
        let (code, reply, _) = self.ask(&self.teller(false, ""), &args);
        (code, reply)
    }

    pub(super) fn texts(&self, redact: bool) -> Vec<String> {
        let reply = self.words(redact, &["--words"]);
        let runs = reply["runs"].as_array().unwrap().iter();
        let words = runs.flat_map(|r| r["words"].as_array().unwrap());
        words
            .map(|w| w["text"].as_str().unwrap().to_owned())
            .collect()
    }
}

fn runs(reply: &Value) -> Vec<Run> {
    let runs = reply["runs"].as_array().unwrap().iter();
    runs.map(|r| {
        let edited = r["start"].as_f64().zip(r["end"].as_f64());
        let text = r["text"].as_str().unwrap().to_owned();
        (edited, r["source_start"].as_f64().unwrap(), text)
    })
    .collect()
}

fn run(edited: (f64, f64), source: f64, text: &str) -> Run {
    (Some(edited), source, text.to_owned())
}

#[test]
fn the_words_are_told_in_the_time_of_the_edited_video() {
    let f = Fixture::new();
    let other = f.root.path().join("other.mkv");
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=30:d=1",
        ])
        .args(["-f", "lavfi", "-i", "sine=f=880:d=1", "-pix_fmt", "yuv420p"])
        .arg(&other)
        .status()
        .unwrap();
    assert!(made.success());
    let mut project = es_project::open(&f.dir).unwrap();
    project.file.lock(es_project::HeldBy::Window).unwrap();
    let go = &mut |_, _| ControlFlow::Continue(());
    es_project::append(&mut project, &other, Keep::Link, At::End, go).unwrap();
    project.file.save(project.editor.document()).unwrap();
    let second = project.editor.document().sources[1].id;
    drop(project);

    let said: Said = &[("one", 100, 300), ("two", 600, 800), ("three", 1200, 1400)];
    f.say(&[(f.first_source(), said), (second, &[("four", 500, 700)])]);
    f.change(|doc| {
        doc.sources[0].offsets.mic = ms(100);
        doc.clips[0].speed_percent = es_model::studio::Speed::from_percent(200).unwrap();
    });
    assert_eq!(
        runs(&f.words(false, &[])),
        [
            run((0.1, 0.75), 0.2, "one two three"),
            run((1.5, 1.7), 0.5, "four")
        ]
    );

    let (code, reply) = f.cut("w_2", &[]);
    assert_eq!(code, 0, "{reply}");
    let left = runs(&f.words(false, &[]));
    let texts: Vec<&str> = left.iter().map(|r| r.2.as_str()).collect();
    assert_eq!(texts, ["one", "three", "four"]);
    let all = f.words(false, &["--all"]);
    let cut = &runs(&all)[1];
    assert_eq!((cut.0, cut.2.as_str()), (None, "two"));
    assert_eq!(all["runs"][1]["cut"], true);

    let some = f.words(false, &["--from", "0.25", "--to", "0.7"]);
    let texts: Vec<String> = runs(&some).into_iter().map(|r| r.2).collect();
    assert_eq!(texts, ["three"]);
}

impl Fixture {
    fn said_at_length(&self) {
        let long = "x ".repeat(LIMIT / 2);
        let mut transcript = Transcript::default();
        let segments = (0..4).map(|i| TranscriptSegment {
            words: vec![TranscriptWord {
                id: transcript.next_word.mint(),
                text: long.clone(),
                heard: None,
                start: ms(i * 400),
                end: ms(i * 400 + 300),
                confidence: 1.0,
            }],
        });
        let segments = segments.collect();
        transcript.sources.push(SourceTranscript {
            source: self.first_source(),
            duration: ms(2000),
            language: "en".into(),
            model: "test".into(),
            segments,
        });
        self.lock().write_transcript(&transcript).unwrap();
    }
}

#[test]
fn an_answer_too_long_says_where_to_go_on() {
    let f = Fixture::new();
    f.said_at_length();
    let reply = f.words(false, &[]);
    assert_eq!(reply["runs"].as_array().unwrap().len(), 1);
    assert_eq!(reply["left_out"]["words"], 3);
    assert_eq!(reply["left_out"]["from"], 0.4);
}

#[test]
fn going_on_gets_past_a_long_part_that_was_cut_at_one_moment() {
    let f = Fixture::new();
    f.said_at_length();
    assert_eq!(f.cut("w_1-w_2", &[]).0, 0);
    let reply = f.words(false, &["--all"]);
    // The two that were cut have the time of the third.
    assert_eq!(reply["runs"].as_array().unwrap().len(), 3);
    assert_eq!(reply["left_out"]["words"], 1);
    let from = reply["left_out"]["from"].as_f64().unwrap();
    assert!(from > reply["runs"][2]["start"].as_f64().unwrap());
}

#[test]
fn cutting_words_is_one_step_and_a_dry_run_writes_nothing() {
    let f = Fixture::new();
    f.said(&[("one", 100, 300), ("two", 600, 800), ("three", 1400, 1600)]);
    let (code, reply) = f.cut("w_1,w_3", &["--dry-run"]);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["cut"], json!(["w_1", "w_3"]));
    assert!(!f.saved());

    let length = f.open().1["length"].clone();
    let (code, reply) = f.cut("w_1,w_3", &["--base-rev", "0"]);
    assert_eq!(code, 0, "{reply}");
    assert!(f.open().1["length"].as_f64() < length.as_f64());
    assert_ne!(f.cut("w_2", &["--base-rev", "0"]).0, 0);

    let (code, again) = f.cut("w_1", &[]);
    assert_eq!(
        (code, &again["already_cut"], &again["rev"]),
        (0, &json!(["w_1"]), &reply["rev"])
    );
    let (code, unknown) = f.cut("w_2-w_9", &[]);
    assert_ne!(code, 0);
    let message = unknown["error"]["message"].as_str().unwrap();
    assert!(message.contains("w_9"), "{message}");

    let (code, undone) = f.run(StudioVerb::Undo {
        project: f.dir.clone(),
        steps: 1,
        base_rev: None,
    });
    assert_eq!(code, 0, "{undone}");
    assert_eq!(f.open().1["length"], length);
}

#[test]
fn a_secret_that_was_said_is_hidden_unless_the_setting_is_off() {
    let f = Fixture::new();
    f.said(&[
        ("card", 100, 200),
        ("4539", 300, 400),
        ("1488", 500, 600),
        ("0343", 700, 800),
        ("6467", 900, 1000),
    ]);
    assert_eq!(
        f.texts(true),
        ["card", "[hidden]", "[hidden]", "[hidden]", "[hidden]"]
    );
    let hidden = f.words(true, &["--words"]);
    assert_eq!(hidden["runs"][0]["words"][1]["id"], "w_2");
    assert_eq!(hidden["runs"][0]["words"][1]["source_start"], 0.3);
    assert!(!hidden.to_string().contains("4539"));
    assert_eq!(f.texts(false)[1], "4539");
}

const HEARD: &str = r#"echo '{"reply":"done","transcript":{"language":"en","segments":[{"text":"","words":[{"text":"new","start":9000,"end":18000,"confidence":0.5}]}]}}'"#;

#[test]
fn words_corrected_by_hand_are_not_replaced_unasked() {
    let f = Fixture::new();
    f.model();
    f.said(&[("old", 100, 300)]);
    let mut transcript = es_project::transcript(&f.dir).unwrap().unwrap();
    transcript.sources[0].segments[0].words[0].correct("fixed".into());
    f.lock().write_transcript(&transcript).unwrap();

    let dir = f.dir.to_str().unwrap();
    let host = f.teller(false, HEARD);
    let (code, reply, _) = f.ask(&host, &["transcript", dir, "--build"]);
    assert_ne!(code, 0);
    assert!(
        reply["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("--replace")
    );
    assert_eq!(f.texts(false), ["fixed"]);

    let (code, reply, err) = f.ask(&host, &["transcript", dir, "--build", "--replace"]);
    assert_eq!(code, 0, "{reply}");
    assert!(err.contains("Transcribing"), "{err}");
    assert_eq!(f.texts(false), ["new"]);
}

#[test]
fn without_a_model_the_error_names_what_is_there() {
    let f = Fixture::new();
    let dir = f.dir.to_str().unwrap();
    let host = f.teller(false, HEARD);
    let (code, reply, _) = f.ask(&host, &["transcript", dir, "--build"]);
    assert_ne!(code, 0);
    assert_eq!(reply["error"]["code"], "not_found");
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(message.ends_with("models that are: none"), "{message}");
    let hint = reply["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("ggml-small-q5_1.bin"), "{hint}");

    f.model();
    let (_, reply, _) = f.ask(&host, &["transcript", dir, "--build", "--model", "best"]);
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(message.ends_with("models that are: fast"), "{message}");
}

#[test]
fn a_cancelled_build_keeps_the_old_words() {
    let f = Fixture::new();
    f.model();
    f.said(&[("old", 100, 300)]);
    let started = f.root.path().join("started");
    let host = f.teller(
        false,
        &format!("touch '{}'; exec sleep 30", started.display()),
    );
    let stop = host.stop.clone();
    let asked = Instant::now();
    let waiter = std::thread::spawn(move || {
        while !started.exists() && asked.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        stop.store(true, Ordering::Relaxed);
    });
    let dir = f.dir.to_str().unwrap();
    let (code, reply, _) = f.ask(&host, &["transcript", dir, "--build"]);
    waiter.join().unwrap();
    assert_eq!(reply["error"]["code"], "cancelled", "{code} {reply}");
    assert!(asked.elapsed() < Duration::from_secs(20));
    assert_eq!(f.texts(false), ["old"]);
}

impl Fixture {
    fn sounding(&self, quiet: &[Option<(u32, u32)>]) {
        let mut command = Command::new("ffmpeg");
        command.args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i"]);
        command.arg("testsrc2=s=320x180:r=30:d=4");
        for quiet in quiet {
            let tone = match quiet {
                Some((a, b)) => format!("aevalsrc='sin(880*PI*t)*(lt(t,{a})+gte(t,{b}))':d=4"),
                None => "sine=d=4".to_owned(),
            };
            command.args(["-f", "lavfi", "-i", &tone]);
        }
        for i in 0..=quiet.len() {
            command.args(["-map", &i.to_string()]);
        }
        command.args(["-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"]);
        let made = command.arg(self.dir.join("screen.mkv")).status().unwrap();
        assert!(made.success());
        let capture = RecordingCapture {
            fps: 30,
            audio_tracks: [AudioTrack::Mic, AudioTrack::System][..quiet.len()].to_vec(),
            ..RecordingCapture::default()
        };
        es_store::recording::write(&self.dir, &capture).unwrap();
    }

    fn trim(&self, verb: &str, more: &[&str]) -> (i32, Value) {
        let dir = self.dir.to_str().unwrap();
        let args = [&[verb, dir], more].concat();
        let (code, reply, _) = self.ask(&self.teller(false, ""), &args);
        (code, reply)
    }
}

#[test]
fn silence_is_cut_where_it_is_heard_in_one_step() {
    let f = Fixture::new();
    f.sounding(&[Some((1, 3))]);
    f.change(|doc| {
        doc.sources[0].offsets.mic = ms(200);
        doc.clips[0].speed_percent = es_model::studio::Speed::from_percent(200).unwrap();
    });
    let before = fs::read(f.dir.join("edit.json")).unwrap();
    let (code, dry) = f.trim("remove-silence", &["--dry-run"]);
    assert_eq!(code, 0, "{dry}");
    assert_eq!(fs::read(f.dir.join("edit.json")).unwrap(), before);
    // The tone stops at 1.2 and starts at 3.2 of the source; 0.12 stays at each side.
    let cut = &dry["cuts"][0];
    let near = |field: &str, to: f64| (cut[field].as_f64().unwrap() - to).abs() < 0.07;
    assert!(
        near("source_start", 1.32) && near("source_end", 3.08),
        "{dry}"
    );
    assert!(near("start", 0.66) && near("end", 1.54), "{dry}");
    assert_eq!(dry["cuts"].as_array().unwrap().len(), 1);
    assert_eq!(dry["length_before"], 2.0);

    let (code, stale) = f.trim("remove-silence", &["--base-rev", "0"]);
    assert_ne!(code, 0, "{stale}");
    let (code, done) = f.trim("remove-silence", &["--base-rev", "1"]);
    assert_eq!(code, 0, "{done}");
    assert_eq!(done["length_after"], dry["length_after"]);
    assert!(done["length_after"].as_f64().unwrap() < 1.2, "{done}");

    let (code, again) = f.trim("remove-silence", &[]);
    assert_eq!((code, &again["rev"]), (0, &done["rev"]), "{again}");
    assert_eq!(again["cuts"], json!([]));
    assert!(again["note"].is_string(), "{again}");

    let (code, undone) = f.run(StudioVerb::Undo {
        project: f.dir.clone(),
        steps: 1,
        base_rev: None,
    });
    assert_eq!(code, 0, "{undone}");
    assert_eq!(f.open().1["length"], 2.0);
}

#[test]
fn a_muted_track_does_not_break_a_silence() {
    let f = Fixture::new();
    f.sounding(&[Some((1, 3)), None]);
    let (code, both) = f.trim("remove-silence", &["--dry-run"]);
    assert_eq!((code, &both["cuts"]), (0, &json!([])), "{both}");
    assert!(!f.saved());
    f.change(|doc| doc.audio.tracks[1].mute = true);
    let (code, one) = f.trim("remove-silence", &["--dry-run"]);
    assert_eq!(code, 0, "{one}");
    assert_eq!(one["cuts"].as_array().unwrap().len(), 1, "{one}");

    f.change(|doc| doc.audio.tracks[0].mute = true);
    let (code, none) = f.trim("remove-silence", &[]);
    assert_ne!(code, 0, "{none}");
    let message = none["error"]["message"].as_str().unwrap();
    assert!(message.contains("no sound"), "{message}");
}

#[test]
fn a_video_without_sound_is_an_error_and_limits_are_kept() {
    let f = Fixture::new();
    f.sounding(&[]);
    let (code, none) = f.trim("remove-silence", &[]);
    assert_ne!(code, 0, "{none}");
    assert!(!f.saved());
    let dir = f.dir.to_str().unwrap();
    for bad in [["--threshold", "-5"], ["--min", "0"], ["--keep", "6"]] {
        let line = ["easyshot", "agent", "studio", "remove-silence", dir];
        let parsed = Cli::try_parse_from(line.iter().chain(&bad));
        assert!(parsed.is_err(), "{bad:?}");
    }
}

#[test]
fn silence_has_the_same_defaults_here_and_in_the_window() {
    let mut command = <Cli as clap::CommandFactory>::command();
    for name in ["agent", "studio", "remove-silence"] {
        command = command.find_subcommand(name).unwrap().clone();
    }
    let usual = |id: &str| {
        let arg = command.get_arguments().find(|a| a.get_id() == id).unwrap();
        arg.get_default_values()[0].to_str().unwrap().to_owned()
    };
    let here = es_studio::Silence {
        threshold_db: threshold(&usual("threshold")).unwrap(),
        min: shortest(&usual("min")).unwrap(),
        keep: kept(&usual("keep")).unwrap(),
    };
    assert_eq!(here, es_studio::Silence::default());
}

#[test]
fn fillers_are_cut_and_listed_and_a_list_replaces_them() {
    let f = Fixture::new();
    f.said(&[("Um,", 100, 300), ("you", 600, 800), ("know", 900, 1100)]);
    let (code, dry) = f.trim("remove-fillers", &["--dry-run"]);
    assert_eq!(code, 0, "{dry}");
    assert_eq!(dry["cuts"][0]["words"], json!(["w_1"]));
    assert_eq!(dry["cuts"][0]["text"], "Um,");
    assert!(!f.saved());

    let (code, done) = f.trim("remove-fillers", &["--list", "you know"]);
    assert_eq!(code, 0, "{done}");
    assert_eq!(done["cuts"][0]["words"], json!(["w_2", "w_3"]));
    assert_eq!(f.texts(false), ["Um,"]);

    let mut german = es_project::transcript(&f.dir).unwrap().unwrap();
    german.sources[0].language = "de".into();
    f.lock().write_transcript(&german).unwrap();
    let (code, kept) = f.trim("remove-fillers", &[]);
    assert_eq!((code, &kept["rev"]), (0, &done["rev"]), "{kept}");
    let how = kept["note"].as_str().unwrap();
    assert!(how.contains("--list"), "{how}");
}

#[test]
fn the_verbs_that_listen_say_when_there_are_pieces_they_do_not_hear() {
    let f = Fixture::new();
    f.said(&[("Um,", 100, 300), ("you", 600, 800)]);
    let ask = || {
        [
            f.words(false, &[]),
            f.trim("remove-fillers", &["--dry-run"]).1,
            f.trim("remove-silence", &["--dry-run"]).1,
        ]
    };
    for reply in ask() {
        assert_eq!(
            (&reply["ok"], &reply["not_heard"]),
            (&json!(true), &json!(null))
        );
    }
    fs::write(f.dir.join("song.ogg"), "x").unwrap();
    let add = json!({"op": "sound_add", "path": "song.ogg", "duration": 3, "at": 0});
    assert_eq!(f.apply(json!([add]), false, None).0, 0);
    for reply in ask() {
        let line = reply["not_heard"].as_str().unwrap();
        assert!(line.contains("sound pieces"), "{reply}");
    }
}
