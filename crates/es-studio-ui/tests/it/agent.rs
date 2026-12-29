use crate::recording::Recording;
use crate::session::mark;
use crate::studio::{Studio, gpu};
use es_studio_ui::window::{AGENT_LINE, AgentRefused, Answer, Fix};
use es_studio_ui::{AgentChange, AgentWork, SaveState};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

impl Studio {
    fn work(&mut self) -> Result<AgentWork, AgentRefused> {
        self.update(|this, _, cx| this.agent_may_change(cx))
    }

    fn take(&mut self, work: AgentWork, change: AgentChange) -> Result<(), AgentRefused> {
        self.update(|this, _, cx| this.take_from_agent(work, change, cx))
    }

    fn agent_marks(&mut self, name: &str) {
        let mut work = self.work().unwrap();
        work.apply(&mark(name)).unwrap();
        self.take(work, AgentChange::Edit).unwrap();
    }

    fn names(&mut self) -> Vec<String> {
        let document = self.session(|s, _| s.document().unwrap().clone());
        document.markers.iter().map(|m| m.name.clone()).collect()
    }

    fn says_agent(&mut self) -> bool {
        self.update(|this, _, cx| this.says_agent_changed(cx))
    }

    fn take_back(&mut self) {
        self.update(|this, _, cx| this.fix(Fix::TakeBack, cx));
    }
}

#[test]
fn the_line_takes_back_what_the_agent_did_last() {
    needs_gpu!("the_line_takes_back_what_the_agent_did_last");
    let mut studio = Studio::open(&Recording::new());
    studio.mark("mine");
    studio.agent_marks("a");
    assert!(studio.says_agent());
    studio.take_back();
    assert_eq!(studio.names(), ["mine"]);
    assert!(!studio.says_agent());
    studio.take_back();
    assert_eq!(studio.names(), ["mine"], "never the user's own");

    studio.agent_marks("b");
    studio.agent_marks("c");
    let mut work = studio.work().unwrap();
    assert_eq!(work.can_undo, 2);
    work.editor.undo();
    work.editor.undo();
    studio.take(work, AgentChange::Undo(2)).unwrap();
    assert_eq!(studio.names(), ["mine"]);
    studio.take_back();
    assert_eq!(studio.names(), ["mine", "b", "c"]);

    studio.agent_marks("d");
    studio.pass(AGENT_LINE);
    assert!(!studio.says_agent(), "it goes by itself");
    studio.end();
}

#[test]
fn an_agent_waits_for_a_drag() {
    needs_gpu!("an_agent_waits_for_a_drag");
    let mut studio = Studio::open(&Recording::new());
    let early = studio.work().unwrap();
    let at = studio.on_the_bar(0.3);
    studio.press(at);
    assert_eq!(studio.work().err(), Some(AgentRefused::Busy));
    let taken = studio.take(early, AgentChange::Edit);
    assert_eq!(taken, Err(AgentRefused::Busy), "work begun before it too");
    studio.release(at);
    studio.agent_marks("a");
    assert_eq!(studio.names(), ["a"]);
    studio.end();
}

#[test]
fn an_edit_of_the_user_in_between_wins() {
    needs_gpu!("an_edit_of_the_user_in_between_wins");
    let mut studio = Studio::open(&Recording::new());
    let mut work = studio.work().unwrap();
    work.apply(&mark("theirs")).unwrap();
    studio.mark("mine");
    let taken = studio.take(work, AgentChange::Edit);
    assert_eq!(taken, Err(AgentRefused::Changed));
    assert_eq!(studio.names(), ["mine"]);
    studio.end();
}

#[test]
fn a_window_that_cannot_save_takes_no_edit() {
    needs_gpu!("a_window_that_cannot_save_takes_no_edit");
    let recording = Recording::new();
    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    assert_eq!(studio.work().err(), Some(AgentRefused::NotEditable));
    drop(agent);
    studio.update(|this, _, cx| this.fix(Fix::OpenAgain, cx));
    studio.make_conflict(&recording);
    let state = studio.session(|s, _| s.save_state().cloned());
    assert_eq!(state, Some(SaveState::Conflict));
    assert_eq!(studio.work().err(), Some(AgentRefused::NotEditable));
    studio.update(|this, _, cx| this.fix(Fix::KeepMine, cx));
    let work = studio.work().unwrap();
    let closing = studio.update(|this, _, cx| this.request_close(cx));
    let taken = studio.take(work, AgentChange::Edit);
    assert_eq!(
        taken,
        Err(AgentRefused::Busy),
        "it was saved for the last time"
    );
    drop(closing);
}

#[test]
fn a_window_closed_without_saving_takes_no_edit() {
    needs_gpu!("a_window_closed_without_saving_takes_no_edit");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    recording.allow_writing(false);
    studio.mark("mine");
    let closing = studio.update(|this, _, cx| this.request_close(cx));
    assert_eq!(studio.work().err(), Some(AgentRefused::Busy), "it asks");
    let refused = studio.update(|this, _, cx| {
        this.answer(Answer::CloseAnyway, cx);
        this.agent_may_change(cx).err()
    });
    assert_eq!(refused, Some(AgentRefused::Busy));
    recording.allow_writing(true);
    drop(closing);
}
