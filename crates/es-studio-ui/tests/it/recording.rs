use es_model::recording::PressPhase;
use es_model::studio::{EditDocument, Ticks};
use es_model::{ClickRecord, KeyName, KeyRecord, Modifier, PointerRecord, StreamRecord};
use es_project::{HeldBy, Project, open};
use es_store::Paths;
use es_store::streams::StreamWriter;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

pub struct Recording {
    _root: TempDir,
    pub dir: PathBuf,
}

pub fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/formats")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

impl Recording {
    pub fn new() -> Recording {
        let video = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=2"];
        Recording::made_of("demo.easyshot", &video)
    }

    pub fn with_sound() -> Recording {
        let video = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=2"];
        let sound = ["-f", "lavfi", "-i", "sine=d=2"];
        Recording::made_of("demo.easyshot", &[video, sound].concat())
    }

    pub fn made_of(name: &str, inputs: &[&str]) -> Recording {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("capture.json"), fixture("capture/v1.json")).unwrap();
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin"])
            .args(inputs)
            .args(["-pix_fmt", "yuv420p"])
            .arg(dir.join("screen.mkv"))
            .status()
            .expect("ffmpeg is needed for these tests");
        assert!(status.success());
        Recording { _root: root, dir }
    }

    pub fn set_tracks(&self, roles: &[&str]) {
        self.set("audio_tracks", roles.into());
    }

    pub fn keep_cursor_apart(&self) {
        self.set("cursor_in_video", false.into());
    }

    pub fn add<R: StreamRecord>(&self, records: &[R]) {
        let mut writer = StreamWriter::<R>::open(&self.dir).unwrap();
        for record in records {
            writer.append(record).unwrap();
        }
        writer.finish().unwrap();
    }

    pub fn with_input(self) -> Recording {
        self.keep_cursor_apart();
        let pointer: Vec<PointerRecord> = (0..120)
            .map(|i| {
                let turn = f64::from(i) / 60. * std::f64::consts::TAU;
                PointerRecord {
                    t: Ticks::from_millis(i64::from(i) * 16),
                    x: 0.5 + 0.2 * turn.cos(),
                    y: 0.5 + 0.2 * turn.sin(),
                    shape: None,
                }
            })
            .collect();
        self.add(&pointer);
        self.add(&[ClickRecord {
            t: Ticks::from_millis(400),
            x: Some(pointer[25].x),
            y: Some(pointer[25].y),
            button: 0,
            phase: PressPhase::Down,
        }]);
        let key = |t, key| KeyRecord::new(Ticks::from_millis(t), vec![Modifier::Ctrl], key);
        self.add(&[
            key(200, KeyName::K).unwrap(),
            key(1500, KeyName::S).unwrap(),
        ]);
        self
    }

    pub fn click(&self, seconds: f64) {
        self.add(&[ClickRecord {
            t: Ticks::from_seconds(seconds).unwrap(),
            x: Some(0.4),
            y: Some(0.6),
            button: 0,
            phase: PressPhase::Down,
        }]);
    }

    pub fn set(&self, field: &str, value: serde_json::Value) {
        let path = self.dir.join("capture.json");
        let text = fs::read_to_string(&path).unwrap();
        let mut capture: serde_json::Value = serde_json::from_str(&text).unwrap();
        capture[field] = value;
        fs::write(path, capture.to_string()).unwrap();
    }

    pub fn paths(&self) -> Paths {
        Paths::rooted(&self._root.path().join("home"))
    }

    pub fn on_disk(&self) -> Option<EditDocument> {
        let file = es_store::edit::read(&self.dir).unwrap();
        file.map(|f| f.document)
    }

    pub fn text(&self) -> String {
        fs::read_to_string(self.dir.join("edit.json")).unwrap()
    }

    pub fn agent(&self) -> Project {
        let mut project = open(&self.dir).unwrap();
        project.file.lock(HeldBy::Agent).unwrap();
        project
    }

    pub fn is_locked(&self) -> bool {
        let mut project = open(&self.dir).unwrap();
        project.file.lock(HeldBy::Agent).is_err()
    }

    /// Writes as a program that does not know the lock would.
    pub fn overwrite(&self, document: &EditDocument) {
        let envelope = es_model::Envelope::new(es_model::FormatKind::Edit, document);
        let text = serde_json::to_string(&envelope).unwrap();
        fs::write(self.dir.join("edit.json"), text).unwrap();
    }

    pub fn allow_writing(&self, yes: bool) {
        let mode = if yes { 0o700 } else { 0o500 };
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(mode)).unwrap();
    }
}
