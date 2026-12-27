use super::arrange::landing;
use super::gesture::Gesture;
use super::layout::same_picture;
use super::rows::RULER;
use super::{NAMES, Timeline};
use crate::strings::fl;
use crate::{EditError, Item};
use es_engine::player::Seek;
use es_model::studio::{ClipId, EditDocument, Source, SourceId, SourceTime, Ticks};
use es_studio::TimeMap;
use es_studio::ops::{Batch, ClipAdd, Op, Ref, SourceAdd, Span, Split};
use es_ui::components::EditorButton;
use es_ui::icons::IconName;
use gpui::{
    Context, DragMoveEvent, EventEmitter, ExternalPaths, IntoElement, SharedString, Window, point,
    px,
};
use gpui_component::Icon;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    End,
    Before(ClipId),
    /// The moment under the playhead, which stays the same one when clips before it change.
    Playhead {
        frame: i64,
        time: SourceTime,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Wanted(Spot),
    Dropped(Vec<PathBuf>, Spot),
}

pub struct Found {
    pub source: Source,
    pub sound_tracks: usize,
}

impl EventEmitter<Incoming> for Timeline {}

fn place_of(spot: Spot, doc: &EditDocument) -> (Option<Ticks>, usize) {
    let end = (None, doc.clips.len());
    let (near, time) = match spot {
        Spot::End => return end,
        Spot::Before(id) => {
            let at = doc.clips.iter().position(|c| c.id == id);
            return at.map_or(end, |at| (None, at));
        }
        Spot::Playhead { frame, time } => (frame, time),
    };
    let map = TimeMap::new(doc);
    let frame = map.frames_of(time).min_by_key(|f| (f - near).abs());
    let Some((frame, (index, clip))) = frame.and_then(|f| Some((f, map.clip_at(f)?))) else {
        return end;
    };
    if es_studio::split(&mut doc.clone(), frame).is_ok() {
        return (Some(doc.fps.frame_start(frame)), index + 1);
    }
    let clip = clip.output();
    let is_late = clip.end - frame < frame - clip.start;
    (None, index + usize::from(is_late))
}

fn ops(found: &[Found], spot: Spot, doc: &EditDocument) -> (Vec<Op>, usize) {
    let (split, index) = place_of(spot, doc);
    let split = split.map(|at| Split {
        output_at: Some(at),
        ..Split::default()
    });
    let mut ops: Vec<Op> = split.into_iter().map(Op::from).collect();
    let mut named: HashSet<SourceId> = HashSet::new();
    for (
        i,
        Found {
            source,
            sound_tracks,
        },
    ) in found.iter().enumerate()
    {
        let is_there = |s: &Source| s.path == source.path;
        let id = if doc.source(source.id).is_some_and(is_there) {
            source.id.into()
        } else {
            let name = format!("added-{}", source.id);
            if named.insert(source.id) {
                ops.push(Op::from(SourceAdd {
                    kind: source.kind,
                    path: source.path.clone(),
                    camera_path: None,
                    duration: source.duration,
                    width: source.width,
                    height: source.height,
                    rotation: source.rotation,
                    fps: source.fps,
                    sound_tracks: vec![None; *sound_tracks],
                    r#as: Some(name.clone()),
                }));
            }
            Ref::Name(name)
        };
        ops.push(Op::from(ClipAdd {
            range: Span {
                source: id,
                start: Ticks::ZERO,
                end: source.duration,
            },
            index: Some(index + i),
            r#as: None,
        }));
    }
    (ops, index)
}

impl Timeline {
    fn playhead_spot(&self, cx: &gpui::App) -> Option<Spot> {
        let frame = self.playback.read(cx).frame();
        let (_, time) = self.map.source_at(frame)?;
        Some(Spot::Playhead { frame, time })
    }

    pub(crate) fn follow_sources(
        &mut self,
        missing: HashSet<SourceId>,
        why_no_more: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let back: HashSet<SourceId> = self.missing.difference(&missing).copied().collect();
        if missing == self.missing && why_no_more == self.why_no_more {
            return;
        }
        self.missing = missing;
        self.why_no_more = why_no_more;
        self.lanes
            .update(cx, |lanes, cx| lanes.open_again(&back, cx));
        self.redraw(cx);
    }

    pub fn is_missing(&self, source: SourceId) -> bool {
        self.missing.contains(&source)
    }

    /// A drag under way must not carry on over clips that have moved away from it.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        match self.gesture {
            None | Some(Gesture::Over) => {}
            Some(Gesture::Trimming(_) | Gesture::Sliding(_)) => {
                self.release(cx);
            }
            Some(_) => {
                self.cancel_gesture(cx);
            }
        }
    }

    pub(crate) fn add_clips(
        &mut self,
        found: &[Found],
        spot: Spot,
        cx: &mut Context<Self>,
    ) -> Result<(), EditError> {
        self.let_go(cx);
        let Some(document) = self.session.read(cx).document().cloned() else {
            return Err(EditError::NotEditable);
        };
        let (ops, index) = ops(found, spot, &document);
        let batch = Batch {
            label: Some(fl!("studio-step-add", videos = found.len())),
            ..Batch::new(ops)
        };
        let before = TimeMap::new(&document);
        let frame = self.playback.read(cx).frame();
        self.session.update(cx, |s, cx| s.apply(&batch, cx))?;

        let after = self.document_map(cx);
        let added = &after.clips()[index..index + found.len()];
        let first = added[0].first_frame;
        self.current = Some(added[0].id);
        let items: Vec<Item> = added.iter().map(|c| Item::Clip(c.id)).collect();
        self.session.update(cx, |s, cx| s.select(items, cx));
        let to = match spot {
            Spot::Playhead { .. } => first,
            Spot::End | Spot::Before(_) => same_picture(&before, &after, frame),
        };
        let (this, playback) = (cx.weak_entity(), self.playback.clone());
        // After the player and the scale have been told of the edit.
        cx.defer(move |cx| {
            if to != frame {
                playback.update(cx, |p, cx| p.seek(to, Seek::Exact, cx));
            }
            let _ = this.update(cx, |this, cx| {
                this.scale.bring(first);
                this.redraw(cx);
            });
        });
        Ok(())
    }

    pub fn arriving(&self, cx: &gpui::App) -> Option<i64> {
        let gap = self.arriving.filter(|_| cx.has_active_drag())?;
        let clip = self.map.clips().get(gap);
        Some(clip.map_or(self.map.frames(), |c| c.first_frame))
    }

    pub(super) fn files_over(
        &mut self,
        event: &DragMoveEvent<ExternalPaths>,
        cx: &mut Context<Self>,
    ) {
        let at = event.event.position;
        let is_over = event.bounds.contains(&at) && self.why_no_more.is_none();
        let arriving = is_over.then(|| {
            let clips = self.map.clips().iter();
            let middle = |c: &es_studio::MappedClip| c.first_frame as f64 + c.frames as f64 / 2.;
            landing(clips.map(|c| self.scale.x(middle(c))), self.across(at.x))
        });
        if arriving != self.arriving {
            self.arriving = arriving;
            self.redraw(cx);
        }
    }

    pub(super) fn drop_files(&mut self, files: &ExternalPaths, cx: &mut Context<Self>) {
        let clip = self
            .arriving
            .take()
            .and_then(|gap| self.map.clips().get(gap));
        let spot = clip.map_or(Spot::End, |clip| Spot::Before(clip.id));
        cx.emit(Incoming::Dropped(files.paths().to_vec(), spot));
        self.redraw(cx);
    }

    pub fn open_add_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dragging() || self.why_no_more.is_some() {
            return;
        }
        let playhead = self.playhead_spot(cx);
        let below = self.room.origin + point(px(8.) - NAMES, px(RULER as f32 - 4.));
        let focus = self.focus.clone();
        let this = cx.entity();
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let item = |label: String, icon, spot: Option<Spot>| {
                let this = this.clone();
                PopupMenuItem::new(label)
                    .icon(Icon::new(icon))
                    .disabled(spot.is_none())
                    .on_click(move |_, _, cx| {
                        if let Some(spot) = spot {
                            this.update(cx, |_, cx| cx.emit(Incoming::Wanted(spot)));
                        }
                    })
            };
            menu.action_context(focus)
                .item(item(
                    fl!("studio-add-at-end"),
                    IconName::SkipForward,
                    Some(Spot::End),
                ))
                .item(item(
                    fl!("studio-add-at-playhead"),
                    IconName::UnfoldVertical,
                    playhead,
                ))
        });
        self.show_menu(menu, below, false, window, cx);
    }

    pub(super) fn add_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let why = self.why_no_more.clone();
        EditorButton::new("add-video")
            .icon(IconName::Plus)
            .label(fl!("studio-add-video"))
            .height(px(28.))
            .disabled(why.is_some())
            .tip(why.unwrap_or_else(|| fl!("studio-add-video-help").into()))
            .on_click(cx.listener(|this, _, window, cx| this.open_add_menu(window, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::document;
    use super::*;

    fn at(doc: &EditDocument, frame: i64) -> Spot {
        let (_, time) = TimeMap::new(doc)
            .source_at(frame)
            .unwrap_or_else(|| panic!());
        Spot::Playhead { frame, time }
    }

    #[test]
    fn the_playhead_splits_a_clip_only_where_both_halves_can_stay() {
        let doc = document(&[(0, 10, 100), (20, 30, 100)]);
        let place = |frame| place_of(at(&doc, frame), &doc);
        assert_eq!(place(150), (Some(doc.fps.frame_start(150)), 1));
        assert_eq!(place(450), (Some(doc.fps.frame_start(450)), 2));
        assert_eq!(place(0), (None, 0));
        assert_eq!(place(1), (None, 0), "too short a first half");
        assert_eq!(place(299), (None, 1));
        assert_eq!(place(300), (None, 1));
        assert_eq!(place(599), (None, 2));
    }

    #[test]
    fn a_place_holds_while_other_clips_come_and_go() {
        let doc = document(&[(0, 10, 100), (20, 30, 100), (40, 50, 100)]);
        let (spot, before) = (at(&doc, 450), Spot::Before(doc.clips[1].id));
        let mut without_first = doc.clone();
        without_first.clips.remove(0);
        let half = doc.fps.frame_start(150);
        assert_eq!(place_of(spot, &without_first), (Some(half), 1));
        assert_eq!(place_of(before, &without_first), (None, 0));
        let mut gone = doc.clone();
        gone.clips.remove(1);
        assert_eq!(place_of(spot, &gone), (None, 2));
        assert_eq!(place_of(before, &gone), (None, 2));
    }
}
