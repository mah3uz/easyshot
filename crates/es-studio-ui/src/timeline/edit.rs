use super::Timeline;
use super::kinds::PieceKind;
use super::layout::same_picture;
use super::piece::leave;
use crate::strings::fl;
use crate::{EditError, Item};
use es_engine::player::Seek;
use es_model::studio::MIN_CLIP;
use es_studio::ops::{Batch, Op, Split};
use es_studio::{ClipEditError, TimeMap};
use gpui::{ClickEvent, Context, Modifiers, Pixels, SharedString, Window};
use std::collections::BTreeSet;
use std::time::Duration;

const REFUSAL_STAYS: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Split,
    Draw(es_model::Tool),
}

pub(crate) struct Seen {
    map: TimeMap,
    frame: i64,
}

impl Timeline {
    pub fn tool(&self, cx: &gpui::App) -> Tool {
        if self.can_edit(cx) {
            self.tool
        } else {
            Tool::Select
        }
    }

    pub fn set_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.tool = tool;
        self.redraw(cx);
    }

    pub(crate) fn toggle_split_tool(&mut self, cx: &mut Context<Self>) {
        let tool = match self.tool {
            Tool::Select | Tool::Draw(_) => Tool::Split,
            Tool::Split => Tool::Select,
        };
        self.set_tool(tool, cx);
    }

    pub(crate) fn toggle_snapping(&mut self, cx: &mut Context<Self>) {
        self.snaps = !self.snaps;
        self.redraw(cx);
    }

    fn along(&self, x: Pixels) -> f64 {
        self.across(x).clamp(0., self.scale.width())
    }

    pub(super) fn is_snapping(&self, keys: Modifiers) -> bool {
        self.snaps && !keys.alt
    }

    /// Not to the edges of clips, where there is nothing to split.
    pub(super) fn split_place(&self, x: Pixels, keys: Modifiers) -> i64 {
        let targets = self.points.frames().chain([self.frame]);
        let is_snapping = self.is_snapping(keys);
        let targets = targets.filter(|_| is_snapping);
        self.scale.snapped(self.along(x), targets)
    }

    pub(super) fn seek_place(&self, x: Pixels, keys: Modifiers) -> i64 {
        let edges = self.map.clips().iter().map(|c| c.first_frame);
        let is_snapping = self.is_snapping(keys);
        let targets = edges.chain(self.points.frames());
        let targets = targets.filter(|_| is_snapping);
        self.scale.snapped(self.along(x), targets)
    }

    pub(super) fn seek_to(&mut self, x: Pixels, keys: Modifiers, cx: &mut Context<Self>) {
        self.seeking = true;
        let frame = self.seek_place(x, keys);
        self.playback.update(cx, |p, cx| p.drag_to(frame, cx));
    }

    pub(super) fn end_seek(&mut self, cx: &mut Context<Self>) {
        self.playback.update(cx, |p, cx| p.end_drag(cx));
        // Its last move is told after this, and must not scroll the view.
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = this.update(cx, |this, _| this.seeking = false);
        });
    }

    pub(super) fn is_seeking(&self) -> bool {
        self.seeking
    }

    pub(super) fn refuse(&mut self, why: SharedString, cx: &mut Context<Self>) {
        self.refused = Some(why);
        self.forgetting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REFUSAL_STAYS).await;
            let _ = this.update(cx, |this, cx| {
                this.refused = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn split_here(&mut self, cx: &mut Context<Self>) {
        let frame = self.playback.read(cx).frame();
        let apart = [
            PieceKind::Images,
            PieceKind::Drawings,
            PieceKind::Titles,
            PieceKind::Masks,
            PieceKind::Sounds,
        ];
        let mut apart = apart.map(|k| (k, self.selected(k, cx)));
        if !self.selected_clips(cx).is_empty() || apart.iter().all(|(_, items)| items.is_empty()) {
            return self.split(frame, cx);
        }
        for (kind, items) in apart.iter_mut().filter(|(_, items)| !items.is_empty()) {
            kind.parts().split(self, items, frame, cx);
        }
    }

    pub(super) fn split(&mut self, frame: i64, cx: &mut Context<Self>) {
        let op = Split {
            output_at: Some(self.map.fps().frame_start(frame)),
            ..Split::default()
        };
        let batch = Batch {
            label: Some(fl!("studio-step-split")),
            ..Batch::new([op.into()])
        };
        self.refused = None;
        match self.session.update(cx, |s, cx| s.apply(&batch, cx)) {
            Ok(_) | Err(EditError::NotEditable) => cx.notify(),
            Err(error) => {
                let why = self.why_no_split(frame, &error, cx);
                self.refuse(why.into(), cx);
            }
        }
    }

    fn why_no_split(&self, frame: i64, error: &EditError, cx: &Context<Self>) -> String {
        let document = self.session.read(cx).document();
        let tried = document.map(|doc| es_studio::split(&mut (**doc).clone(), frame));
        match tried {
            Some(Err(ClipEditError::TooShort { .. })) => {
                fl!("studio-split-too-short", seconds = MIN_CLIP.to_seconds())
            }
            Some(Err(ClipEditError::AlreadySplit(_))) => fl!("studio-split-already"),
            Some(Err(ClipEditError::OutsideVideo { .. })) => fl!("studio-split-outside"),
            _ => error.to_string(),
        }
    }

    pub(crate) fn delete_selected(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit(cx) {
            return;
        }
        let label = self.delete_label(cx);
        let gone = PieceKind::ALL.map(|kind| self.selected(kind, cx));
        self.delete_pieces(label, &gone, cx);
    }

    pub(crate) fn delete_selected_of(&mut self, only: PieceKind, cx: &mut Context<Self>) {
        let gone = PieceKind::ALL.map(|kind| match kind == only {
            true => self.selected(kind, cx),
            false => Vec::new(),
        });
        let label = only.parts().removal_label(gone[only as usize].len());
        self.delete_pieces(label, &gone, cx);
    }

    fn delete_pieces(
        &mut self,
        label: String,
        gone: &[Vec<Item>; PieceKind::ALL.len()],
        cx: &mut Context<Self>,
    ) {
        let next = PieceKind::ALL.map(|kind| self.piece_after(kind, &gone[kind as usize]));
        let ops = PieceKind::ALL.into_iter().flat_map(|kind| {
            let gone = gone[kind as usize].iter();
            gone.filter_map(move |item| kind.parts().removal(*item))
        });
        let captions = &gone[PieceKind::Captions as usize];
        let ops = match self.and_captions_cut(ops.collect(), captions, cx) {
            Ok(ops) => ops,
            Err(error) => return self.refuse(error.to_string().into(), cx),
        };
        if self.change_all(label, ops, cx) {
            for (stop, next) in self.stops.iter_mut().zip(next) {
                stop.current = next;
            }
        }
    }

    pub(super) fn delete_label(&self, cx: &gpui::App) -> String {
        let chosen = PieceKind::ALL.map(|kind| (kind, self.selected(kind, cx).len()));
        let mut chosen = chosen.into_iter().filter(|(_, pieces)| *pieces > 0);
        match (chosen.next(), chosen.next()) {
            (Some((kind, pieces)), None) => kind.parts().removal_label(pieces),
            _ => fl!("studio-step-delete-selection"),
        }
    }

    pub(super) fn document_map(&self, cx: &gpui::App) -> TimeMap {
        let document = self.session.read(cx).document();
        document.map_or_else(|| self.map.clone(), |doc| TimeMap::new(doc))
    }

    pub(super) fn edit(
        &mut self,
        label: String,
        ops: Vec<Op>,
        cx: &mut Context<Self>,
    ) -> Result<(), EditError> {
        if ops.is_empty() || !self.can_edit(cx) {
            return Ok(());
        }
        let batch = Batch {
            label: Some(label),
            ..Batch::new(ops)
        };
        let seen = self.seen(cx);
        self.session.update(cx, |s, cx| s.apply(&batch, cx))?;
        self.keep_seen(&seen, cx);
        Ok(())
    }

    pub(crate) fn seen(&self, cx: &gpui::App) -> Seen {
        Seen {
            map: self.map.clone(),
            frame: self.playback.read(cx).frame(),
        }
    }

    pub(crate) fn keep_seen(&mut self, seen: &Seen, cx: &mut Context<Self>) {
        let to = same_picture(&seen.map, &self.document_map(cx), seen.frame);
        self.go_after_an_edit(to, cx);
    }

    pub(crate) fn go_after_an_edit(&mut self, to: i64, cx: &mut Context<Self>) {
        self.refused = None;
        if to != self.playback.read(cx).frame() && self.document_map(cx).frames() > 0 {
            let playback = self.playback.clone();
            // After the player has been told of the edit.
            cx.defer(move |cx| playback.update(cx, |p, cx| p.seek(to, Seek::Exact, cx)));
        }
        cx.notify();
    }

    pub(super) fn change_all(
        &mut self,
        label: String,
        ops: Vec<Op>,
        cx: &mut Context<Self>,
    ) -> bool {
        let done = self.edit(label, ops, cx);
        if let Err(error) = &done {
            self.refuse(error.to_string().into(), cx);
        }
        done.is_ok()
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        let all: Vec<Item> = self.map.clips().iter().map(|c| Item::Clip(c.id)).collect();
        self.session.update(cx, |s, cx| s.select(all, cx));
    }

    pub(crate) fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cancel_gesture(cx)
            || self.cancel_naming(window, cx)
            || self.cancel_typing(window, cx)
        {
            return;
        }
        // What was drawn last stays selected, now with its frame to change it by.
        let is_drawing = matches!(self.tool, Tool::Draw(_));
        if is_drawing || self.session.read(cx).selection().is_empty() {
            self.set_tool(Tool::Select, cx);
        } else {
            self.session.update(cx, |s, cx| s.select([], cx));
        }
    }

    pub(super) fn choose(&mut self, item: Item, event: &ClickEvent, cx: &mut Context<Self>) {
        let chosen: BTreeSet<Item> = if event.modifiers().control {
            let mut chosen = self.session.read(cx).selection().clone();
            if !chosen.remove(&item) {
                chosen.insert(item);
            }
            chosen
        } else {
            [item].into()
        };
        self.session.update(cx, |s, cx| s.select(chosen, cx));
    }

    pub(super) fn click_nothing(&mut self, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| s.select([], cx));
    }

    pub(crate) fn go_to_clip(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.focused_flag(window).is_some() {
            self.go_to_flag(by, window, cx);
            return;
        }
        if self.focused_track(window, cx).is_some() {
            self.focus_next_track(by, window, cx);
            return;
        }
        if self.ruler_focus.is_focused(window) {
            leave(by, window, cx);
            return;
        }
        let kind = self.focused_kind(window).unwrap_or(PieceKind::Clips);
        self.focus_next_piece(kind, by, window, cx);
    }
}
