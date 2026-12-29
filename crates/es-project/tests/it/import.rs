use es_model::PointerLevel;
use es_model::studio::{EditDocument, SourceKind, Ticks};
use es_project::{At, Error, Keep, Project, Warning, append, import, open, relink, sources_of};
use es_store::edit::HeldBy;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;
use tempfile::TempDir;

pub(crate) struct Sandbox {
    dir: TempDir,
}

pub(crate) fn ffmpeg(args: &[&str], out: &Path) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y"])
        .args(args)
        .arg(out)
        .status()
        .expect("ffmpeg is needed for these tests");
    assert!(status.success(), "ffmpeg failed making {}", out.display());
}

fn go() -> impl FnMut(u64, u64) -> ControlFlow<()> {
    |_, _| ControlFlow::Continue(())
}

fn stop() -> impl FnMut(u64, u64) -> ControlFlow<()> {
    |done, _| {
        if done > 0 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}

fn stamp(path: &Path) -> (Vec<u8>, SystemTime) {
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    (fs::read(path).unwrap(), modified)
}

fn content(doc: &EditDocument) -> EditDocument {
    EditDocument {
        rev: 0,
        next_id: Default::default(),
        ..doc.clone()
    }
}

impl Sandbox {
    pub(crate) fn new() -> Sandbox {
        Sandbox {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub(crate) fn recordings(&self) -> PathBuf {
        self.path("recordings")
    }

    pub(crate) fn projects(&self) -> usize {
        fs::read_dir(self.recordings()).map_or(0, |d| d.count())
    }

    pub(crate) fn video(&self, name: &str, size: &str, seconds: u32, sounds: usize) -> PathBuf {
        let picture = format!("testsrc2=s={size}:r=30:d={seconds}");
        let sine = format!("sine=d={seconds}");
        let mut args = vec!["-f", "lavfi", "-i", &picture];
        for _ in 0..sounds {
            args.extend(["-f", "lavfi", "-i", &sine]);
        }
        let maps: Vec<String> = (0..=sounds).map(|i| i.to_string()).collect();
        for map in &maps {
            args.extend(["-map", map]);
        }
        if name.ends_with(".webm") {
            args.extend(["-c:v", "libvpx-vp9", "-c:a", "libopus"]);
        } else {
            args.extend(["-c:v", "libx264", "-c:a", "aac"]);
        }
        args.extend(["-pix_fmt", "yuv420p"]);
        let out = self.path(name);
        ffmpeg(&args, &out);
        out
    }

    pub(crate) fn project(&self, video: &Path, keep: Keep) -> Project {
        let dir = import(&self.recordings(), video, keep, &mut go()).unwrap();
        let mut project = open(&dir).unwrap();
        project.file.lock(HeldBy::Window).unwrap();
        project
    }
}

#[test]
fn an_outside_video_opens_as_one_clip_over_all_of_it() {
    let sandbox = Sandbox::new();
    for (name, keep) in [
        ("a.mp4", Keep::Link),
        ("b.webm", Keep::Copy),
        ("c.mkv", Keep::Link),
        ("d.mov", Keep::Copy),
    ] {
        let video = sandbox.video(name, "320x180", 2, 2);
        let before = stamp(&video);
        let dir = import(&sandbox.recordings(), &video, keep, &mut go()).unwrap();
        let project = open(&dir).unwrap();
        assert_eq!(project.warnings, [], "{name}");
        assert_eq!(project.pointer, PointerLevel::None);
        assert!(dir.join("capture.json").is_file());
        let doc = project.editor.document();
        let [source] = &doc.sources[..] else {
            panic!("{} sources", doc.sources.len());
        };
        assert_eq!(source.kind, SourceKind::Imported);
        assert_eq!(
            (source.width, source.height, source.rotation),
            (320, 180, 0)
        );
        assert!(
            (source.duration - Ticks::from_millis(2000)).0.abs() <= 4500,
            "{name}"
        );
        let [clip] = &doc.clips[..] else {
            panic!("{} clips", doc.clips.len());
        };
        assert_eq!(
            (clip.span.start, clip.span.end),
            (Ticks::ZERO, source.duration)
        );
        let roles: Vec<_> = doc.audio.tracks.iter().map(|t| t.role).collect();
        assert_eq!(roles, [None, None]);
        match keep {
            Keep::Link => {
                assert_eq!(source.path, video);
                assert!(!dir.join("sources").exists());
            }
            Keep::Copy => {
                assert_eq!(source.path, Path::new("sources").join(name));
                assert_eq!(fs::read(dir.join(&source.path)).unwrap(), before.0);
            }
        }
        assert_eq!(stamp(&video), before, "{name} was changed");
    }
}

#[test]
fn a_varying_rate_a_turned_picture_and_no_sound_are_kept() {
    let sandbox = Sandbox::new();
    let uneven = sandbox.path("uneven.mkv");
    ffmpeg(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=30:d=2,select='not(between(n,10,25))'",
            "-fps_mode",
            "passthrough",
        ],
        &uneven,
    );
    let doc = sandbox.project(&uneven, Keep::Link);
    let doc = doc.editor.document();
    assert!(doc.audio.tracks.is_empty());
    assert!((doc.sources[0].duration - Ticks::from_millis(2000)).0.abs() <= 4500);

    let upright = sandbox.video("phone.mp4", "320x180", 1, 0);
    let turned = sandbox.path("turned.mp4");
    let input = upright.to_str().unwrap();
    ffmpeg(
        &["-display_rotation", "-90", "-i", input, "-c", "copy"],
        &turned,
    );
    let project = sandbox.project(&turned, Keep::Link);
    let source = &project.editor.document().sources[0];
    assert_eq!(
        (source.width, source.height, source.rotation),
        (180, 320, 90)
    );
}

#[test]
fn two_imports_of_one_name_get_a_project_each() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("talk.mp4", "160x90", 1, 0);
    let first = sandbox.project(&video, Keep::Link);
    let second = sandbox.project(&video, Keep::Link);
    assert_eq!(
        first.file.dir(),
        sandbox.recordings().join("talk.easyshotrec")
    );
    assert_eq!(
        second.file.dir(),
        sandbox.recordings().join("talk-1.easyshotrec")
    );
}

#[test]
fn what_is_no_editable_video_is_refused_and_leaves_no_project() {
    let sandbox = Sandbox::new();
    let good = sandbox.video("good.mp4", "160x90", 1, 0);
    let text = sandbox.path("notes.txt");
    fs::write(&text, "not a video\n".repeat(50)).unwrap();
    let junk = sandbox.path("junk.mp4");
    fs::write(&junk, &fs::read(&good).unwrap()[..200]).unwrap();
    let still = sandbox.path("still.png");
    ffmpeg(
        &["-f", "lavfi", "-i", "color=s=64x64", "-frames:v", "1"],
        &still,
    );
    let sound = sandbox.path("sound.wav");
    ffmpeg(&["-f", "lavfi", "-i", "sine=d=1"], &sound);
    let gif = sandbox.path("loop.gif");
    ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=64x64:d=1"], &gif);
    let folder = sandbox.path("folder");
    fs::create_dir(&folder).unwrap();
    let other = sandbox.path("other.easyshotrec");
    fs::create_dir(&other).unwrap();
    let theirs = other.join("screen.mp4");
    fs::copy(&good, &theirs).unwrap();

    let refuse =
        |video: &Path| import(&sandbox.recordings(), video, Keep::Link, &mut go()).unwrap_err();
    assert!(matches!(refuse(&text), Error::NotAVideo(_)));
    assert!(matches!(refuse(&still), Error::NotAVideo(_)));
    assert!(matches!(refuse(&sound), Error::SoundOnly(_)));
    assert!(matches!(refuse(&gif), Error::Gif(_)));
    assert!(matches!(refuse(&folder), Error::Folder(_)));
    assert!(matches!(
        refuse(&junk),
        Error::Movie {
            source: es_media::Error::Damaged(_),
            ..
        }
    ));
    assert!(matches!(refuse(&theirs), Error::InProject(_)));
    assert_eq!(sandbox.projects(), 0);

    let copied = sandbox.project(&theirs, Keep::Copy);
    assert_eq!(copied.warnings, []);
}

#[test]
fn a_cancelled_copy_leaves_nothing() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("a.mp4", "160x90", 1, 0);
    let cancelled = import(&sandbox.recordings(), &video, Keep::Copy, &mut stop());
    assert!(matches!(cancelled, Err(Error::Cancelled)), "{cancelled:?}");
    assert_eq!(sandbox.projects(), 0);

    let mut project = sandbox.project(&video, Keep::Link);
    let other = sandbox.video("b.mp4", "320x180", 1, 0);
    let before = project.editor.document().clone();
    let cancelled = append(&mut project, &other, Keep::Copy, At::End, &mut stop());
    assert!(matches!(cancelled, Err(Error::Cancelled)), "{cancelled:?}");
    assert_eq!(project.editor.document(), &before);
    assert!(!project.file.dir().join("sources").exists());
}

#[test]
fn an_appended_video_goes_where_asked_as_one_undo_step() {
    let sandbox = Sandbox::new();
    let first = sandbox.video("first.mp4", "160x90", 2, 1);
    let second = sandbox.video("second.mp4", "160x90", 1, 1);
    let mut project = sandbox.project(&first, Keep::Link);
    let before = project.editor.document().clone();
    let ms = Ticks::from_millis;
    let clips = |p: &Project| -> Vec<(u64, Ticks, Ticks)> {
        let doc = p.editor.document();
        let number = |id| doc.sources.iter().position(|s| s.id == id).unwrap() as u64;
        let clips = doc.clips.iter();
        clips
            .map(|c| (number(c.span.source), c.span.start, c.span.end))
            .collect()
    };
    let whole = before.sources[0].duration;
    let half = ms(1000);

    for (at, expected) in [
        (
            At::End,
            vec![(0, Ticks::ZERO, whole), (1, Ticks::ZERO, half)],
        ),
        (
            At::Output(half),
            vec![
                (0, Ticks::ZERO, half),
                (1, Ticks::ZERO, half),
                (0, half, whole),
            ],
        ),
        (
            At::Output(ms(33)),
            vec![(1, Ticks::ZERO, half), (0, Ticks::ZERO, whole)],
        ),
        (
            At::Output(ms(1967)),
            vec![(0, Ticks::ZERO, whole), (1, Ticks::ZERO, half)],
        ),
    ] {
        append(&mut project, &second, Keep::Copy, at, &mut go()).unwrap();
        let found = clips(&project);
        assert_eq!(found.len(), expected.len(), "{at:?} {found:?}");
        for (f, e) in found.iter().zip(&expected) {
            assert_eq!((f.0, f.1), (e.0, e.1), "{at:?}");
            assert!((f.2 - e.2).0.abs() <= 4500, "{at:?} {found:?}");
        }
        assert_eq!(project.editor.document().audio.tracks.len(), 2);
        project.editor.undo().unwrap();
        assert_eq!(content(project.editor.document()), content(&before));
    }
}

#[test]
fn one_file_appended_twice_is_one_source_and_a_refused_batch_keeps_no_copy() {
    let sandbox = Sandbox::new();
    let first = sandbox.video("first.mp4", "160x90", 2, 0);
    let second = sandbox.video("second.mp4", "160x90", 1, 0);
    let mut project = sandbox.project(&first, Keep::Link);
    let sources = project.file.dir().join("sources");

    let too_near = At::Output(Ticks::from_millis(67));
    let refused = append(&mut project, &second, Keep::Copy, too_near, &mut go());
    assert!(matches!(refused, Err(Error::Edit(_))), "{refused:?}");
    assert!(!sources.exists());

    let past = At::Output(Ticks::from_millis(5000));
    let outside = append(&mut project, &second, Keep::Copy, past, &mut go());
    assert!(
        matches!(outside, Err(Error::OutsideVideo(_))),
        "{outside:?}"
    );

    let one = append(&mut project, &second, Keep::Copy, At::End, &mut go()).unwrap();
    let two = append(&mut project, &second, Keep::Copy, At::End, &mut go()).unwrap();
    assert_eq!(one.source, two.source);
    assert_eq!(project.editor.document().sources.len(), 2);
    assert_eq!(project.editor.document().clips.len(), 3);
    assert_eq!(fs::read_dir(&sources).unwrap().count(), 1);
    project.file.save(project.editor.document()).unwrap();

    project.file.unlock();
    let unlocked = append(&mut project, &second, Keep::Copy, At::End, &mut go());
    assert!(matches!(unlocked, Err(Error::NotLocked)), "{unlocked:?}");
}

#[test]
fn a_moved_file_is_reported_and_relinking_repairs_it() {
    let sandbox = Sandbox::new();
    let first = sandbox.video("first.mp4", "320x180", 2, 1);
    let second = sandbox.video("second.mp4", "160x90", 1, 0);
    let mut project = sandbox.project(&first, Keep::Link);
    let appended = append(&mut project, &second, Keep::Link, At::End, &mut go()).unwrap();
    project.file.save(project.editor.document()).unwrap();
    let dir = project.file.dir().to_path_buf();
    drop(project);

    let moved = sandbox.path("moved.mp4");
    fs::rename(&second, &moved).unwrap();
    let project = open(&dir).unwrap();
    let missing = Warning::MissingFile {
        source: appended.source,
        path: second.clone(),
    };
    assert_eq!(project.warnings, [missing]);
    relink(&dir, HeldBy::Window, appended.source, &moved).unwrap();
    assert_eq!(open(&dir).unwrap().warnings, []);

    let movie = sandbox.path("kept.mp4");
    fs::rename(&first, &movie).unwrap();
    assert!(matches!(open(&dir), Err(Error::MovieMissing(_))));
    let id = sources_of(&dir).unwrap()[0].id;
    let saved = fs::read(dir.join("edit.json")).unwrap();
    let refuse = |path: &Path| relink(&dir, HeldBy::Window, id, path).unwrap_err();
    let short = sandbox.video("short.mp4", "320x180", 1, 1);
    assert!(matches!(refuse(&short), Error::Shorter { .. }));
    let square = sandbox.video("square.mp4", "180x180", 2, 1);
    assert!(matches!(refuse(&square), Error::OtherShape { .. }));
    let mute = sandbox.video("mute.mp4", "320x180", 2, 0);
    assert!(matches!(
        refuse(&mute),
        Error::FewerSoundTracks {
            needed: 1,
            found: 0
        }
    ));
    assert_eq!(fs::read(dir.join("edit.json")).unwrap(), saved);

    let before = stamp(&movie);
    relink(&dir, HeldBy::Window, id, &movie).unwrap();
    assert_eq!(open(&dir).unwrap().warnings, []);
    assert_eq!(stamp(&movie), before);
}

fn copy_folder(from: &Path, to: &Path) {
    let status = Command::new("cp").arg("-r").args([from, to]).status();
    assert!(status.unwrap().success());
}

#[test]
fn an_import_killed_while_it_copies_is_swept_and_the_running_one_is_not() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("a.mp4", "160x90", 1, 0);
    let before = stamp(&video);
    let recordings = sandbox.recordings();
    let running = recordings.join("a.easyshotrec");
    let killed = recordings.join("killed.easyshotrec");
    let mut swept = Vec::new();
    let mut progress = |done, _| {
        if done > 0 && swept.is_empty() {
            copy_folder(&running, &killed);
            assert_eq!(fs::read_dir(killed.join("sources")).unwrap().count(), 1);
            swept = es_store::imports::sweep(&recordings);
        }
        ControlFlow::Continue(())
    };
    let dir = import(&recordings, &video, Keep::Copy, &mut progress).unwrap();
    assert_eq!(swept, [killed]);
    assert_eq!(dir, running);
    assert_eq!(open(&dir).unwrap().warnings, []);

    let linked = import(&recordings, &video, Keep::Link, &mut go()).unwrap();
    fs::remove_file(linked.join("capture.json")).unwrap();
    assert_eq!(es_store::imports::sweep(&recordings), [linked]);
    assert_eq!(sandbox.projects(), 1);
    assert_eq!(stamp(&video), before);
}

#[test]
fn a_cancelled_import_keeps_a_file_that_someone_put_into_its_folder() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("a.mp4", "160x90", 1, 0);
    let note = sandbox.recordings().join("a.easyshotrec/note.txt");
    let mut progress = |done, _| {
        if done == 0 {
            return ControlFlow::Continue(());
        }
        fs::write(&note, "mine").unwrap();
        ControlFlow::Break(())
    };
    let cancelled = import(&sandbox.recordings(), &video, Keep::Copy, &mut progress);
    assert!(matches!(cancelled, Err(Error::Cancelled)), "{cancelled:?}");
    assert_eq!(fs::read(&note).unwrap(), b"mine");
}
