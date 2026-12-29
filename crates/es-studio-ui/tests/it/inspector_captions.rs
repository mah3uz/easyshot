use crate::inspector::{last_step, undo_steps};
use crate::inspector_captions_looks::select_a_clip_and_an_image;
use crate::recording::Recording;
use crate::sources::{beside, ffmpeg, picture};
use crate::studio::{Studio, gpu};
use crate::timeline_images::shows;
use es_engine::player::Seek;
use es_geom::Rgba;
use es_model::studio::{CaptionPosition, CaptionStyle, Captions, SourceId, Ticks, Transcript};
use es_project::{Heard, Options, Worker};
use es_studio::ops::Trim;
use es_studio_ui::inspector::{Asked, Knob, Now, Speech, Subtitles, Tab};
use es_studio_ui::playback::Playback;
use es_studio_ui::timeline::Spot;
use es_ui::tokens::ThemeMode;
use es_whisper::models::{self, Model, State};
use gpui::Task;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub type Said<'a> = &'a [(&'a str, i64, i64)];
pub const HELLO: Said<'static> = &[("Hello", 100, 600), ("there.", 650, 1900)];

type Refusal = fn() -> models::Error;

/// Its models are empty files, and a shell script takes the place of whisper.cpp.
pub struct Fake {
    dir: PathBuf,
    pub is_able: AtomicBool,
    holds_download: AtomicBool,
    refusal: Mutex<Option<Refusal>>,
    script: Mutex<String>,
    pub asked: Mutex<Vec<(SourceId, Asked)>>,
}

impl Fake {
    pub fn new(recording: &Recording, there: &[Model], said: Said) -> Arc<Fake> {
        let fake = Fake {
            dir: beside(recording, "models"),
            is_able: true.into(),
            holds_download: false.into(),
            refusal: Mutex::default(),
            script: Mutex::default(),
            asked: Mutex::default(),
        };
        fs::create_dir(&fake.dir).unwrap();
        for model in there {
            fs::write(fake.file(*model), "").unwrap();
        }
        fake.says(said);
        Arc::new(fake)
    }

    fn file(&self, model: Model) -> PathBuf {
        self.dir.join(format!("{model:?}.bin"))
    }

    fn part(&self, model: Model) -> PathBuf {
        self.dir.join(format!("{model:?}.part"))
    }

    fn hold(&self) -> PathBuf {
        self.dir.join("hold")
    }

    pub fn hold_download(&self, holds: bool) {
        self.holds_download.store(holds, Ordering::Relaxed);
    }

    pub fn hold_hearing(&self, holds: bool) {
        match holds {
            true => fs::write(self.hold(), "").unwrap(),
            false => fs::remove_file(self.hold()).unwrap(),
        }
    }

    pub fn refuse(&self, refusal: Option<Refusal>) {
        *self.refusal.lock().unwrap() = refusal;
    }

    pub fn runs(&self, script: &str) {
        *self.script.lock().unwrap() = script.to_owned();
    }

    pub fn says(&self, said: Said) {
        let words = said.iter().map(|(text, start, end)| {
            let (start, end) = (start * 90, end * 90);
            format!(r#"{{"text":"{text}","start":{start},"end":{end},"confidence":0.9}}"#)
        });
        let words = words.collect::<Vec<_>>().join(",");
        let hold = self.hold();
        self.runs(&format!(
            r#"echo '{{"reply":"progress","percent":40}}'
            while [ -e '{}' ]; do sleep 0.02; done
            echo '{{"reply":"done","transcript":{{"language":"en","segments":[{{"text":"","words":[{words}]}}]}}}}'"#,
            hold.display()
        ));
    }
}

impl Speech for Fake {
    fn can_listen(&self) -> bool {
        self.is_able.load(Ordering::Relaxed)
    }

    fn state(&self, model: Model) -> State {
        if self.file(model).exists() {
            State::Ready
        } else if self.part(model).exists() {
            let bytes = model.size() / 2;
            State::Partial { bytes }
        } else {
            State::Absent
        }
    }

    fn is_whole(&self, _: Model) -> bool {
        false
    }

    fn forget(&self, model: Model) {
        let _ = fs::remove_file(self.file(model));
        let _ = fs::remove_file(self.part(model));
    }

    fn download(
        &self,
        model: Model,
        cancel: &models::Cancel,
        tell: &mut dyn FnMut(u64, u64),
    ) -> Result<(), models::Error> {
        fs::write(self.part(model), "").unwrap();
        tell(model.size() / 2, model.size());
        while self.holds_download.load(Ordering::Relaxed) {
            if cancel.is_cancelled() {
                return Err(models::Error::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Some(refusal) = *self.refusal.lock().unwrap() {
            return Err(refusal());
        }
        fs::rename(self.part(model), self.file(model)).unwrap();
        Ok(())
    }

    fn hear(
        &self,
        project: &Path,
        source: SourceId,
        asked: &Asked,
        cancel: &es_project::Cancel,
        tell: &mut dyn FnMut(u8),
    ) -> es_project::Result<Heard> {
        self.asked.lock().unwrap().push((source, asked.clone()));
        let options = Options {
            model: self.file(asked.model),
            language: asked.language.clone(),
            worker: Worker {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), self.script.lock().unwrap().clone().into()],
            },
        };
        es_project::hear(project, source, &options, cancel, tell)
    }
}

impl Studio {
    pub fn with_speech(recording: &Recording, fake: &Arc<Fake>) -> Studio {
        let mut studio = Studio::start(recording, ThemeMode::Dark, 1100., 1600.);
        studio.listen_with(fake);
        studio.wait_for_picture();
        studio
    }

    pub fn listen_with(&mut self, fake: &Arc<Fake>) {
        let fake = fake.clone();
        self.inspector(|i, _, cx| {
            i.set_speech(fake, cx);
            i.show(Tab::Captions, cx);
        });
    }

    pub fn until_captions(&mut self, what: &str, done: impl Fn(Option<Now>) -> bool) {
        let window = self.window.clone();
        self.app.until(what, |cx| {
            done(window.read(cx).inspector().read(cx).captions_now())
        });
    }

    pub fn until_ended(&mut self) {
        let window = self.window.clone();
        self.app.until("the end of the work", |cx| {
            !window.read(cx).inspector().read(cx).is_listening()
        });
        self.pass(Duration::from_secs(1));
    }

    pub fn make_captions(&mut self) {
        self.inspector(|i, _, cx| i.make_captions(cx));
        self.until_ended();
    }

    fn said(&mut self) -> Option<String> {
        self.inspector(|i, _, _| i.captions_said().map(ToString::to_string))
    }

    fn captions(&mut self) -> Captions {
        self.session(|s, _| s.document().unwrap().captions.clone())
    }

    fn pixels(&mut self) -> Vec<u8> {
        self.playback(|p, _| p.shown().unwrap().bgra.clone())
    }
}

pub fn transcript(recording: &Recording) -> Option<Transcript> {
    es_project::transcript(&recording.dir).unwrap()
}

fn said_words(recording: &Recording) -> Vec<String> {
    let transcript = transcript(recording).unwrap();
    let segments = transcript.sources.iter().flat_map(|s| &s.segments);
    let words = segments.flat_map(|s| &s.words);
    words.map(|w| w.text.clone()).collect()
}

fn is_downloading(now: Option<Now>) -> bool {
    matches!(now, Some(Now::Downloading { .. }))
}

fn is_listening(now: Option<Now>) -> bool {
    matches!(now, Some(Now::Listening(done)) if done > 0.3)
}

fn is_clean(recording: &Recording) -> bool {
    let models = fs::read_dir(beside(recording, "models")).unwrap();
    let parts = models.filter(|f| f.as_ref().unwrap().path().extension() == Some("part".as_ref()));
    let cache = fs::read_dir(recording.dir.join("cache"));
    let folders = cache.map_or(0, |c| {
        c.filter(|f| f.as_ref().unwrap().path().is_dir()).count()
    });
    parts.count() == 0 && folders == 0
}

#[test]
fn a_missing_model_is_downloaded_first_and_the_captions_are_then_in_the_picture_in_one_step() {
    needs_gpu!("a_missing_model_is_downloaded_first_and_the_captions_are_then_in_the_picture");
    let recording = Recording::with_sound();
    let fake = Fake::new(&recording, &[], HELLO);
    fake.hold_download(true);
    fake.hold_hearing(true);
    let mut studio = Studio::with_speech(&recording, &fake);
    studio.update(|this, _, cx| {
        this.playback()
            .clone()
            .update(cx, |p, cx| p.seek(10, Seek::Exact, cx));
    });
    studio.until_shown(10);
    let bare = studio.pixels();

    studio.inspector(|i, _, cx| {
        i.set_quality(Model::Fast, cx);
        i.set_language(Some("en".into()), cx);
        i.make_captions(cx);
    });
    studio.until_captions("the download", is_downloading);
    fake.hold_download(false);
    studio.until_captions("the sound", is_listening);
    studio.mark("while it listens");
    fake.hold_hearing(false);
    studio.until_ended();

    assert_eq!(studio.said(), None);
    assert_eq!(said_words(&recording), ["Hello", "there."]);
    let asked = Asked {
        model: Model::Fast,
        language: Some("en".into()),
    };
    assert_eq!(
        *fake.asked.lock().unwrap(),
        [("src_1".parse().unwrap(), asked)]
    );
    assert!(studio.captions().enabled);
    assert_eq!(studio.captions().language.as_deref(), Some("en"));
    assert_eq!(last_step(&mut studio).as_deref(), Some("Make Captions"));
    assert_eq!(undo_steps(&mut studio), 2, "with the edit made meanwhile");
    let is_bare = |bare: &[u8], p: &Playback| p.shown().is_some_and(|s| s.bgra == bare);
    studio.until("a caption in the picture", |p| !is_bare(&bare, p));

    studio.key("ctrl-z");
    studio.until("the picture without it", |p| is_bare(&bare, p));
    assert!(
        transcript(&recording).is_some(),
        "undo keeps what was heard"
    );
    studio.end();
}

#[test]
fn a_cancelled_captions_download_or_hearing_leaves_nothing() {
    needs_gpu!("a_cancelled_captions_download_or_hearing_leaves_nothing");
    let recording = Recording::with_sound();
    let fake = Fake::new(&recording, &[Model::Fast], HELLO);
    fake.hold_download(true);
    fake.hold_hearing(true);
    let mut studio = Studio::with_speech(&recording, &fake);
    type Reached = fn(Option<Now>) -> bool;
    let phases: [(Model, Reached); 2] =
        [(Model::Best, is_downloading), (Model::Fast, is_listening)];
    for (model, reached) in phases {
        studio.inspector(|i, _, cx| {
            i.set_quality(model, cx);
            i.make_captions(cx);
        });
        studio.until_captions("the phase", reached);
        studio.inspector(|i, _, cx| i.stop_captions(cx));
        studio.until_ended();
        assert_eq!(studio.said(), None, "{model:?}");
        assert_eq!(transcript(&recording), None, "{model:?}");
        assert!(is_clean(&recording), "{model:?}");
        assert!(!studio.captions().enabled);
        assert_eq!(undo_steps(&mut studio), 0);
    }
    assert_eq!(fake.state(Model::Fast), State::Ready, "a whole model stays");
    studio.end();
}

#[test]
fn every_reason_for_no_captions_is_said_in_plain_words() {
    needs_gpu!("every_reason_for_no_captions_is_said_in_plain_words");
    let recording = Recording::with_sound();
    let fake = Fake::new(&recording, &[], HELLO);
    let mut studio = Studio::with_speech(&recording, &fake);
    let refusals: [(Refusal, &str); 3] = [
        (
            || models::Error::Offline("dns".into()),
            "Check your connection",
        ),
        (
            || models::Error::NoSpace {
                needed: 190_000_000,
                free: 12_000_000,
            },
            "needs 190 MB and the disk has 12 MB free",
        ),
        (|| models::Error::WrongHash, "is not the speech model"),
    ];
    for (refusal, words) in refusals {
        fake.refuse(Some(refusal));
        studio.make_captions();
        let said = studio.said().unwrap();
        assert!(said.contains(words), "{said}");
        assert!(!said.contains("dns"), "{said}");
    }
    fake.refuse(None);
    let engine = |error| format!(r#"echo '{{"reply":"failed","error":{error}}}'"#);
    let ends = [
        ("kill -KILL $$".to_owned(), "not enough free memory"),
        (
            engine(r#"{"kind":"processor"}"#),
            "too old to make captions",
        ),
        (
            engine(r#"{"kind":"model","detail":"bad magic"}"#),
            "speech model can't be used",
        ),
    ];
    for (script, words) in ends {
        fake.runs(&script);
        studio.make_captions();
        let said = studio.said().unwrap();
        assert!(said.contains(words), "{said}");
        assert!(!said.contains("magic"), "{said}");
    }
    assert_eq!(fake.state(Model::Standard), State::Absent, "damaged");
    fake.says(&[]);
    studio.make_captions();
    assert_eq!(studio.said().as_deref(), Some("No speech was found."));
    assert_eq!(transcript(&recording), None);
    assert_eq!(undo_steps(&mut studio), 0);

    fake.is_able.store(false, Ordering::Relaxed);
    let before = fake.asked.lock().unwrap().len();
    studio.make_captions();
    assert_eq!(fake.asked.lock().unwrap().len(), before, "nothing is tried");
    studio.end();
}

#[test]
fn captions_of_a_video_added_later_are_made_without_the_first_again() {
    needs_gpu!("captions_of_a_video_added_later_are_made_without_the_first_again");
    let recording = Recording::with_sound();
    let fake = Fake::new(&recording, &[Model::Standard], HELLO);
    let mut studio = Studio::with_speech(&recording, &fake);
    studio.make_captions();
    let interview = beside(&recording, "Interview.mp4");
    let inputs = "-f lavfi -i testsrc=s=320x180:r=30:d=2 -f lavfi -i sine=d=2 -pix_fmt yuv420p";
    ffmpeg(&inputs.split(' ').collect::<Vec<_>>(), &interview);
    studio.answer_with(&[interview]);
    studio.sources(|s, cx| s.choose_videos(Spot::End, cx));
    studio.until_added();
    let steps = undo_steps(&mut studio);

    fake.says(&[("Second", 100, 900)]);
    studio.inspector(|i, _, cx| i.listen_to_the_rest(cx));
    studio.until_ended();
    assert_eq!(studio.said(), None);
    assert_eq!(said_words(&recording), ["Hello", "there.", "Second"]);
    let asked: Vec<SourceId> = fake
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(asked.len(), 2);
    assert_ne!(asked[0], asked[1]);
    assert_eq!(undo_steps(&mut studio), steps, "no edit of the video");
    studio.inspector(|i, _, cx| i.listen_to_the_rest(cx));
    assert!(
        !studio.inspector(|i, _, _| i.is_listening()),
        "none is left"
    );
    studio.end();
}

#[test]
fn making_captions_again_asks_first_and_replaces_the_words() {
    needs_gpu!("making_captions_again_asks_first_and_replaces_the_words");
    let recording = Recording::with_sound();
    let fake = Fake::new(&recording, &[Model::Standard], HELLO);
    let mut studio = Studio::with_speech(&recording, &fake);
    studio.make_captions();
    fake.says(&[]);
    studio.inspector(|i, _, cx| i.make_again(true, cx));
    assert!(!studio.inspector(|i, _, _| i.is_listening()));
    studio.make_captions();
    assert_eq!(studio.said().as_deref(), Some("No speech was found."));
    assert_eq!(said_words(&recording), ["Hello", "there."], "kept");
    assert!(studio.inspector(|i, _, _| i.is_making_again()));

    fake.says(&[("New", 100, 900)]);
    studio.make_captions();
    assert_eq!(said_words(&recording), ["New"]);
    assert!(!studio.inspector(|i, _, _| i.is_making_again()));
    studio.end();
}

#[test]
fn each_caption_option_is_one_step() {
    needs_gpu!("each_caption_option_is_one_step");
    let recording = Recording::with_sound();
    let fake = Fake::new(&recording, &[Model::Standard], HELLO);
    let mut studio = Studio::with_speech(&recording, &fake);
    studio.make_captions();
    studio.inspector(|i, _, cx| i.show(Tab::Captions, cx));
    studio.pass(Duration::from_secs(1));
    let steps = undo_steps(&mut studio);
    crate::inspector::drag(&mut studio, Knob::CaptionSize, &[0.3, 0.5, 0.7]);
    assert_eq!(
        last_step(&mut studio).as_deref(),
        Some("Change Caption Size")
    );
    assert!((studio.captions().style.size - 0.111).abs() < 0.01);

    let mut style = CaptionStyle {
        size: studio.captions().style.size,
        ..CaptionStyle::default()
    };
    studio.inspector(|i, _, cx| i.pick_caption_position(CaptionPosition::Top, cx));
    style.position = CaptionPosition::Top;
    assert_eq!(studio.captions().style, style);
    studio.inspector(|i, _, cx| i.pick_caption_style(true, cx));
    style = CaptionStyle {
        position: CaptionPosition::Top,
        ..CaptionStyle::highlight()
    };
    assert_eq!(studio.captions().style, style, "it stays where it was put");
    studio.inspector(|i, _, cx| i.show_caption_panel(true, cx));
    assert_eq!(
        studio.captions().style.background,
        Rgba::new(0., 0., 0., 0.7)
    );
    studio.inspector(|i, _, cx| i.colour_spoken_word(false, cx));
    assert_eq!(studio.captions().style.spoken_word_color, None);
    studio.inspector(|i, _, cx| i.show_captions(false, cx));
    assert!(!studio.captions().enabled);
    assert_eq!(undo_steps(&mut studio), steps + 6);
    studio.end();
}

#[test]
fn saved_captions_have_the_times_of_the_video_that_is_exported() {
    needs_gpu!("saved_captions_have_the_times_of_the_video_that_is_exported");
    let recording = Recording::with_sound();
    let fake = Fake::new(&recording, &[Model::Standard], &[("Late", 1000, 1900)]);
    let mut studio = Studio::with_speech(&recording, &fake);
    studio.make_captions();
    let clip = studio.session(|s, _| s.document().unwrap().clips[0].clone());
    studio.apply([Trim {
        id: clip.id.into(),
        start: Ticks::from_seconds(0.5),
        end: None,
    }
    .into()]);
    let folder = beside(&recording, "");
    for (kind, chosen, saved, start) in [
        (Subtitles::Srt, "talk", "talk.srt", "00:00:00,500 -->"),
        (Subtitles::Vtt, "talk.vtt", "talk.vtt", "00:00:00.500 -->"),
    ] {
        let chosen = folder.join(chosen);
        studio.inspector(|i, _, cx| {
            i.set_saver(Rc::new(move |_, name, _| {
                assert!(name.starts_with("demo."), "{name}");
                Task::ready(Some(chosen.clone()))
            }));
            i.save_subtitles(kind, cx);
        });
        let window = studio.window.clone();
        studio.app.until("the file", |cx| {
            let inspector = window.read(cx).inspector().read(cx);
            inspector.captions_said().is_some()
        });
        assert_eq!(studio.said(), Some(format!("Saved as {saved}.")));
        let text = fs::read_to_string(folder.join(saved)).unwrap();
        assert!(text.contains(start) && text.contains("Late"), "{text}");
    }
    fs::write(folder.join("notes.srt"), "kept").unwrap();
    studio.inspector(|i, _, cx| {
        i.set_saver(Rc::new(move |_, _, _| {
            Task::ready(Some(folder.join("notes")))
        }));
        i.save_subtitles(Subtitles::Srt, cx);
    });
    let window = studio.window.clone();
    studio.app.until("the refusal", |cx| {
        let inspector = window.read(cx).inspector().read(cx);
        inspector.captions_said().is_some()
    });
    let kept = fs::read_to_string(beside(&recording, "notes.srt")).unwrap();
    assert_eq!(kept, "kept", "nobody was asked about this name");
    studio.end();
}

#[test]
fn closing_the_window_stops_the_captions_and_leaves_nothing() {
    needs_gpu!("closing_the_window_stops_the_captions_and_leaves_nothing");
    for downloads in [true, false] {
        let recording = Recording::with_sound();
        let there: &[Model] = if downloads { &[] } else { &[Model::Standard] };
        let fake = Fake::new(&recording, there, HELLO);
        fake.hold_download(true);
        fake.hold_hearing(true);
        let mut studio = Studio::with_speech(&recording, &fake);
        studio.inspector(|i, _, cx| i.make_captions(cx));
        let phase = if downloads {
            is_downloading
        } else {
            is_listening
        };
        studio.until_captions("the phase", phase);
        studio.update(|this, window, cx| this.close(window, cx));
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while studio.is_open() && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            studio.pass(Duration::from_millis(10));
        }
        assert!(!studio.is_open(), "downloads: {downloads}");
        assert!(is_clean(&recording), "downloads: {downloads}");
        assert_eq!(transcript(&recording), None);
        studio.end();
    }
}

#[test]
fn the_captions_tab_is_always_there() {
    needs_gpu!("the_captions_tab_is_always_there");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    let has = |s: &mut Studio, tab| s.inspector(|i, _, cx| i.tabs_shown(cx).contains(&tab));
    assert!(has(&mut studio, Tab::Captions));
    studio.apply([shows(picture(&recording, "Logo.png"), 10, 40)]);
    select_a_clip_and_an_image(&mut studio);
    let there = [Tab::Captions, Tab::Clip, Tab::Image].map(|tab| has(&mut studio, tab));
    assert_eq!(there, [true; 3]);
    studio.end();
}
