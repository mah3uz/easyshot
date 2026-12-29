mod choose;
mod cut;
mod edit;
mod find;
mod text;
mod view;

pub(crate) use cut::cuts;
pub use text::Text;
pub(crate) use text::{WordRun, frame_from};

use crate::playback::{Playback, PlaybackEvent};
use crate::session::MOVES_WORDS;
use crate::strings::fl;
use crate::{State, StudioEvent, StudioSession};
use edit::Typing;
use es_engine::player::Seek;
use es_studio::ops::Batch;
use es_ui::components::OpenMenu;
use find::Find;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, ListAlignment, ListOffset, ListScrollEvent,
    ListState, Pixels, SharedString, Subscription, Window, px,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

const BEYOND_THE_VIEW: Pixels = px(200.);
const ROOM_AROUND: Pixels = px(24.);

type Places = Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>;

pub struct Script {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    text: Text,
    is_old: bool,
    list: ListState,
    places: Places,
    focus: FocusHandle,
    spoken: Option<usize>,
    was_playing: bool,
    follows: bool,
    to_show: Option<usize>,
    anchor: usize,
    head: usize,
    has_chosen: bool,
    press: Option<choose::Press>,
    typing: Option<Typing>,
    find: Find,
    menu: Option<(OpenMenu, Vec<(SharedString, bool)>)>,
    _subscriptions: Vec<Subscription>,
}

impl Script {
    pub(in crate::inspector) fn new(
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| {
                match event {
                    StudioEvent::DocumentChanged(changes) => {
                        this.is_old |= changes.intersects(MOVES_WORDS);
                    }
                    StudioEvent::StateChanged => {}
                    _ => return,
                }
                cx.notify();
            }),
            cx.subscribe(&playback, |this, _, event: &PlaybackEvent, cx| {
                if *event == PlaybackEvent::RecordsRead {
                    this.is_old = true;
                    cx.notify();
                } else if !this.is_old {
                    this.follow(cx);
                }
            }),
        ];
        let (find, typed) = Find::new(window, cx);
        subscriptions.extend(typed);
        let list = ListState::new(0, ListAlignment::Top, BEYOND_THE_VIEW);
        let this = cx.weak_entity();
        list.set_scroll_handler(move |event: &ListScrollEvent, _, cx| {
            let seen = event.visible_range.clone();
            let _ = this.update(cx, |this, _| {
                let spoken = this.spoken.map(|word| this.text.paragraph_of(word));
                this.follows = spoken.is_some_and(|paragraph| seen.contains(&paragraph));
                this.to_show = None;
            });
        });
        Script {
            session,
            playback,
            text: Text::default(),
            is_old: true,
            list,
            places: Places::default(),
            focus: cx.focus_handle().tab_stop(true),
            spoken: None,
            was_playing: false,
            follows: true,
            to_show: None,
            anchor: 0,
            head: 0,
            has_chosen: false,
            press: None,
            typing: None,
            find,
            menu: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn text(&self) -> &Text {
        &self.text
    }

    pub fn list(&self) -> &ListState {
        &self.list
    }

    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn place_of(&self, word: usize) -> Option<Bounds<Pixels>> {
        self.places.borrow().get(&word).copied()
    }

    pub fn words_drawn(&self) -> usize {
        self.places.borrow().len()
    }

    pub fn spoken(&self) -> Option<usize> {
        self.spoken
    }

    pub fn menu_choices(&self) -> &[(SharedString, bool)] {
        self.menu.as_ref().map_or(&[], |(_, choices)| choices)
    }

    fn can_edit(&self, cx: &App) -> bool {
        *self.session.read(cx).state() == State::Ready
    }

    /// Before the places of words are used: a change made just now may have moved them.
    fn read_again(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.is_old) {
            return;
        }
        let session = self.session.read(cx);
        let text = match (session.document(), session.transcript()) {
            (Some(document), Some(transcript)) => Text::new(document, transcript),
            _ => Text::default(),
        };
        let (old, new) = text.changed_from(&self.text);
        if !old.is_empty() || new > 0 {
            self.list.splice(old, new);
        }
        let is_same = text.is_same_words(&self.text);
        self.text = text;
        if !is_same {
            let last = self.text.words.len().saturating_sub(1);
            self.head = self.head.min(last);
            self.anchor = self.head;
            self.has_chosen = false;
            self.press = None;
            self.places.borrow_mut().clear();
            self.find_typed_words(cx);
        }
        self.look_for_places(cx);
        self.spoken = self.spoken_now(cx);
    }

    fn spoken_now(&self, cx: &App) -> Option<usize> {
        self.text.spoken_at(self.playback.read(cx).time(cx))
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let is_playing = self.playback.read(cx).is_playing();
        let has_started = is_playing && !std::mem::replace(&mut self.was_playing, is_playing);
        self.follows |= has_started;
        let spoken = self.spoken_now(cx);
        if spoken == self.spoken && !has_started {
            return;
        }
        self.spoken = spoken;
        if self.follows && self.press.is_none() {
            self.to_show = spoken.or(self.to_show);
        }
        cx.notify();
    }

    fn bring_into_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(word) = self.to_show.take_if(|word| *word < self.text.words.len()) else {
            return;
        };
        let view = self.list.viewport_bounds();
        match self.place_of(word) {
            Some(place) if place.top() < view.top() => {
                self.list.scroll_by(place.top() - view.top() - ROOM_AROUND);
            }
            Some(place) if place.bottom() > view.bottom() => {
                // Further than needed, so that what is said next is in view as well.
                self.list.scroll_by(place.top() - view.top() - ROOM_AROUND);
            }
            Some(_) => {}
            None => {
                self.list.scroll_to(ListOffset {
                    item_ix: self.text.paragraph_of(word),
                    offset_in_item: px(0.),
                });
                self.to_show = Some(word);
                self.look_once_more(window, cx);
            }
        }
    }

    fn look_once_more(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, _, cx| {
            if this
                .to_show
                .is_some_and(|word| this.place_of(word).is_none())
            {
                this.to_show = None;
            }
            cx.notify();
        });
    }

    fn go_to(&mut self, word: usize, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document();
        let (Some(word), Some(document)) = (self.text.words.get(word), document) else {
            return;
        };
        let frame = frame_from(document.fps, word.start);
        self.follows = true;
        self.playback
            .update(cx, |playback, cx| playback.seek(frame, Seek::Exact, cx));
    }

    pub fn cut_chosen(&mut self, cx: &mut Context<Self>) {
        self.read_again(cx);
        let Some(chosen) = self.chosen().filter(|_| self.can_edit(cx)) else {
            return;
        };
        let session = self.session.read(cx);
        let (Some(document), Some(transcript)) = (session.document(), session.transcript()) else {
            return;
        };
        let places = self.text.places(chosen.clone()).collect();
        let cuts = cuts(document, transcript, &self.text, &places);
        if cuts.is_empty() {
            return;
        }
        let batch = Batch {
            label: Some(fl!("studio-step-words-cut", words = chosen.len())),
            ..Batch::cutting(document, &cuts)
        };
        let done = self.session.update(cx, |s, cx| s.apply(&batch, cx));
        if let Err(error) = done {
            tracing::warn!(%error, "the words were not cut");
            return;
        }
        self.head = chosen.start;
        self.is_old = true;
        self.read_again(cx);
        cx.notify();
    }

    pub(crate) fn choose_run(&mut self, run: &WordRun, cx: &mut Context<Self>) {
        self.read_again(cx);
        if let Some(words) = self.text.words_of(run) {
            self.keep_typed(cx);
            (self.anchor, self.head) = (words.start, words.end - 1);
            self.has_chosen = true;
            self.to_show = Some(words.start);
            cx.notify();
        }
    }

    pub fn chosen(&self) -> Option<Range<usize>> {
        let first = self.anchor.min(self.head);
        let last = self.anchor.max(self.head);
        (self.has_chosen && last < self.text.words.len()).then_some(first..last + 1)
    }
}
