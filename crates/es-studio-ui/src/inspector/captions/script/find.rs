use super::Script;
use crate::strings::fl;
use es_model::studio::WordId;
use es_studio::{FindOptions, Match, find, replace};
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use std::collections::HashSet;
use std::ops::Range;

pub(super) struct Find {
    pub field: Entity<InputState>,
    pub with: Entity<InputState>,
    pub matches_case: bool,
    places: Vec<(Range<usize>, Match)>,
    pub found: HashSet<WordId>,
    at: Option<usize>,
}

impl Find {
    pub fn new(window: &mut Window, cx: &mut Context<Script>) -> (Find, [Subscription; 2]) {
        let mut field = |hint: String| cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let find = Find {
            field: field(fl!("studio-script-find")),
            with: field(fl!("studio-script-with")),
            matches_case: false,
            places: Vec::new(),
            found: HashSet::new(),
            at: None,
        };
        let typed = cx.subscribe(&find.field, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => this.look_from_here(cx),
            InputEvent::PressEnter { shift, .. } => this.go_to_place(!shift, cx),
            InputEvent::Blur | InputEvent::Focus => {}
        });
        let with = cx.subscribe(&find.with, |this, _, event: &InputEvent, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.replace_one(cx);
            }
        });
        (find, [typed, with])
    }
}

impl Script {
    pub fn find_field(&self) -> &Entity<InputState> {
        &self.find.field
    }

    pub fn replace_field(&self) -> &Entity<InputState> {
        &self.find.with
    }

    pub fn places_found(&self) -> (Option<usize>, usize) {
        let at = self.find.at.map(|at| at + 1);
        (at, self.find.places.len())
    }

    pub(super) fn wanted(&self, cx: &gpui::App) -> SharedString {
        self.find.field.read(cx).value()
    }

    /// Only what is in the video counts, since nobody could look at the rest.
    pub(super) fn look_for_places(&mut self, cx: &gpui::App) {
        let options = FindOptions {
            match_case: self.find.matches_case,
        };
        let wanted = self.wanted(cx);
        let transcript = self.session.read(cx).transcript();
        let found = transcript.map_or_else(Vec::new, |t| find(t, &wanted, options));
        let place = |found: Match| {
            let first = found.words.iter().find_map(|id| self.text.place(*id))?;
            let rest = self.text.words[first..].iter();
            let words = rest.take_while(|w| found.words.contains(&w.id)).count();
            Some((first..first + words, found))
        };
        let mut places: Vec<_> = found.into_iter().filter_map(place).collect();
        places.sort_by_key(|(words, _)| words.start);
        let ids = places.iter().flat_map(|(_, found)| &found.words);
        self.find.found = ids.copied().collect();
        self.find.places = places;
        let chosen = self.chosen();
        let mut places = self.find.places.iter();
        self.find.at = places.position(|(words, _)| Some(words) == chosen.as_ref());
    }

    fn show_place(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        self.find.at = at;
        if let Some((words, _)) = at.and_then(|at| self.find.places.get(at)) {
            (self.anchor, self.head) = (words.start, words.end - 1);
            self.has_chosen = true;
            self.follows = false;
            self.to_show = Some(words.start);
        }
        cx.notify();
    }

    fn first_place_from(&self, word: usize) -> Option<usize> {
        let mut places = self.find.places.iter();
        let next = places.position(|(words, _)| words.start >= word);
        next.or((!self.find.places.is_empty()).then_some(0))
    }

    fn look_from_here(&mut self, cx: &mut Context<Self>) {
        self.read_again(cx);
        self.look_for_places(cx);
        let from = self.anchor.min(self.head);
        self.has_chosen = false;
        self.show_place(self.first_place_from(from), cx);
    }

    pub fn match_case(&mut self, matches: bool, cx: &mut Context<Self>) {
        self.find.matches_case = matches;
        self.look_from_here(cx);
    }

    pub fn go_to_place(&mut self, is_next: bool, cx: &mut Context<Self>) {
        self.read_again(cx);
        let many = self.find.places.len();
        let to = match (self.find.at, is_next) {
            _ if many == 0 => None,
            (Some(at), true) => Some((at + 1) % many),
            (Some(at), false) => Some((at + many - 1) % many),
            (None, true) => self.first_place_from(self.head),
            (None, false) => {
                let mut places = self.find.places.iter();
                let before = places.rposition(|(words, _)| words.start < self.head);
                Some(before.unwrap_or(many - 1))
            }
        };
        self.show_place(to, cx);
    }

    pub fn replace_one(&mut self, cx: &mut Context<Self>) {
        self.read_again(cx);
        let Some((words, found)) = self
            .find
            .at
            .and_then(|at| self.find.places.get(at))
            .cloned()
        else {
            return self.go_to_place(true, cx);
        };
        let after = self.text.words.get(words.end).map(|w| (w.id, w.clip));
        self.replace(&[found], cx);
        let mut now = self.text.words.iter();
        let after = after.and_then(|after| now.position(|w| (w.id, w.clip) == after));
        self.show_place(self.first_place_from(after.unwrap_or(0)), cx);
    }

    pub fn replace_all(&mut self, cx: &mut Context<Self>) {
        self.read_again(cx);
        let places = self.find.places.iter();
        let found: Vec<Match> = places.map(|(_, found)| found.clone()).collect();
        self.replace(&found, cx);
        self.has_chosen = false;
        self.find.at = None;
        cx.notify();
    }

    fn replace(&mut self, found: &[Match], cx: &mut Context<Self>) {
        if found.is_empty() || !self.can_edit(cx) {
            return;
        }
        let with = self.find.with.read(cx).value();
        let label = fl!("studio-step-words-replace", places = found.len());
        self.correct(label, |t| replace(t, found, &with), cx);
        self.read_again(cx);
    }

    pub(in crate::inspector) fn start_finding(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.find.field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
    }

    pub(super) fn stop_finding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find
            .field
            .update(cx, |field, cx| field.set_value("", window, cx));
        window.focus(&self.focus, cx);
        self.has_chosen = false;
        self.look_for_places(cx);
        cx.notify();
    }
}
