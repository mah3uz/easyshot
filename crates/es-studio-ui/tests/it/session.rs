use crate::recording::{Recording, fixture};
use es_model::studio::{EditDocument, IdCounter, MarkerId, SourceId};
use es_project::HeldBy;
use es_studio::ops::{Batch, MarkerAdd, Moment, MonoSet, Op};
use es_studio_ui::{
    AUTOSAVE_DELAY, Changes, Closing, EditError, Item, ReadOnly, SaveState, State, StudioEvent,
    StudioSession,
};
use futures::FutureExt;
use gpui::{AppContext, Context, Entity, Subscription, TestAppContext};
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

struct Studio {
    session: Entity<StudioSession>,
    events: Rc<RefCell<Vec<StudioEvent>>>,
    _subscription: Subscription,
}

impl Studio {
    fn start(recording: &Recording, cx: &mut TestAppContext) -> Studio {
        let (dir, paths) = (recording.dir.clone(), recording.paths());
        let session = cx.new(|cx| StudioSession::open(dir, paths, cx));
        let events = Rc::new(RefCell::new(Vec::new()));
        let seen = events.clone();
        let subscription = cx.update(|cx| {
            cx.subscribe(&session, move |_, event: &StudioEvent, _| {
                seen.borrow_mut().push(event.clone());
            })
        });
        Studio {
            session,
            events,
            _subscription: subscription,
        }
    }

    fn open(recording: &Recording, cx: &mut TestAppContext) -> Studio {
        let studio = Studio::start(recording, cx);
        cx.run_until_parked();
        assert_eq!(studio.state(cx), State::Ready);
        studio.events.borrow_mut().clear();
        studio
    }

    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut StudioSession, &mut Context<StudioSession>) -> R,
    ) -> R {
        self.session.update(cx, f)
    }

    fn state(&self, cx: &mut TestAppContext) -> State {
        self.update(cx, |s, _| s.state().clone())
    }

    fn save_state(&self, cx: &mut TestAppContext) -> SaveState {
        self.update(cx, |s, _| s.save_state().unwrap().clone())
    }

    fn document(&self, cx: &mut TestAppContext) -> Arc<EditDocument> {
        self.update(cx, |s, _| s.document().unwrap().clone())
    }

    fn mark(&self, name: &str, cx: &mut TestAppContext) {
        self.update(cx, |s, cx| s.apply(&mark(name), cx)).unwrap();
    }

    fn undo_label(&self, cx: &mut TestAppContext) -> Option<String> {
        self.update(cx, |s, _| s.undo_step().and_then(|step| step.label.clone()))
    }

    fn events(&self) -> Vec<StudioEvent> {
        self.events.take()
    }

    /// GPUI lets go of an entity only when the next update ends.
    fn drop(self, cx: &mut TestAppContext) {
        drop(self);
        cx.update(|_| {});
        cx.run_until_parked();
    }

    fn close(&self, cx: &mut TestAppContext) -> Closing {
        let closing = self.update(cx, |s, cx| s.close(cx));
        cx.run_until_parked();
        closing.now_or_never().expect("closing is stuck")
    }
}

pub fn mark(name: &str) -> Batch {
    let source: SourceId = "src_1".parse().unwrap();
    let add = MarkerAdd {
        time: Moment {
            source: source.into(),
            at: es_model::studio::Ticks::ZERO,
        },
        name: name.into(),
        r#as: None,
    };
    Batch {
        label: Some(name.into()),
        ..Batch::new([Op::from(add)])
    }
}

fn names(doc: &EditDocument) -> Vec<&str> {
    doc.markers.iter().map(|m| m.name.as_str()).collect()
}

fn wait(more_millis: u64, cx: &mut TestAppContext) {
    cx.executor()
        .advance_clock(AUTOSAVE_DELAY + Duration::from_millis(more_millis));
    cx.run_until_parked();
}

fn make_conflict(recording: &Recording, cx: &mut TestAppContext) -> Studio {
    let studio = Studio::open(recording, cx);
    let mut theirs = es_studio::ops::Editor::new((*studio.document(cx)).clone()).unwrap();
    for name in ["theirs 1", "theirs 2", "theirs 3"] {
        theirs.apply(&mark(name)).unwrap();
    }
    recording.overwrite(theirs.document());
    studio.mark("mine", cx);
    wait(0, cx);
    assert_eq!(studio.save_state(cx), SaveState::Conflict);
    assert_eq!(recording.on_disk().as_ref(), Some(theirs.document()));
    studio
}

#[gpui::test]
fn opening_is_off_the_ui_thread_and_takes_the_lock_without_writing(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::start(&recording, cx);
    assert_eq!(studio.state(cx), State::Opening);
    assert!(!recording.is_locked());
    cx.run_until_parked();
    assert_eq!(studio.state(cx), State::Ready);
    assert!(recording.is_locked());
    assert_eq!(recording.on_disk(), None);
    assert!(studio.events().contains(&StudioEvent::StateChanged));
}

#[gpui::test]
fn a_drag_is_one_undo_step(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    let drag = |name: &str, cx: &mut TestAppContext| {
        studio.update(cx, |s, cx| s.drag(&mark(name), cx)).unwrap();
    };
    studio.mark("before", cx);
    for name in ["a", "b", "c"] {
        drag(name, cx);
    }
    assert_eq!(names(&studio.document(cx)), ["before", "c"]);
    studio.update(cx, |s, _| s.end_drag());
    drag("next drag", cx);
    assert_eq!(names(&studio.document(cx)), ["before", "c", "next drag"]);
    studio.mark("after", cx);
    drag("third drag", cx);

    let undo = |cx: &mut TestAppContext| studio.update(cx, |s, cx| s.undo(cx)).unwrap();
    assert_eq!(studio.undo_label(cx).as_deref(), Some("third drag"));
    undo(cx);
    undo(cx);
    assert_eq!(studio.undo_label(cx).as_deref(), Some("next drag"));
    undo(cx);
    assert_eq!(names(&studio.document(cx)), ["before", "c"]);
    undo(cx);
    assert_eq!(names(&studio.document(cx)), ["before"]);
    drag("after undo", cx);
    assert_eq!(names(&studio.document(cx)), ["before", "after undo"]);
    undo(cx);
    studio.update(cx, |s, cx| s.redo(cx)).unwrap();
    assert_eq!(names(&studio.document(cx)), ["before", "after undo"]);
}

#[gpui::test]
fn each_change_makes_one_document_and_says_what_changed(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    let before = studio.document(cx);
    assert!(Arc::ptr_eq(&before, &studio.document(cx)));
    studio.mark("a", cx);
    assert_eq!(names(&before), [""; 0]);
    assert!(
        studio
            .events()
            .contains(&StudioEvent::DocumentChanged(Changes::MARKERS))
    );
    let mono = Batch::new([Op::from(MonoSet { enabled: true })]);
    studio.update(cx, |s, cx| s.apply(&mono, cx)).unwrap();
    assert_eq!(
        studio.events(),
        [StudioEvent::DocumentChanged(Changes::AUDIO)]
    );
    studio.update(cx, |s, cx| s.undo(cx)).unwrap();
    assert_eq!(
        studio.events(),
        [StudioEvent::DocumentChanged(Changes::AUDIO)]
    );
    let refused = studio.update(cx, |s, cx| s.apply(&Batch::default(), cx));
    assert!(matches!(refused, Err(EditError::Refused(_))));
    assert_eq!(studio.events(), []);
}

#[gpui::test]
fn a_selected_item_is_dropped_when_it_is_gone(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    let clip = Item::Clip(studio.document(cx).clips[0].id);
    studio.mark("a", cx);
    let marker = Item::Marker(studio.document(cx).markers[0].id);
    let gone = Item::Marker("marker_99".parse::<MarkerId>().unwrap());
    studio.events();
    studio.update(cx, |s, cx| s.select([clip, marker, gone], cx));
    assert_eq!(studio.events(), [StudioEvent::SelectionChanged]);
    let selected = |cx: &mut TestAppContext| -> Vec<Item> {
        studio.update(cx, |s, _| s.selection().iter().copied().collect())
    };
    assert_eq!(selected(cx), [clip, marker]);
    studio.update(cx, |s, cx| s.undo(cx)).unwrap();
    assert_eq!(selected(cx), [clip]);
    assert!(studio.events().contains(&StudioEvent::SelectionChanged));
    studio.update(cx, |s, cx| s.redo(cx)).unwrap();
    assert_eq!(selected(cx), [clip]);
}

#[gpui::test]
fn edits_are_saved_two_seconds_after_the_last_one(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    studio.mark("a", cx);
    cx.executor().advance_clock(Duration::from_millis(1500));
    studio.mark("b", cx);
    cx.executor().advance_clock(Duration::from_millis(1900));
    cx.run_until_parked();
    assert_eq!(recording.on_disk(), None);
    assert_eq!(studio.save_state(cx), SaveState::Unsaved);
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(studio.save_state(cx), SaveState::Saved);
    assert_eq!(recording.on_disk().unwrap(), *studio.document(cx));
}

#[gpui::test]
fn saving_does_not_need_the_ui_thread(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    studio.mark("a", cx);
    studio.update(cx, |s, cx| s.save_now(cx));
    assert_eq!(recording.on_disk(), None);
    assert_eq!(studio.save_state(cx), SaveState::Saving);
    let executor = cx.executor();
    let dispatcher = executor.dispatcher().as_test().unwrap();
    while dispatcher.tick(true) {}
    assert_eq!(recording.on_disk().unwrap(), *studio.document(cx));
    assert_eq!(studio.save_state(cx), SaveState::Saving);
}

#[gpui::test]
fn an_edit_made_during_a_save_is_saved_after_it(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    studio.mark("a", cx);
    studio.update(cx, |s, cx| s.save_now(cx));
    studio.mark("b", cx);
    assert_eq!(studio.save_state(cx), SaveState::Saving);
    cx.run_until_parked();
    assert_eq!(names(&recording.on_disk().unwrap()), ["a"]);
    assert_eq!(studio.save_state(cx), SaveState::Unsaved);
    wait(0, cx);
    assert_eq!(names(&recording.on_disk().unwrap()), ["a", "b"]);

    studio.mark("c", cx);
    studio.update(cx, |s, cx| s.save_now(cx));
    studio.mark("d", cx);
    studio.update(cx, |s, cx| s.save_now(cx));
    cx.run_until_parked();
    assert_eq!(names(&recording.on_disk().unwrap()), ["a", "b", "c", "d"]);
    assert_eq!(studio.save_state(cx), SaveState::Saved);
}

#[gpui::test]
fn a_failed_save_keeps_the_edits_and_is_tried_again(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    studio.mark("a", cx);
    recording.allow_writing(false);
    wait(0, cx);
    let SaveState::Failed(why) = studio.save_state(cx) else {
        panic!("a save into a folder that cannot be written went well");
    };
    assert!(why.starts_with("Your changes are not saved."), "{why}");
    assert!(studio.events().contains(&StudioEvent::Problem(why)));
    assert_eq!(names(&studio.document(cx)), ["a"]);

    wait(60_000, cx);
    assert_eq!(studio.events(), []);
    studio.mark("b", cx);
    assert!(matches!(studio.save_state(cx), SaveState::Failed(_)));
    recording.allow_writing(true);
    wait(0, cx);
    assert_eq!(studio.save_state(cx), SaveState::Saved);
    assert_eq!(names(&recording.on_disk().unwrap()), ["a", "b"]);

    recording.allow_writing(false);
    studio.mark("c", cx);
    wait(0, cx);
    recording.allow_writing(true);
    studio.update(cx, |s, cx| s.save_now(cx));
    cx.run_until_parked();
    assert_eq!(names(&recording.on_disk().unwrap()), ["a", "b", "c"]);
}

#[gpui::test]
fn in_a_conflict_nothing_is_written_until_the_user_decides(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = make_conflict(&recording, cx);
    let theirs = recording.text();
    studio.mark("mine too", cx);
    wait(0, cx);
    studio.update(cx, |s, cx| s.save_now(cx));
    cx.run_until_parked();
    assert_eq!(studio.close(cx), Closing::Ask(SaveState::Conflict));
    assert_eq!(recording.text(), theirs);
    assert_eq!(names(&studio.document(cx)), ["mine", "mine too"]);
}

#[gpui::test]
fn a_conflict_can_end_with_their_edits(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = make_conflict(&recording, cx);
    let theirs = recording.text();
    studio.update(cx, |s, cx| {
        s.take_theirs(cx);
        assert_eq!(s.apply(&mark("lost"), cx), Err(EditError::NotEditable));
    });
    cx.run_until_parked();
    assert_eq!(studio.save_state(cx), SaveState::Saved);
    assert_eq!(
        names(&studio.document(cx)),
        ["theirs 1", "theirs 2", "theirs 3"]
    );
    assert_eq!(studio.undo_label(cx), None);
    assert_eq!(recording.text(), theirs);
    assert!(recording.is_locked());
    studio.mark("mine", cx);
    wait(0, cx);
    assert_eq!(recording.on_disk().unwrap(), *studio.document(cx));
}

#[gpui::test]
fn a_conflict_can_end_with_my_edits_as_a_new_rev(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = make_conflict(&recording, cx);
    let theirs = recording.on_disk().unwrap();
    studio.update(cx, |s, cx| {
        s.keep_mine(cx);
        s.apply(&mark("mine too"), cx).unwrap();
    });
    cx.run_until_parked();
    assert_eq!(studio.save_state(cx), SaveState::Saved);
    let saved = recording.on_disk().unwrap();
    assert_eq!(saved, *studio.document(cx));
    assert_eq!(names(&saved), ["mine", "mine too"]);
    assert!(saved.rev > theirs.rev);
    assert!(
        saved.next_id >= theirs.next_id,
        "an id they gave out is free again"
    );
    studio.update(cx, |s, cx| s.undo(cx)).unwrap();
    assert_eq!(names(&studio.document(cx)), ["mine"]);
}

#[gpui::test]
fn a_deleted_edit_file_is_a_conflict_too(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    for keep in [true, false] {
        studio.mark("a", cx);
        wait(0, cx);
        fs::remove_file(recording.dir.join("edit.json")).unwrap();
        studio.mark("b", cx);
        wait(0, cx);
        assert_eq!(studio.save_state(cx), SaveState::Conflict);
        assert_eq!(recording.on_disk(), None);
        studio.update(cx, |s, cx| {
            if keep {
                s.keep_mine(cx)
            } else {
                s.take_theirs(cx)
            }
        });
        cx.run_until_parked();
        assert_eq!(studio.save_state(cx), SaveState::Saved);
        let on_disk = recording.on_disk();
        assert_eq!(on_disk.as_ref().map(names), keep.then(|| vec!["a", "b"]));
    }
    assert_eq!(names(&studio.document(cx)), [""; 0]);
}

#[gpui::test]
fn a_file_neither_way_out_can_use_stays_a_conflict(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = make_conflict(&recording, cx);
    let mut last_rev = recording.on_disk().unwrap();
    last_rev.rev = IdCounter::MAX;
    recording.overwrite(&last_rev);
    let text = recording.text();
    for keep in [true, false] {
        studio.events();
        studio.update(cx, |s, cx| {
            if keep {
                s.keep_mine(cx)
            } else {
                s.take_theirs(cx)
            }
        });
        if !keep {
            fs::write(recording.dir.join("edit.json"), "{").unwrap();
        }
        cx.run_until_parked();
        assert_eq!(studio.save_state(cx), SaveState::Conflict);
        let problem = |e: &StudioEvent| matches!(e, StudioEvent::Problem(_));
        assert!(studio.events().iter().any(problem));
        assert_eq!(names(&studio.document(cx)), ["mine"]);
        if keep {
            assert_eq!(recording.text(), text);
        }
    }
    studio.mark("still editable", cx);
}

#[gpui::test]
fn a_project_held_elsewhere_is_read_only_until_it_is_free(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let mut agent = recording.agent();
    let studio = Studio::start(&recording, cx);
    cx.run_until_parked();
    let State::ReadOnly(why) = studio.state(cx) else {
        panic!("two writers at once");
    };
    let ReadOnly::Held(Some(holder)) = &why else {
        panic!("{why:?} does not say who");
    };
    assert_eq!(holder.by, HeldBy::Agent);
    assert_eq!(why.message(), "An agent is editing this video.");
    assert_eq!(studio.document(cx).clips.len(), 1);
    let refused = studio.update(cx, |s, cx| s.apply(&mark("a"), cx));
    assert_eq!(refused, Err(EditError::NotEditable));
    assert_eq!(studio.close(cx), Closing::Go);

    studio.update(cx, |s, cx| s.try_again(cx));
    cx.run_until_parked();
    assert!(matches!(studio.state(cx), State::ReadOnly(_)));

    agent.editor.apply(&mark("theirs")).unwrap();
    agent.file.save(agent.editor.document()).unwrap();
    drop(agent);
    studio.update(cx, |s, cx| s.try_again(cx));
    assert_eq!(studio.state(cx), State::Opening);
    cx.run_until_parked();
    assert_eq!(studio.state(cx), State::Ready);
    assert_eq!(names(&studio.document(cx)), ["theirs"]);
    studio.mark("mine", cx);
    wait(0, cx);
    assert_eq!(names(&recording.on_disk().unwrap()), ["theirs", "mine"]);
}

#[gpui::test]
fn a_newer_format_is_read_only_and_never_written(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let edit = recording.dir.join("edit.json");
    let readable = fixture("edit/v1.json").replace("\"version\": 1", "\"version\": 99");
    for (text, shown) in [(fixture("edit/newer.json"), false), (readable, true)] {
        fs::write(&edit, &text).unwrap();
        let studio = Studio::start(&recording, cx);
        cx.run_until_parked();
        assert_eq!(
            studio.state(cx),
            State::ReadOnly(ReadOnly::Newer {
                file: "edit.json",
                version: 99
            })
        );
        assert_eq!(studio.update(cx, |s, _| s.document().is_some()), shown);
        let refused = studio.update(cx, |s, cx| s.apply(&mark("a"), cx));
        assert_eq!(refused, Err(EditError::NotEditable));
        wait(0, cx);
        assert_eq!(recording.text(), text);
    }
}

#[gpui::test]
fn a_project_that_cannot_open_says_why_and_can_be_tried_again(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let (movie, away) = (
        recording.dir.join("screen.mkv"),
        recording.dir.join("away.mkv"),
    );
    fs::rename(&movie, &away).unwrap();
    let studio = Studio::start(&recording, cx);
    cx.run_until_parked();
    let State::Failed(why) = studio.state(cx) else {
        panic!("opened without a movie");
    };
    assert!(why.contains("screen.mkv"), "{why}");
    fs::rename(&away, &movie).unwrap();
    studio.update(cx, |s, cx| s.try_again(cx));
    cx.run_until_parked();
    assert_eq!(studio.state(cx), State::Ready);
}

#[gpui::test]
fn closing_saves_first(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    assert_eq!(studio.close(cx), Closing::Go);
    assert_eq!(recording.on_disk(), None);

    studio.mark("a", cx);
    studio.update(cx, |s, cx| s.save_now(cx));
    studio.mark("b", cx);
    assert!(!studio.update(cx, |s, _| s.can_close()));
    assert_eq!(studio.close(cx), Closing::Go);
    assert!(studio.update(cx, |s, _| s.can_close()));
    assert_eq!(names(&recording.on_disk().unwrap()), ["a", "b"]);
}

#[gpui::test]
fn closing_asks_when_the_save_fails_and_tries_again_when_asked_again(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    studio.mark("a", cx);
    recording.allow_writing(false);
    for _ in 0..2 {
        assert!(matches!(
            studio.close(cx),
            Closing::Ask(SaveState::Failed(_))
        ));
    }
    assert!(!studio.update(cx, |s, _| s.can_close()));
    recording.allow_writing(true);
    assert_eq!(studio.close(cx), Closing::Go);
    assert_eq!(names(&recording.on_disk().unwrap()), ["a"]);
}

#[gpui::test]
fn closing_waits_for_a_conflict_that_is_being_settled(cx: &mut TestAppContext) {
    let recording = Recording::new();
    for keep in [true, false] {
        let studio = make_conflict(&recording, cx);
        studio.update(cx, |s, cx| {
            if keep {
                s.keep_mine(cx)
            } else {
                s.take_theirs(cx)
            }
        });
        assert_eq!(studio.close(cx), Closing::Go);
        assert_eq!(recording.on_disk().unwrap(), *studio.document(cx));
        studio.drop(cx);
        fs::remove_file(recording.dir.join("edit.json")).unwrap();
    }
}

#[gpui::test(iterations = 10)]
fn the_lock_goes_with_the_session_after_a_save_that_has_started(cx: &mut TestAppContext) {
    let recording = Recording::new();
    let studio = Studio::open(&recording, cx);
    studio.mark("a", cx);
    studio.update(cx, |s, cx| s.save_now(cx));
    studio.drop(cx);
    assert!(!recording.is_locked());
    assert_eq!(names(&recording.on_disk().unwrap()), ["a"]);

    let studio = Studio::open(&recording, cx);
    studio.mark("not saved", cx);
    studio.drop(cx);
    wait(0, cx);
    assert!(!recording.is_locked());
    assert_eq!(names(&recording.on_disk().unwrap()), ["a"]);

    Studio::start(&recording, cx).drop(cx);
    assert!(!recording.is_locked());
}
