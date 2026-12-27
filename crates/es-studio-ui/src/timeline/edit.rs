use super::layout::after_delete;
use super::{Timeline, layout};
use crate::strings::fl;
use crate::{EditError, Item};
use es_engine::player::Seek;
use es_model::studio::{ClipId, MIN_CLIP};
use es_studio::ops::{Batch, DeleteClip, Op, Split};
use es_studio::{ClipEditError, MappedClip, TimeMap};
use gpui::{ClickEvent, Context, Modifiers, Pixels, SharedString, Window};
use std::collections::BTreeSet;
use std::time::Duration;

const REFUSAL_STAYS: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Split,
}

impl Tool {
    pub const ALL: [Tool; 2] = [Tool::Select, Tool::Split];
}

impl Timeline {
    pub fn tool(&self, cx: &gpui::App) -> Tool {
        if self.can_edit(cx) {
            self.tool
        } else {
            Tool::Select
        }
    }

    pub(crate) fn set_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.tool = tool;
        self.redraw(cx);
    }

    pub(crate) fn toggle_split_tool(&mut self, cx: &mut Context<Self>) {
        let tool = match self.tool {
            Tool::Select => Tool::Split,
            Tool::Split => Tool::Select,
        };
        self.set_tool(tool, cx);
    }

    pub(crate) fn toggle_snapping(&mut self, cx: &mut Context<Self>) {
        self.snaps = !self.snaps;
        self.redraw(cx);
    }

    fn along(&self, x: Pixels) -> f64 {
        f64::from(x - self.room.left()).clamp(0., self.scale.width())
    }

    /// Not to the edges of clips, where there is nothing to split.
    pub(super) fn split_place(&self, x: Pixels, keys: Modifiers) -> i64 {
        let snaps = self.snaps && !keys.alt;
        let targets = snaps.then_some(self.frame);
        self.scale.snapped(self.along(x), targets)
    }

    pub(super) fn seek_to(&mut self, x: Pixels, keys: Modifiers, cx: &mut Context<Self>) {
        self.seeking = true;
        let edges = self.map.clips().iter().map(|c| c.first_frame);
        let snaps = self.snaps && !keys.alt;
        let targets = edges.filter(|_| snaps);
        let frame = self.scale.snapped(self.along(x), targets);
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

    fn refuse(&mut self, why: SharedString, cx: &mut Context<Self>) {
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
        self.split(self.playback.read(cx).frame(), cx);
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
        let session = self.session.read(cx);
        let clips: Vec<ClipId> = session.selection().iter().filter_map(clip).collect();
        if clips.is_empty() {
            return;
        }
        let ops = clips
            .iter()
            .map(|id| Op::from(DeleteClip { id: (*id).into() }));
        let batch = Batch {
            label: Some(fl!("studio-step-delete", clips = clips.len())),
            ..Batch::new(ops)
        };
        let before = self.map.clone();
        let frame = self.playback.read(cx).frame();
        if self
            .session
            .update(cx, |s, cx| s.apply(&batch, cx))
            .is_err()
        {
            return;
        }
        let Some(after) = self.session.read(cx).document().map(|d| TimeMap::new(d)) else {
            return;
        };
        self.current = self.current.map(|id| next_kept(&before, &after, id));
        let to = after_delete(&before, &after, frame);
        if to != frame && after.frames() > 0 {
            self.playback
                .update(cx, |p, cx| p.seek(to, Seek::Exact, cx));
        }
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        let all: Vec<Item> = self.map.clips().iter().map(|c| Item::Clip(c.id)).collect();
        self.session.update(cx, |s, cx| s.select(all, cx));
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        if self.session.read(cx).selection().is_empty() {
            self.set_tool(Tool::Select, cx);
        } else {
            self.session.update(cx, |s, cx| s.select([], cx));
        }
    }

    pub(super) fn click_clip(
        &mut self,
        id: ClipId,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(at) = event.mouse_position()
            && self.tool(cx) == Tool::Split
        {
            self.split(self.split_place(at.x, event.modifiers()), cx);
            return;
        }
        self.current = Some(id);
        window.focus(&self.focus, cx);
        let item = Item::Clip(id);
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
        self.redraw(cx);
    }

    pub(super) fn click_nothing(&mut self, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| s.select([], cx));
    }

    /// The one clip that Tab reaches: a clip out of view has no element to focus.
    pub(super) fn tab_stop(&self) -> Option<ClipId> {
        let shown = layout::visible(&self.map, &self.scale);
        let current = shown.iter().find(|c| Some(c.id) == self.current);
        current.or(shown.first()).map(|c| c.id)
    }

    pub(crate) fn go_to_clip(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let clips = self.map.clips();
        let at = clips.iter().position(|c| Some(c.id) == self.tab_stop());
        let next = at.and_then(|at| clips.get(at.checked_add_signed(by)?));
        let Some(&MappedClip {
            id, first_frame, ..
        }) = next
        else {
            if by > 0 {
                window.focus_next(cx);
            } else {
                window.focus_prev(cx);
            }
            return;
        };
        self.current = Some(id);
        self.scale.bring(first_frame);
        self.redraw(cx);
    }
}

fn clip(item: &Item) -> Option<ClipId> {
    match item {
        Item::Clip(id) => Some(*id),
        _ => None,
    }
}

fn next_kept(before: &TimeMap, after: &TimeMap, id: ClipId) -> ClipId {
    let from = before.clips().iter().skip_while(|c| c.id != id);
    let is_kept = |c: &&MappedClip| after.clips().iter().any(|a| a.id == c.id);
    let kept = from.clone().find(is_kept).or(after.clips().last());
    kept.map_or(id, |c| c.id)
}
