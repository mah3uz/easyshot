use es_store::media::FOLDER_SUFFIX;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

pub struct Recording {
    _root: TempDir,
    pub root: PathBuf,
    pub dir: PathBuf,
}

pub fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/formats")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn movie(out: &Path, select: &str, sounds: usize) {
    let video = format!("testsrc2=s=320x180:r=30:d=2,select='{select}'");
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i", &video]);
    for _ in 0..sounds {
        ffmpeg.args(["-f", "lavfi", "-i", "sine=d=2"]);
    }
    for input in 0..=sounds {
        ffmpeg.args(["-map", &input.to_string()]);
    }
    let status = ffmpeg
        .args(["-fps_mode", "passthrough", "-pix_fmt", "yuv420p"])
        .arg(out)
        .status()
        .expect("ffmpeg is needed for these tests");
    assert!(status.success(), "ffmpeg failed making {}", out.display());
}

impl Recording {
    pub fn without_movie(capture: &str) -> Recording {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        let dir = root.join(format!("demo.{FOLDER_SUFFIX}"));
        fs::create_dir(&dir).unwrap();
        let recording = Recording {
            _root: temp,
            root,
            dir,
        };
        recording.put("capture.json", &fixture(capture));
        recording.put("project.json", &fixture("project/v1.json"));
        recording.put("input.json", &fixture("input/v1-recorded.json"));
        recording
    }

    pub fn new(capture: &str, sounds: usize) -> Recording {
        let recording = Recording::without_movie(capture);
        movie(&recording.dir.join("screen.mkv"), "1", sounds);
        recording
    }

    pub fn put(&self, name: &str, text: &str) {
        fs::write(self.dir.join(name), text).unwrap();
    }

    pub fn text(&self, name: &str) -> String {
        fs::read_to_string(self.dir.join(name)).unwrap()
    }

    pub fn has(&self, name: &str) -> bool {
        self.dir.join(name).exists()
    }
}
