#![allow(clippy::unwrap_used)]

use super::*;
use crate::{Closing, SaveState};
use es_model::studio::{
    EditDocument, SourceTranscript, Ticks, TranscriptSegment, TranscriptWord, WordId,
};
use es_store::Paths;
use es_store::edit::{self, EditLock, HeldBy, LockAttempt};
use es_studio::ops::{Batch, MarkerAdd, Moment, Op};
use futures::FutureExt;
use gpui::{AppContext, Entity, TestAppContext};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tempfile::TempDir;

struct Project {
    dir: TempDir,
    session: Entity<StudioSession>,
}

fn document(dir: &Path) -> EditDocument {
    edit::read(dir).unwrap().unwrap().document
}

fn transcript(document: &EditDocument, said: &[&str]) -> Transcript {
    let mut transcript = Transcript::default();
    let words = said.iter().zip(0..).map(|(text, i)| TranscriptWord {
        id: transcript.next_word.mint(),
        text: (*text).to_owned(),
        heard: None,
        start: Ticks::from_millis(i * 100),
        end: Ticks::from_millis(i * 100 + 90),
        confidence: 1.,
    });
    let words = words.collect();
    transcript.sources = vec![SourceTranscript {
        source: document.sources[0].id,
        duration: document.sources[0].duration,
        language: "en".into(),
        model: "test".into(),
        segments: vec![TranscriptSegment { words }],
    }];
    transcript
}

fn texts(transcript: &Transcript) -> String {
    let words = transcript.sources[0].segments.iter().flat_map(|s| &s.words);
    words.map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

fn word(n: usize) -> WordId {
    format!("w_{n}").parse().unwrap()
}

impl Project {
    fn open(cx: &mut TestAppContext) -> Project {
        let dir = tempfile::tempdir().unwrap();
        let formats = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/formats");
        for (name, fixture) in [
            ("capture.json", "capture/v1.json"),
            ("edit.json", "edit/v1.json"),
        ] {
            fs::copy(formats.join(fixture), dir.path().join(name)).unwrap();
        }
        let document = document(dir.path());
        fs::write(dir.path().join(&document.sources[0].path), "").unwrap();
        let LockAttempt::Taken(lock) = EditLock::take(dir.path(), HeldBy::Window).unwrap() else {
            panic!("the project is held");
        };
        lock.write_transcript(&transcript(&document, &["one", "two", "three"]))
            .unwrap();
        drop(lock);
        let paths = Paths::rooted(&dir.path().join("home"));
        let at = dir.path().to_path_buf();
        let session = cx.new(|cx| StudioSession::open(at, paths, cx));
        cx.run_until_parked();
        let project = Project { dir, session };
        let read = project.read();
        project.update(cx, |s, _| s.heard(Some(read)));
        project
    }

    fn read(&self) -> Transcript {
        es_project::transcript(self.dir.path()).unwrap().unwrap()
    }

    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut StudioSession, &mut Context<StudioSession>) -> R,
    ) -> R {
        self.session.update(cx, f)
    }

    fn correct(&self, n: usize, text: &str, cx: &mut TestAppContext) {
        let correct = |t: &mut Transcript| es_studio::correct(t, word(n), text).unwrap();
        let label = format!("Correct {text}");
        let done = self.update(cx, |s, cx| s.correct(label, correct, cx));
        assert_eq!(done, Ok(true));
    }

    fn mark(&self, name: &str, cx: &mut TestAppContext) {
        let source = document(self.dir.path()).sources[0].id;
        let add = MarkerAdd {
            time: Moment {
                source: source.into(),
                at: Ticks::ZERO,
            },
            name: name.into(),
            r#as: None,
        };
        let batch = Batch::new([Op::from(add)]);
        self.update(cx, |s, cx| s.apply(&batch, cx)).unwrap();
    }

    fn now(&self, cx: &mut TestAppContext) -> (String, Option<String>) {
        self.update(cx, |s, _| {
            let markers = &s.document().unwrap().markers;
            let last = markers.last().map(|m| m.name.clone());
            (texts(s.transcript().unwrap()), last)
        })
    }

    fn allow_writing(&self, yes: bool) {
        let mode = if yes { 0o700 } else { 0o500 };
        fs::set_permissions(self.dir.path(), fs::Permissions::from_mode(mode)).unwrap();
    }

    fn close(&self, cx: &mut TestAppContext) -> Closing {
        let closing = self.update(cx, |s, cx| s.close(cx));
        cx.run_until_parked();
        closing.now_or_never().expect("closing is stuck")
    }
}

#[gpui::test]
fn undo_and_redo_take_corrections_and_edits_in_the_order_they_were_made(cx: &mut TestAppContext) {
    let project = Project::open(cx);
    let start = project.now(cx);
    let mut seen = vec![start];
    project.correct(1, "ONE", cx);
    seen.push(project.now(cx));
    project.mark("a", cx);
    seen.push(project.now(cx));
    project.correct(1, "Uno", cx);
    seen.push(project.now(cx));
    project.mark("b", cx);
    seen.push(project.now(cx));
    assert_eq!(seen[4], ("Uno two three".into(), Some("b".into())));

    for before in seen[..4].iter().rev() {
        project.update(cx, |s, cx| s.undo(cx)).unwrap();
        assert_eq!(project.now(cx), *before);
        cx.run_until_parked();
        assert_eq!(texts(&project.read()), before.0, "it is on the disk too");
    }
    let words = &project.read().sources[0].segments[0].words;
    assert!(words.iter().all(|w| w.heard.is_none()), "as it was heard");
    assert!(project.update(cx, |s, cx| s.undo(cx)).is_none());
    for after in &seen[1..] {
        project.update(cx, |s, cx| s.redo(cx)).unwrap();
        assert_eq!(project.now(cx), *after);
    }
    cx.run_until_parked();
    assert_eq!(texts(&project.read()), "Uno two three");

    project.update(cx, |s, cx| s.undo(cx));
    project.correct(3, "tres", cx);
    assert!(project.update(cx, |s, _| s.redo_step().is_none()));
}

#[gpui::test]
fn corrections_right_after_each_other_are_all_kept(cx: &mut TestAppContext) {
    let project = Project::open(cx);
    project.correct(1, "Eins", cx);
    project.correct(2, "zwei", cx);
    project.correct(3, "drei", cx);
    project.correct(1, "Uno", cx);
    assert!(!project.update(cx, |s, _| s.can_close()));
    cx.run_until_parked();
    assert_eq!(texts(&project.read()), "Uno zwei drei");
    assert!(project.update(cx, |s, _| s.can_close()));

    let same = |t: &mut Transcript| es_studio::correct(t, word(1), "Uno").unwrap();
    let done = project.update(cx, |s, cx| s.correct("Correct".into(), same, cx));
    assert_eq!(done, Ok(false), "no step for a word that stays as it is");
}

#[gpui::test]
fn a_correction_while_the_file_is_lent_joins_what_its_borrower_wrote(cx: &mut TestAppContext) {
    let project = Project::open(cx);
    let lending = project.update(cx, |s, cx| s.lend(cx));
    cx.run_until_parked();
    let file = lending.now_or_never().unwrap().unwrap();
    let read_before = project.read();
    project.correct(2, "zwei", cx);
    project.mark("meanwhile", cx);
    cx.run_until_parked();
    assert_eq!(texts(&project.read()), "one two three", "the file is away");

    let mut theirs = project.read();
    es_studio::correct(&mut theirs, word(3), "drei").unwrap();
    file.write_transcript(&theirs).unwrap();
    project.update(cx, |s, cx| s.give_back(file, cx));
    cx.run_until_parked();
    assert_eq!(texts(&project.read()), "one zwei drei");
    assert!(project.update(cx, |s, _| s.can_close()));

    let shown = project.update(cx, |s, _| s.heard(Some(read_before)));
    let shown = texts(&shown.unwrap());
    assert_eq!(shown, "one zwei three", "a read from before the write");
}

#[gpui::test]
fn closing_right_after_a_correction_writes_it_first(cx: &mut TestAppContext) {
    let project = Project::open(cx);
    project.correct(1, "Uno", cx);
    assert_eq!(project.close(cx), Closing::Go);
    assert_eq!(texts(&project.read()), "Uno two three");
}

#[gpui::test]
fn a_correction_that_cannot_be_written_is_not_left_behind_in_silence(cx: &mut TestAppContext) {
    let project = Project::open(cx);
    project.allow_writing(false);
    project.correct(1, "Uno", cx);
    cx.run_until_parked();
    let state = project.update(cx, |s, _| s.save_state().unwrap().clone());
    assert!(matches!(state, SaveState::Failed(_)), "{state:?}");
    assert!(matches!(project.close(cx), Closing::Ask(_)));
    project.allow_writing(true);
    assert_eq!(project.close(cx), Closing::Go);
    assert_eq!(texts(&project.read()), "Uno two three");
}

#[gpui::test]
fn a_correction_made_in_a_conflict_is_kept_with_either_answer(cx: &mut TestAppContext) {
    for takes_theirs in [true, false] {
        let project = Project::open(cx);
        let mut theirs = document(project.dir.path());
        theirs.rev += 5;
        let envelope = es_model::Envelope::new(es_model::FormatKind::Edit, &theirs);
        let text = serde_json::to_string(&envelope).unwrap();
        fs::write(project.dir.path().join("edit.json"), text).unwrap();
        project.mark("mine", cx);
        project.update(cx, |s, cx| s.save_now(cx));
        cx.run_until_parked();
        let state = project.update(cx, |s, _| s.save_state().unwrap().clone());
        assert_eq!(state, SaveState::Conflict);
        project.correct(1, "Uno", cx);
        project.update(cx, |s, cx| match takes_theirs {
            true => s.take_theirs(cx),
            false => s.keep_mine(cx),
        });
        cx.run_until_parked();
        assert_eq!(texts(&project.read()), "Uno two three", "{takes_theirs}");
        assert!(project.update(cx, |s, _| s.can_close()));
    }
}
