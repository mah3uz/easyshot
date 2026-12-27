use crate::player::shared::Shared;
use crate::player::sound::{self, MakeSink};
use crate::player::{Output, Player, Records, Shown, State};
use es_compose::{ComposeError, Compositor};
use es_model::background::{BackgroundColor, BackgroundStyle};
use es_model::studio::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

pub const HEIGHT: u32 = 360;
const CELL: u32 = HEIGHT / 27;

/// `None` only where the machine has no GPU to use, so a broken compositor still fails the test.
pub fn gpu(test: &str) -> Option<()> {
    match Compositor::new() {
        Ok(_) => Some(()),
        Err(e @ ComposeError::NoGpu { .. }) => {
            eprintln!("skipped {test}: {e}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

fn burn() -> String {
    let c = CELL;
    let mut filter = format!(
        "drawbox=x=0:y=0:w={}:h={}:color=black:t=fill",
        11 * c,
        3 * c
    );
    for bit in 0..9 {
        filter += &format!(
            ",drawbox=x={}:y={c}:w={c}:h={c}:color=white:t=fill:enable='mod(floor(n/{})\\,2)'",
            c + bit * c,
            1 << bit
        );
    }
    filter
}

pub fn ffmpeg(args: &[&str], out: &Path) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y"])
        .args(args)
        .arg(out)
        .status()
        .expect("ffmpeg is needed for these tests");
    assert!(status.success(), "ffmpeg failed making {}", out.display());
}

pub fn clip(dir: &Path, name: &str, rate: u32, frames: u32) {
    clip_with_keyframes(dir, name, rate, frames, 60);
}

pub fn clip_with_keyframes(dir: &Path, name: &str, rate: u32, frames: u32, every: u32) {
    let source = format!("testsrc2=s=640x{HEIGHT}:r={rate}");
    let (filter, count, every) = (burn(), frames.to_string(), every.to_string());
    let args = [
        "-f",
        "lavfi",
        "-i",
        &source,
        "-vf",
        &filter,
        "-frames:v",
        &count,
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-g",
        &every,
        "-bf",
        "2",
        "-pix_fmt",
        "yuv420p",
    ];
    ffmpeg(&args, &dir.join(name));
}

fn number_at(shown: &Shown, place: impl Fn(u32, u32) -> (u32, u32)) -> usize {
    (0..9).fold(0, |n, bit| {
        let (x, y) = place(CELL + bit * CELL + CELL / 2, CELL + CELL / 2);
        let green = shown.bgra[((y * shown.width + x) * 4 + 1) as usize];
        n | (usize::from(green > 128) << bit)
    })
}

pub fn number(shown: &Shown) -> usize {
    number_at(shown, |x, y| (x, y))
}

pub fn number_turned_clockwise(shown: &Shown) -> usize {
    number_at(shown, |x, y| (shown.width - 1 - y, x))
}

pub fn document(fps: FrameRate) -> EditDocument {
    let mut doc = EditDocument {
        fps,
        ..EditDocument::default()
    };
    doc.style.padding = 0.0;
    doc.style.corner_radius = 0.0;
    doc.style.shadow = 0.0;
    doc.style.background = BackgroundStyle::Solid(BackgroundColor::custom(0.0, 0.0, 0.0));
    doc
}

pub fn source(doc: &mut EditDocument, name: &str, rate: u32, frames: i64) -> SourceId {
    let id = doc.next_id.mint();
    let fps = FrameRate::new(rate, 1).unwrap();
    doc.sources.push(Source {
        id,
        kind: SourceKind::Imported,
        path: PathBuf::from(name),
        camera_path: None,
        duration: fps.frame_start(frames),
        width: 640,
        height: HEIGHT,
        rotation: 0,
        fps,
        offsets: Offsets::default(),
    });
    id
}

pub fn cut(doc: &mut EditDocument, source: SourceId, start_ms: i64, end_ms: i64, speed: u32) {
    let span = SourceSpan {
        source,
        start: Ticks::from_millis(start_ms),
        end: Ticks::from_millis(end_ms),
    };
    let mut clip = Clip::new(doc.next_id.mint(), span);
    clip.speed_percent = Speed::try_from(speed).unwrap();
    doc.clips.push(clip);
}

#[derive(Debug, Clone)]
pub struct Seen {
    pub at: Instant,
    pub shown: Arc<Shown>,
}

pub struct Rig {
    pub player: Player,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Rig {
    pub fn new(folder: &Path) -> Rig {
        Rig::with_sink(folder, sound::sink(Output::Silent))
    }

    pub fn with_sink(folder: &Path, sink: MakeSink) -> Rig {
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let shared: Arc<OnceLock<Weak<Shared>>> = Arc::default();
        let (log, view) = (seen.clone(), shared.clone());
        let notify = move || {
            let at = Instant::now();
            let Some(shared) = view.get().and_then(Weak::upgrade) else {
                return;
            };
            let Some(shown) = shared.view().latest.clone() else {
                return;
            };
            let mut log = log.lock().unwrap();
            if log.last().is_none_or(|l| !Arc::ptr_eq(&l.shown, &shown)) {
                log.push(Seen { at, shown });
            }
        };
        let player = Player::start(folder.to_owned(), sink, Box::new(notify));
        shared.set(Arc::downgrade(&player.shared)).unwrap();
        player.set_short_side(HEIGHT);
        Rig { player, seen }
    }

    pub fn set(&self, doc: &EditDocument) {
        self.player
            .set_document(Arc::new(doc.clone()), Arc::new(Records::default()));
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    pub fn until(&self, what: &str, done: impl Fn(&State, Option<&Shown>) -> bool) -> State {
        let start = Instant::now();
        loop {
            let (state, latest) = {
                let view = self.player.shared.view();
                (view.state.clone(), view.latest.clone())
            };
            if done(&state, latest.as_deref()) {
                return state;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "never {what}: {state:?}, shown {:?}",
                latest.map(|s| (s.frame, s.exact))
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn settled(&self, frame: i64) -> Arc<Shown> {
        self.until(&format!("settled on {frame}"), |state, shown| {
            !state.busy
                && state.frame == frame
                && shown.is_some_and(|s| s.frame == frame && s.exact)
        });
        self.player.latest().unwrap()
    }
}

pub fn threads() -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok())
        .filter(|name| name.starts_with("es-"))
        .count()
}

/// A joined thread stays listed for a moment longer.
pub fn assert_no_threads() {
    let start = Instant::now();
    while threads() > 0 {
        assert!(
            start.elapsed() < Duration::from_millis(500),
            "{} left",
            threads()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
