use super::layout::same_picture;
use super::{Timeline, layout, sounds};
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

    pub(super) fn seek_to(&mut self, x: Pixels, keys: Modifiers, cx: &mut Context<Self>) {
        self.seeking = true;
        let edges = self.map.clips().iter().map(|c| c.first_frame);
        let is_snapping = self.is_snapping(keys);
        let targets = edges.chain(self.points.frames());
        let targets = targets.filter(|_| is_snapping);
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
        let sounds = self.selected_sounds(cx);
        if sounds.is_empty() || !self.selected_clips(cx).is_empty() {
            self.split(frame, cx);
        } else {
            self.split_sounds(&sounds, frame, cx);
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
        let clips = self.selected_clips(cx);
        let zooms = self.selected_zooms(cx);
        let sounds = self.selected_sounds(cx);
        let ops = clips
            .iter()
            .map(|id| Op::from(DeleteClip { id: (*id).into() }))
            .chain(Self::removals(&zooms))
            .chain(sounds::removals(&sounds));
        let before = self.map.clone();
        let label = self.delete_label(cx);
        let next_zoom = self.zoom_after(&zooms);
        let next_sound = self.sound_after(&sounds);
        if let Err(error) = self.edit(label, ops.collect(), cx) {
            self.refuse(error.to_string().into(), cx);
            return;
        }
        let after = self.document_map(cx);
        self.current = self.current.map(|id| next_kept(&before, &after, id));
        self.current_zoom = next_zoom;
        self.current_sound = next_sound;
    }

    pub(super) fn delete_label(&self, cx: &gpui::App) -> String {
        let clips = self.selected_clips(cx).len();
        let zooms = self.selected_zooms(cx).len();
        let sounds = self.selected_sounds(cx).len();
        match (clips, zooms, sounds) {
            (_, 0, 0) => fl!("studio-step-delete", clips = clips),
            (0, _, 0) => fl!("studio-step-zoom-remove", zooms = zooms),
            (0, 0, _) => fl!("studio-step-sound-remove", sounds = sounds),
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
        let frame = self.playback.read(cx).frame();
        self.refused = None;
        self.session.update(cx, |s, cx| s.apply(&batch, cx))?;
        let after = self.document_map(cx);
        let to = same_picture(&self.map, &after, frame);
        if to != frame && after.frames() > 0 {
            let playback = self.playback.clone();
            // After the player has been told of the edit.
            cx.defer(move |cx| playback.update(cx, |p, cx| p.seek(to, Seek::Exact, cx)));
        }
        cx.notify();
        Ok(())
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        let all: Vec<Item> = self.map.clips().iter().map(|c| Item::Clip(c.id)).collect();
        self.session.update(cx, |s, cx| s.select(all, cx));
    }

    pub(crate) fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cancel_gesture(cx) || self.cancel_naming(window, cx) {
            return;
        }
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
        if self.split_with(event, cx) {
            return;
        }
        self.current = Some(id);
        window.focus(&self.focus, cx);
        self.choose(Item::Clip(id), event, cx);
        self.redraw(cx);
    }

    pub(super) fn split_with(&mut self, event: &ClickEvent, cx: &mut Context<Self>) -> bool {
        let at = event.mouse_position();
        let at = at.filter(|_| self.tool(cx) == Tool::Split);
        if let Some(at) = at {
            self.split(self.split_place(at.x, event.modifiers()), cx);
        }
        at.is_some()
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

    /// The one clip that Tab reaches: a clip out of view has no element to focus.
    pub(super) fn tab_stop(&self) -> Option<ClipId> {
        let shown = layout::visible(&self.map, &self.scale);
        let current = shown.iter().find(|c| Some(c.id) == self.current);
        current.or(shown.first()).map(|c| c.id)
    }

    pub(crate) fn go_to_clip(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.focused_flag(window).is_some() {
            self.go_to_flag(by, window, cx);
            return;
        }
        if self.focused_zoom(window).is_some() {
            self.focus_next_zoom(by, window, cx);
            return;
        }
        if self.focused_sound(window).is_some() {
            self.focus_next_sound(by, window, cx);
            return;
        }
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

pub(super) fn clip_of(item: &Item) -> Option<ClipId> {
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
