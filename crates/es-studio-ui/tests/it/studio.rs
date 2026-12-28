use crate::recording::Recording;
use crate::session::mark;
use es_compose::{ComposeError, Compositor};
use es_engine::player::Output;
use es_model::studio::{SourceId, Ticks};
use es_studio::ops::{Batch, DeleteClip, MarkerAdd, Moment, Op};
use es_studio_ui::Export;
use es_studio_ui::inspector::Inspector;
use es_studio_ui::keys::bind;
use es_studio_ui::playback::Playback;
use es_studio_ui::timeline::Timeline;
use es_studio_ui::window::StudioWindow;
use es_studio_ui::{AUTOSAVE_DELAY, SaveState, State, StudioSession};
use es_testkit::Headless;
use es_ui::tokens::ThemeMode;
use gpui::{
    App, AppContext, Context, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta,
    ScrollEvent, Window, point,
};
use gpui_component::Root;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

pub struct Studio {
    pub app: Headless<Root>,
    pub window: Entity<StudioWindow>,
}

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

pub fn marker_at(second: f64, name: &str) -> Op {
    let source: SourceId = "src_1".parse().unwrap();
    let time = Moment {
        source: source.into(),
        at: Ticks::from_seconds(second).unwrap(),
    };
    Op::from(MarkerAdd {
        time,
        name: name.into(),
        r#as: None,
    })
}

impl Studio {
    pub fn start(recording: &Recording, mode: ThemeMode, width: f32, height: f32) -> Studio {
        let (dir, paths) = (recording.dir.clone(), recording.paths());
        let slot: Rc<RefCell<Option<Entity<StudioWindow>>>> = Rc::default();
        let out = slot.clone();
        let app = Headless::open(
            es_ui::assets::Assets,
            move |cx| {
                es_ui::init(cx);
                es_ui::theme::set_mode(mode, cx);
                bind(cx, &BTreeMap::new());
            },
            width,
            height,
            move |window, cx| {
                let studio =
                    cx.new(|cx| StudioWindow::open(dir, paths, Output::Silent, window, cx));
                *out.borrow_mut() = Some(studio.clone());
                cx.new(|cx| Root::new(studio, window, cx))
            },
        );
        let window = slot.borrow_mut().take().unwrap();
        Studio { app, window }
    }

    pub fn open(recording: &Recording) -> Studio {
        let mut studio = Studio::start(recording, ThemeMode::Dark, 1100., 720.);
        studio.wait_for_picture();
        studio
    }

    pub fn wait_for_picture(&mut self) {
        let window = self.window.clone();
        self.app.until("a picture", |cx| {
            window.read(cx).canvas().read(cx).picture().is_some()
        });
        self.pass(Duration::from_secs(1));
    }

    pub fn update<R>(
        &mut self,
        f: impl FnOnce(&mut StudioWindow, &mut Window, &mut Context<StudioWindow>) -> R,
    ) -> R {
        let (handle, window) = (self.app.window.into(), self.window.clone());
        let result = self
            .app
            .cx
            .update_window(handle, |_, w, cx| {
                window.update(cx, |this, cx| f(this, w, cx))
            })
            .unwrap();
        self.app.settle();
        result
    }

    pub fn session<R>(
        &mut self,
        f: impl FnOnce(&mut StudioSession, &mut Context<StudioSession>) -> R,
    ) -> R {
        self.update(|this, _, cx| this.session().clone().update(cx, f))
    }

    pub fn playback<R>(&mut self, f: impl FnOnce(&Playback, &App) -> R) -> R {
        self.update(|this, _, cx| f(this.playback().read(cx), cx))
    }

    pub fn export<R>(
        &mut self,
        f: impl FnOnce(&mut Export, &mut Window, &mut Context<Export>) -> R,
    ) -> R {
        self.update(|this, window, cx| {
            let export = this.export().clone();
            export.update(cx, |export, cx| f(export, window, cx))
        })
    }

    pub fn inspector<R>(
        &mut self,
        f: impl FnOnce(&mut Inspector, &mut Window, &mut Context<Inspector>) -> R,
    ) -> R {
        self.update(|this, window, cx| {
            let inspector = this.inspector().clone();
            inspector.update(cx, |inspector, cx| f(inspector, window, cx))
        })
    }

    pub fn state(&mut self) -> State {
        self.session(|s, _| s.state().clone())
    }

    pub fn until(&mut self, what: &str, done: impl Fn(&Playback) -> bool) {
        let window = self.window.clone();
        self.app
            .until(what, |cx| done(window.read(cx).playback().read(cx)));
    }

    pub fn until_shown(&mut self, frame: i64) {
        self.until(&format!("frame {frame}"), |p| {
            p.shown().is_some_and(|s| s.frame == frame && s.exact)
        });
    }

    pub fn pass(&mut self, time: Duration) {
        self.app.cx.advance_clock(time);
        self.app.settle();
    }

    pub fn is_open(&mut self) -> bool {
        let handle = self.app.window.into();
        self.app.cx.update_window(handle, |_, _, _| ()).is_ok()
    }

    pub fn send(&mut self, event: PlatformInput) {
        let handle = self.app.window.into();
        let _ = self
            .app
            .cx
            .update_window(handle, |_, window, cx| window.dispatch_event(event, cx));
        self.app.settle();
    }

    pub fn key(&mut self, key: &'static str) {
        self.key_down(key);
        self.send(PlatformInput::KeyUp(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        }));
    }

    pub fn key_down(&mut self, key: &'static str) {
        self.send(PlatformInput::KeyDown(KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        }));
    }

    /// As a keyboard sends it: a key that nothing is bound to goes on as text.
    pub fn type_key(&mut self, key: &'static str) {
        let (handle, keystroke) = (self.app.window.into(), Keystroke::parse(key).unwrap());
        let _ = self.app.cx.update_window(handle, |_, window, cx| {
            window.dispatch_keystroke(keystroke, cx)
        });
        self.app.settle();
    }

    pub fn click(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers,
        }));
        let button = MouseButton::Left;
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }));
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count: 1,
        }));
    }

    pub fn wheel(&mut self, position: Point<Pixels>, lines: f32, modifiers: Modifiers) {
        self.send(PlatformInput::Scroll(ScrollEvent {
            position,
            delta: ScrollDelta::Lines(point(0., lines)),
            modifiers,
            ..Default::default()
        }));
    }

    pub fn timeline<R>(&mut self, f: impl FnOnce(&Timeline, &App) -> R) -> R {
        self.update(|this, _, cx| f(this.timeline().read(cx), cx))
    }

    pub fn wait_for_lanes(&mut self) {
        let window = self.window.clone();
        self.app.until("the lanes", |cx| {
            let drawn = window.read(cx).timeline().read(cx).drawn(cx);
            drawn.clips > 0 && !drawn.is_waiting
        });
    }

    pub fn apply(&mut self, ops: impl IntoIterator<Item = Op>) {
        self.session(|s, cx| s.apply(&Batch::new(ops), cx)).unwrap();
    }

    pub fn right_click(&mut self, position: Point<Pixels>) {
        self.move_to(position, false);
        let button = MouseButton::Right;
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        }));
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers: Default::default(),
            click_count: 1,
        }));
    }

    pub fn choices(&mut self) -> Vec<String> {
        self.timeline(|t, _| {
            let rows = t.menu_choices().iter().filter(|(_, is_on)| *is_on);
            rows.map(|(words, _)| words.to_string()).collect()
        })
    }

    pub fn pick(&mut self, words: &str) {
        let choices = self.choices();
        let at = choices.iter().position(|choice| choice == words);
        let at = at.unwrap_or_else(|| panic!("no {words} in {choices:?}"));
        // The first press lands on the first row, also when it cannot be chosen.
        let is_first_off = self.timeline(|t, _| t.menu_choices().first().is_some_and(|c| !c.1));
        for _ in 0..=at + usize::from(is_first_off) {
            self.key("down");
        }
        self.key("enter");
        assert!(!self.timeline(|t, _| t.has_menu()), "it closes");
    }

    pub fn hold(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: Some(MouseButton::Left),
            modifiers,
        }));
    }

    pub fn press(&mut self, position: Point<Pixels>) {
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        }));
    }

    pub fn move_to(&mut self, position: Point<Pixels>, pressed: bool) {
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: pressed.then_some(MouseButton::Left),
            modifiers: Default::default(),
        }));
    }

    pub fn release(&mut self, position: Point<Pixels>) {
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: Default::default(),
            click_count: 1,
        }));
    }

    pub fn on_the_bar(&mut self, along: f32) -> Point<Pixels> {
        let track = self.update(|this, _, cx| this.transport().read(cx).track());
        point(track.left() + track.size.width * along, track.center().y)
    }

    pub fn mark(&mut self, name: &str) {
        self.session(|s, cx| s.apply(&mark(name), cx)).unwrap();
    }

    pub fn make_conflict(&mut self, recording: &Recording) {
        let document = self.session(|s, _| s.document().unwrap().clone());
        let mut theirs = es_studio::ops::Editor::new((*document).clone()).unwrap();
        for name in ["theirs 1", "theirs 2", "theirs 3"] {
            theirs.apply(&mark(name)).unwrap();
        }
        recording.overwrite(theirs.document());
        self.mark("mine");
        self.pass(AUTOSAVE_DELAY);
        let state = self.session(|s, _| s.save_state().unwrap().clone());
        assert_eq!(state, SaveState::Conflict);
    }

    pub fn remove_every_clip(&mut self) {
        let clips = self.session(|s, _| s.document().unwrap().clips.clone());
        let ops = clips
            .iter()
            .map(|c| Op::from(DeleteClip { id: c.id.into() }));
        let batch = Batch {
            label: Some("Delete clip".into()),
            ..Batch::new(ops)
        };
        self.session(|s, cx| s.apply(&batch, cx)).unwrap();
    }

    /// The player's threads end before the test does.
    pub fn end(mut self) {
        if self.is_open() {
            self.update(|this, _, cx| this.request_close(cx).detach());
        }
        let Studio { app, window } = self;
        drop(window);
        drop(app);
    }
}
