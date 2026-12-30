use super::*;
use es_ocr::{OcrOptions, Recognized, Word};
use image::RgbaImage;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

pub(super) fn gpu() -> bool {
    let found = es_compose::Compositor::new();
    if let Err(why) = &found {
        eprintln!("skipped: no usable GPU: {why}");
    }
    found.is_ok()
}

fn x264() -> bool {
    let found = es_media::working_encoders().contains(&es_media::Encoder::X264);
    if !found {
        eprintln!("skipped: ffmpeg has no libx264");
    }
    found
}

pub(super) type Read = fn(&RgbaImage, &OcrOptions) -> Result<Recognized, es_ocr::Error>;

pub(super) fn nothing(_: &RgbaImage, _: &OcrOptions) -> Result<Recognized, es_ocr::Error> {
    Ok(Recognized::default())
}

fn a_token(image: &RgbaImage, _: &OcrOptions) -> Result<Recognized, es_ocr::Error> {
    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
    Ok(Recognized {
        words: vec![Word {
            text: "ghp_16C7e42F292c6912E7710c838347Ae178B4a".to_owned(),
            rect: es_geom::Rect::new(w * 0.2, h * 0.4, w * 0.8, h * 0.6),
            confidence: 95.0,
            line: 0,
        }],
        ..Recognized::default()
    })
}

fn no_tesseract(_: &RgbaImage, _: &OcrOptions) -> Result<Recognized, es_ocr::Error> {
    Err(es_ocr::Error::NotInstalled)
}

impl Fixture {
    fn colours() -> Fixture {
        let f = Fixture::new();
        let colour = |name| format!("color={name}:s=320x180:r=30:d=1");
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-y"])
            .args(["-f", "lavfi", "-i", &colour("red")])
            .args(["-f", "lavfi", "-i", &colour("lime")])
            .args(["-f", "lavfi", "-i", &colour("blue")])
            .args(["-f", "lavfi", "-i", "sine=d=3"])
            .args([
                "-filter_complex",
                "[0][1][2]concat=n=3",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(f.dir.join("screen.mkv"))
            .status()
            .unwrap();
        assert!(status.success());
        let cut = json!([{"op": "cut", "output_range": {"start": 1, "end": 2}}]);
        let (code, reply) = f.apply(cut, false, None);
        assert_eq!(code, 0, "{reply}");
        f
    }

    pub(super) fn host(&self, read: Read, redact: bool) -> Host {
        let config = self.root.path().join("config.toml");
        fs::write(
            &config,
            format!("[agent]\nenabled = true\nredact_secrets = {redact}\n"),
        )
        .unwrap();
        Host {
            bus: None,
            config: Some(config),
            paths: None,
            worker: None,
            stop: Arc::new(AtomicBool::new(false)),
            recognize: Box::new(read),
        }
    }

    fn on(&self, host: &Host, verb: StudioVerb) -> (i32, Value, String) {
        let edit = fs::read(self.dir.join("edit.json")).ok();
        let call = StudioCall { verb, json: true };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_on(host, &call, &mut out, &mut err);
        assert_eq!(fs::read(self.dir.join("edit.json")).ok(), edit);
        let out = String::from_utf8(out).unwrap();
        assert_eq!(out.lines().count(), 1, "{out}");
        let err = String::from_utf8(err).unwrap();
        (code, serde_json::from_str(&out).unwrap(), err)
    }

    pub(super) fn frame(&self, host: &Host, at: f64, out: &Path) -> (i32, Value) {
        let verb = StudioVerb::Frame {
            project: self.dir.clone(),
            at: Ticks::from_seconds(at).unwrap(),
            out: out.to_owned(),
            size: Size::P720,
        };
        let (code, reply, _) = self.on(host, verb);
        (code, reply)
    }

    fn export_to(&self, out: &str, format: Option<Format>) -> (PathBuf, StudioVerb) {
        let out = self.root.path().join(out);
        let verb = StudioVerb::Export {
            project: self.dir.clone(),
            out: out.clone(),
            format,
            size: Some(Size::P720),
            fps: Some(10),
            quality: Some(Quality::Small),
        };
        (out, verb)
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.root.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

pub(super) fn pixels(path: &Path) -> RgbaImage {
    image::open(path).unwrap().to_rgba8()
}

fn is(pixel: &image::Rgba<u8>, colour: usize) -> bool {
    (0..3).all(|c| {
        if c == colour {
            pixel[c] > 180
        } else {
            pixel[c] < 80
        }
    })
}

const RED: usize = 0;
const BLUE: usize = 2;

#[test]
fn a_frame_is_of_the_edited_video_and_never_replaces_a_file() {
    if !gpu() {
        return;
    }
    let f = Fixture::colours();
    let host = f.host(nothing, true);
    for (at, colour) in [(0.5, RED), (1.5, BLUE)] {
        let out = f.root.path().join(format!("{at}.png"));
        let (code, reply) = f.frame(&host, at, &out);
        assert_eq!(code, 0, "{reply}");
        assert_eq!(reply["height"], 720);
        assert_eq!(reply["redaction"], json!({"applied": true, "regions": 0}));
        let image = pixels(&out);
        let middle = image.get_pixel(image.width() / 2, image.height() / 2);
        assert!(is(middle, colour), "{at}s is {middle:?}");
    }

    let kept = f.file("kept.png", "mine");
    let (code, reply) = f.frame(&host, 0.5, &kept);
    assert_eq!(code, 4, "{reply}");
    assert_eq!(fs::read_to_string(&kept).unwrap(), "mine");

    let late = f.root.path().join("late.png");
    let (code, reply) = f.frame(&host, 2.0, &late);
    assert_eq!(code, 4, "{reply}");
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(message.contains("2s long"), "{message}");
    assert!(!late.exists());

    let lost = f.root.path().join("none/a.png");
    assert_eq!(f.frame(&host, 0.5, &lost).0, 4);
    fs::remove_file(f.dir.join("screen.mkv")).unwrap();
    let (code, reply) = f.frame(&host, 0.5, &late);
    assert_eq!((code, &reply["error"]["code"]), (5, &json!("not_found")));
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(message.contains("screen.mkv"), "{message}");
    assert!(!late.exists());
}

#[test]
fn secrets_are_hidden_unless_the_setting_is_off_and_the_reply_says_which() {
    if !gpu() {
        return;
    }
    let f = Fixture::new();
    let shot = |name: &str, read: Read, redact| {
        let out = f.root.path().join(name);
        let (code, reply) = f.frame(&f.host(read, redact), 1.0, &out);
        assert_eq!(code, 0, "{reply}");
        (pixels(&out), reply["redaction"].clone())
    };
    let (plain, told) = shot("off.png", a_token, false);
    assert_eq!(told, json!({"applied": false, "reason": "off"}));
    let (hidden, told) = shot("on.png", a_token, true);
    assert_eq!(told, json!({"applied": true, "regions": 1}));
    assert_ne!(hidden, plain);
    let (_, told) = shot("none.png", no_tesseract, true);
    assert_eq!(
        told,
        json!({"applied": false, "reason": "tesseract_missing"})
    );
}

#[test]
fn a_contact_sheet_spreads_frames_over_the_video_and_scrubs_each() {
    if !gpu() {
        return;
    }
    let f = Fixture::colours();
    let seen: &'static Mutex<u32> = Box::leak(Box::default());
    let mut host = f.host(nothing, true);
    host.recognize = Box::new(move |_, _| {
        *seen.lock().unwrap() += 1;
        Ok(Recognized::default())
    });
    let out = f.root.path().join("sheet.png");
    let verb = StudioVerb::ContactSheet {
        project: f.dir.clone(),
        out: out.clone(),
        count: 4,
        from: None,
        to: None,
    };
    let (code, reply, _) = f.on(&host, verb.clone());
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["times"], json!([0.0, 0.633, 1.3, 1.967]));
    assert_eq!(*seen.lock().unwrap(), 4);
    let sheet = pixels(&out);
    assert!(sheet.width() <= 1600, "{}", sheet.width());
    let (w, h) = (sheet.width(), sheet.height());
    for (x, y, colour) in [(1, 1, RED), (3, 1, RED), (1, 3, BLUE), (3, 3, BLUE)] {
        let pixel = sheet.get_pixel(w * x / 4, h * y / 4);
        assert!(is(pixel, colour), "{x},{y} is {pixel:?}");
    }
    let labelled = sheet
        .enumerate_pixels()
        .any(|(x, y, p)| x < w / 4 && y < h / 4 && p.0 == [255, 255, 255, 255]);
    assert!(labelled, "no time is written on the first frame");
    let before = fs::read(&out).unwrap();
    assert_eq!(f.on(&host, verb).0, 4);
    assert_eq!(fs::read(&out).unwrap(), before);
}

#[test]
fn chapters_are_told_in_video_time() {
    let f = Fixture::new();
    f.apply(json!([marker("Intro")]), false, None);
    let verb = StudioVerb::Chapters {
        project: f.dir.clone(),
    };
    let (code, reply, _) = f.on(&f.host(nothing, true), verb);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["text"], "0:00 Start");
    assert_eq!(reply["too_close"][0]["name"], "Intro");
    assert_eq!(reply["enough"], false);
}

#[test]
fn an_export_writes_the_edited_video_once_and_saves_no_option() {
    if !gpu() || !x264() {
        return;
    }
    let f = Fixture::colours();
    let host = f.host(nothing, true);
    let (out, verb) = f.export_to("video.mp4", None);
    let (code, reply, err) = f.on(&host, verb.clone());
    assert_eq!(code, 0, "{reply}");
    assert_eq!(
        (&reply["length"], &reply["format"], &reply["left_out"]),
        (&json!(2.0), &json!("mp4"), &json!([]))
    );
    assert_eq!(reply["bytes"], fs::metadata(&out).unwrap().len());
    assert!(reply["encoder"].is_string(), "{reply}");
    assert!(!err.is_empty() && err.lines().count() < 10, "{err}");
    let made = fs::read(&out).unwrap();
    assert_eq!(f.on(&host, verb).0, 4);
    assert_eq!(fs::read(&out).unwrap(), made);

    for (name, format) in [("a.gif", Some(Format::Mp4)), ("a.mov", None)] {
        let (out, verb) = f.export_to(name, format);
        let (code, reply, _) = f.on(&host, verb);
        assert_eq!(code, 4, "{reply}");
        assert!(!out.exists());
    }
}

#[test]
fn an_export_stopped_by_a_signal_leaves_nothing_behind() {
    if !gpu() || !x264() {
        return;
    }
    let f = Fixture::colours();
    let host = f.host(nothing, true);
    let before = f.files();
    let (_, verb) = f.export_to("video.mp4", None);
    let root = f.root.path().to_owned();
    let done = AtomicBool::new(false);
    let (code, reply) = std::thread::scope(|scope| {
        scope.spawn(|| {
            let part = |e: fs::DirEntry| e.file_name().to_string_lossy().ends_with(".part");
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                if fs::read_dir(&root).unwrap().flatten().any(part) {
                    signal_hook::low_level::raise(signal_hook::consts::SIGTERM).unwrap();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
        let (code, reply, _) = f.on(&host, verb);
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        (code, reply)
    });
    assert_eq!(reply["error"]["code"], "cancelled", "{reply}");
    assert_ne!(code, 0);
    assert_eq!(f.files(), before);
}

#[test]
fn no_usable_gpu_is_unsupported_with_a_hint() {
    let why = es_compose::ComposeError::NoAdapter("none".to_owned());
    let failure = film::drawing_failure("x".to_owned(), &why);
    assert_eq!(failure.code, ErrorCode::Unsupported);
    assert!(failure.hint.is_some());
}

#[test]
fn the_new_verbs_parse_with_their_defaults_and_limits() {
    let parse = |args: &str| {
        let line = format!("easyshot agent studio {args}");
        Cli::try_parse_from(line.split(' '))
    };
    assert!(parse("frame p --at 1.5 --out a.png --size 4k").is_ok());
    assert!(parse("contact-sheet p --out a.png --count 24").is_ok());
    assert!(parse("export p --out a.webm --format webm-vp9 --fps 60 --quality high").is_ok());
    for refused in [
        "frame p --at -1 --out a.png",
        "contact-sheet p --out a.png --count 1",
        "contact-sheet p --out a.png --count 25",
    ] {
        assert!(parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn an_agents_export_is_noted_in_its_project() {
    if !gpu() {
        return;
    }
    let f = Fixture::colours();
    let (out, verb) = f.export_to("noted.mp4", None);
    let (code, reply, _) = f.on(&f.host(nothing, true), verb);
    assert_eq!(code, 0, "{reply}");
    assert!(es_store::exports::made(&f.dir, &out));
}
