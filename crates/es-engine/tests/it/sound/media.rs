use es_engine::sound;
use es_model::AudioTrack;
use es_model::studio::*;
use es_studio::Frame;
use std::f64::consts::TAU;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

pub const SR: f64 = 48_000.0;

pub fn ffmpeg(args: &[&str], out: &Path) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y"])
        .args(args)
        .arg(out)
        .status()
        .expect("ffmpeg is needed for these tests");
    assert!(status.success(), "ffmpeg failed making {}", out.display());
}

pub fn noise(i: i64) -> f32 {
    let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((x >> 40) as f32 / (1u64 << 23) as f32) - 1.0
}

pub fn clicks(i: i64) -> f32 {
    let into = i % 48_000;
    let quiet = 0.01 * noise(i);
    match i >= 48_000 && into < 2880 {
        true => quiet + 0.3 * (TAU * 1000.0 * into as f64 / SR).cos() as f32,
        false => quiet,
    }
}

pub fn voice(i: i64) -> f32 {
    let t = i as f64 / SR;
    let swell = (TAU * 2.0 * t).sin().max(0.0);
    let pitch = TAU * (130.0 * t + 3.0 * (TAU * 0.7 * t).sin());
    let tone: f64 = (1..12)
        .map(|h| (pitch * f64::from(h)).sin() / f64::from(h))
        .sum();
    (0.2 * swell * tone) as f32
}

pub struct Sound {
    pub channels: usize,
    pub seconds: i64,
    /// Milliseconds after the picture; the picture is moved instead when negative.
    pub late: i64,
    pub at: fn(i64) -> f32,
}

pub fn sound(at: fn(i64) -> f32, seconds: i64) -> Sound {
    Sound {
        channels: 1,
        seconds,
        late: 0,
        at,
    }
}

pub fn wav(path: &Path, sound: &Sound) {
    let bytes: Vec<u8> = (0..sound.seconds * 48_000)
        .flat_map(|i| (0..sound.channels as i64).map(move |c| i + c * 1000))
        .flat_map(|i| (sound.at)(i).to_le_bytes())
        .collect();
    let raw = path.with_extension("raw");
    fs::write(&raw, bytes).unwrap();
    let channels = sound.channels.to_string();
    let args = ["-f", "f32le", "-ar", "48000", "-ac", &channels, "-i"];
    let codec = ["-c:a", "pcm_f32le"];
    ffmpeg(
        &[&args[..], &[raw.to_str().unwrap()], &codec].concat(),
        path,
    );
}

pub struct Project {
    pub dir: tempfile::TempDir,
    pub doc: EditDocument,
}

impl Project {
    pub fn new() -> Project {
        Project {
            dir: tempfile::tempdir().unwrap(),
            doc: EditDocument {
                fps: FrameRate::FPS_60,
                ..EditDocument::default()
            },
        }
    }

    pub fn of(sound: Sound) -> Project {
        let mut project = Project::new();
        project.source(&[sound]);
        project
    }

    pub fn work(&self) -> PathBuf {
        self.dir.path().join("cache")
    }

    pub fn source(&mut self, sounds: &[Sound]) -> SourceId {
        let number = self.doc.sources.len();
        let path = |name: &str| self.dir.path().join(name);
        let picture = sounds.iter().map(|s| -s.late).max().unwrap_or(0).max(0);
        let seconds = |ms: i64| format!("{}", ms as f64 / 1000.0);
        let mut args: Vec<String> = ["-f", "lavfi", "-itsoffset", &seconds(picture)]
            .map(String::from)
            .into();
        let long = sounds.iter().map(|s| s.seconds).max().unwrap_or(10);
        args.extend(["-i".into(), format!("color=s=64x64:r=30:d={long}")]);
        for (i, sound) in sounds.iter().enumerate() {
            let file = path(&format!("{number}-{i}.wav"));
            wav(&file, sound);
            args.extend(["-itsoffset".into(), seconds(sound.late + picture)]);
            args.extend(["-i".into(), file.to_str().unwrap().into()]);
        }
        for i in 0..=sounds.len() {
            args.extend(["-map".into(), i.to_string()]);
        }
        args.extend(["-c:v", "ffv1", "-c:a", "pcm_f32le"].map(String::from));
        let name = format!("{number}.mkv");
        ffmpeg(
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            &path(&name),
        );
        self.add(&name, long * 1000, sounds.len() as u32)
    }

    pub fn add(&mut self, name: &str, ms: i64, tracks: u32) -> SourceId {
        let id = self.doc.next_id.mint();
        self.doc.sources.push(Source {
            id,
            kind: SourceKind::Imported,
            path: name.into(),
            camera_path: None,
            duration: Ticks::from_millis(ms),
            width: 64,
            height: 64,
            rotation: 0,
            fps: FrameRate::FPS_30,
            offsets: Offsets::default(),
        });
        for i in 0..tracks {
            let track = SoundTrack::new(id, i, Some(AudioTrack::Mic));
            self.doc.audio.tracks.push(track);
        }
        id
    }

    pub fn clip(&mut self, source: usize, ms: Range<i64>, percent: u32) {
        let span = SourceSpan {
            source: self.doc.sources[source].id,
            start: Ticks::from_millis(ms.start),
            end: Ticks::from_millis(ms.end),
        };
        let mut clip = Clip::new(self.doc.next_id.mint(), span);
        clip.speed_percent = Speed::from_percent(percent).unwrap();
        self.doc.clips.push(clip);
    }

    pub fn add_picture(&mut self, seconds: i64) -> SourceId {
        let picture = format!("color=s=64x64:r=30:d={seconds}");
        let name = format!("{}.mkv", self.doc.sources.len());
        let args = ["-f", "lavfi", "-i", &picture, "-c:v", "ffv1"];
        ffmpeg(&args, &self.dir.path().join(&name));
        self.add(&name, seconds * 1000, 0)
    }

    pub fn file(&mut self, name: &str, sound: &Sound) -> SoundMedia {
        wav(&self.dir.path().join(name), sound);
        self.add_file(name, sound.seconds)
    }

    pub fn add_file(&mut self, name: &str, seconds: i64) -> SoundMedia {
        let file = self.doc.next_id.mint();
        self.doc.audio.files.push(SoundFile {
            id: file,
            path: name.into(),
            duration: Ticks::from_millis(seconds * 1000),
        });
        SoundMedia::File { file }
    }

    pub fn track(&self, index: usize) -> SoundMedia {
        let track = &self.doc.audio.tracks[index];
        SoundMedia::Track {
            source: track.source,
            audio_index: track.audio_index,
        }
    }

    pub fn piece(
        &mut self,
        media: SoundMedia,
        ms: Range<i64>,
        percent: u32,
        at: i64,
    ) -> &mut SoundPiece {
        let [start, end, at] = [ms.start, ms.end, at].map(Ticks::from_millis);
        let mut piece = SoundPiece::new(self.doc.next_id.mint(), media, start, end, at);
        piece.speed_percent = Speed::from_percent(percent).unwrap();
        self.doc.audio.pieces.push(piece);
        self.doc.audio.pieces.last_mut().unwrap()
    }

    pub fn render(&self) -> sound::Result<Option<PathBuf>> {
        self.render_with(&mut |_| {}, &AtomicBool::new(false))
    }

    pub fn render_with(
        &self,
        progress: &mut dyn FnMut(f64),
        cancel: &AtomicBool,
    ) -> sound::Result<Option<PathBuf>> {
        assert_eq!(self.doc.check(), Ok(()));
        sound::render(&self.doc, self.dir.path(), &self.work(), progress, cancel)
    }

    pub fn heard(&self) -> Vec<Frame> {
        frames(&self.render().unwrap().expect("a sound"))
    }

    pub fn files(&self, end: &str) -> Vec<String> {
        let names = fs::read_dir(self.work()).unwrap();
        let mut names: Vec<String> = names
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(end))
            .collect();
        names.sort();
        names
    }
}

pub fn frames(wav: &Path) -> Vec<Frame> {
    let bytes = fs::read(wav).unwrap();
    let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    assert_eq!((&bytes[..4], &bytes[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
    let mut at = 12;
    loop {
        let (id, size) = (&bytes[at..at + 4], u32_at(at + 4) as usize);
        let body = at + 8;
        if id == b"fmt " {
            assert_eq!(u32_at(body), 3 | 2 << 16, "float, stereo");
            assert_eq!(u32_at(body + 4), 48_000);
        }
        if id == b"data" {
            assert_eq!(body + size, bytes.len());
            let (all, rest) = bytes[body..].as_chunks::<8>();
            assert!(rest.is_empty());
            let float = |b: &[u8]| f32::from_le_bytes(b.try_into().unwrap());
            return all
                .iter()
                .map(|b| [float(&b[..4]), float(&b[4..])])
                .collect();
        }
        at = body + size + size % 2;
    }
}

pub fn level(sound: &[Frame]) -> f64 {
    let sum: f64 = sound.iter().map(|f| f64::from(f[0]).powi(2)).sum();
    (sum / sound.len() as f64).sqrt()
}
