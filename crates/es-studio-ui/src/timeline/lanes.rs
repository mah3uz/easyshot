use super::Timeline;
use super::edit::Tool;
use super::kinds::{PieceKind, clips};
use super::media::Media;
use super::piece::bar::Edge;
use super::rows::{Kind, Row};
use super::scale::{self, Scale};
use super::{flags, layout, places, ruler};
use crate::Item;
use es_model::Swatch;
use es_model::studio::{ClipId, EditDocument, SourceId};
use es_project::Lost;
use es_studio::TimeMap;
use es_ui::theme::tokens;
use es_ui::tokens::Tokens;
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, StatefulInteractiveElement, Styled, WeakEntity, Window,
    div,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drawn {
    pub times: usize,
    pub clips: usize,
    pub pictures: usize,
    pub bars: usize,
    pub captions: usize,
    pub is_waiting: bool,
}

/// The one piece of a kind that has the kind's focus, or would get it.
pub struct Stopped {
    pub item: Option<Item>,
    pub focus: FocusHandle,
    pub has_ring: bool,
}

/// What the lanes of every kind are drawn from.
pub struct View {
    pub timeline: Entity<Timeline>,
    pub rows: Vec<Row>,
    pub scale: Scale,
    pub density: f32,
    pub selection: BTreeSet<Item>,
    pub stops: [Stopped; PieceKind::ALL.len()],
    pub arrows_go_along: bool,
    pub has_handles: bool,
    pub lifted: HashSet<ClipId>,
    pub lifted_scale: Scale,
    pub colours: HashMap<SourceId, Hsla>,
    pub t: Tokens,
}

impl View {
    fn new(
        entity: &Entity<Timeline>,
        colours: HashMap<SourceId, Hsla>,
        window: &Window,
        cx: &App,
    ) -> View {
        let timeline = entity.read(cx);
        let mut rows = timeline.rows(cx);
        let down = timeline.down(&rows);
        for row in &mut rows {
            row.top -= down;
        }
        let can_edit = timeline.can_edit(cx) && timeline.tool(cx) != Tool::Split;
        let (lifted, by) = timeline.lifted().unwrap_or_default();
        let stop = |kind| {
            let focus = timeline.focus_of(kind).clone();
            Stopped {
                item: timeline.stop(kind),
                has_ring: focus.is_focused(window) && window.last_input_was_keyboard(),
                focus,
            }
        };
        View {
            rows,
            scale: timeline.scale,
            density: window.scale_factor(),
            selection: timeline.session.read(cx).selection().clone(),
            stops: PieceKind::ALL.map(stop),
            arrows_go_along: timeline.arrows_go_along,
            has_handles: can_edit && timeline.moving().is_none(),
            lifted: lifted.iter().copied().collect(),
            lifted_scale: timeline.scale.shifted(by),
            colours,
            t: tokens(cx).clone(),
            timeline: entity.clone(),
        }
    }

    pub fn handles(&self) -> Vec<Edge> {
        let both = [Edge::Start, Edge::End].into_iter();
        both.filter(|_| self.has_handles).collect()
    }
}

pub struct Lanes {
    timeline: WeakEntity<Timeline>,
    pub(super) document: Arc<EditDocument>,
    pub(super) map: TimeMap,
    pub(super) media: Media,
    pub(super) drawn: Drawn,
}

fn colours(doc: &EditDocument) -> HashMap<SourceId, Hsla> {
    let played: BTreeSet<SourceId> = doc.clips.iter().map(|c| c.span.source).collect();
    if played.len() < 2 {
        return HashMap::new();
    }
    // Not blue, which marks what is selected.
    let all = [
        Swatch::turquoise(),
        Swatch::orange(),
        Swatch::purple(),
        Swatch::green(),
        Swatch::pink(),
        Swatch::yellow(),
    ];
    let all = all.map(|c| {
        gpui::Rgba {
            r: c.red as f32,
            g: c.green as f32,
            b: c.blue as f32,
            a: 1.,
        }
        .into()
    });
    played.into_iter().zip(all.into_iter().cycle()).collect()
}

impl Lanes {
    pub fn new(timeline: WeakEntity<Timeline>, folder: PathBuf, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            let ending = this.media.stop();
            cx.background_executor()
                .spawn(async move { drop(ending) })
                .detach();
        })
        .detach();
        let document = Arc::new(EditDocument::default());
        Lanes {
            timeline,
            map: TimeMap::new(&document),
            document,
            media: Media::new(folder, cx),
            drawn: Drawn::default(),
        }
    }

    pub fn show(&mut self, document: Arc<EditDocument>, cx: &mut Context<Self>) {
        self.media.open(&document, cx);
        self.map = TimeMap::new(&document);
        self.document = document;
        cx.notify();
    }

    pub fn open_again(&mut self, files: &HashSet<Lost>, cx: &mut Context<Self>) {
        let ending = self.media.forget(&self.document, files, cx);
        cx.background_spawn(async move { drop(ending) }).detach();
        self.media.open(&self.document.clone(), cx);
    }

    pub fn drawn(&self) -> Drawn {
        self.drawn
    }
}

impl Render for Lanes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn = Drawn {
            times: self.drawn.times + 1,
            is_waiting: self.media.is_listening(),
            ..Drawn::default()
        };
        let Some(timeline) = self.timeline.upgrade() else {
            return div();
        };
        if timeline.read(cx).scale.width() <= 0. {
            return div();
        }
        let view = View::new(&timeline, colours(&self.document), window, cx);
        let (map, scale, t) = (self.map.clone(), view.scale, view.t.clone());
        let lanes = view.rows.iter().map(|row| {
            let parts = PieceKind::of_row(row).parts();
            parts.lane(self, &view, row, cx)
        });
        let lanes: Vec<_> = lanes.collect();
        let mut rows = view.rows.iter();
        let row = rows.find(|row| row.kind == Kind::Clips);
        let cuts = layout::cuts(&self.document, &map);
        let marks = row.map(|row| clips::marks(cuts, &scale, row, map.frames(), &t));

        let timeline = timeline.read(cx);
        let points = timeline.points().clone();
        let found = places::over_the_lanes(timeline.marked_places(), &scale, &t);
        let flag_focus = timeline.flag_focus.clone();
        let flag_stop = timeline.flag_stop().cloned();
        let marked = flags::Shown {
            timeline: &self.timeline.clone(),
            points: &points,
            scale: &scale,
            fps: map.fps(),
            stop: flag_stop.as_ref(),
            focus: &flag_focus,
            is_focused: flag_focus.is_focused(window) || timeline.is_about_a_flag(),
            has_ring: flag_focus.is_focused(window) && window.last_input_was_keyboard(),
            arrows_go_along: timeline.arrows_go_along,
            can_edit: timeline.can_edit(cx),
        };
        let (flags, chosen_flag) = flags::flags(&marked, &t);
        let ruler = &timeline.ruler_focus;
        let ruler_ring = ruler.is_focused(window) && window.last_input_was_keyboard();
        let ruler = (ruler, ruler_ring);
        let [clicked, menu] = [(); 2].map(|()| self.timeline.clone());
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(ruler::bar(
                &self.timeline,
                scale::ruler(&scale, map.fps()),
                scale.width(),
                flags::handle_places(&marked),
                ruler,
                &t,
            ))
            .child(
                div()
                    .id("lane-room")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .on_click(move |_, _, cx| {
                        let _ = clicked.update(cx, |timeline, cx| timeline.click_nothing(cx));
                    })
                    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                        cx.stop_propagation();
                        let pointer = (event.position, event.modifiers);
                        let _ = menu.update(cx, |timeline, cx| {
                            timeline.open_empty_menu(pointer, window, cx);
                        });
                    })
                    .children(lanes)
                    .children(marks.into_iter().flatten())
                    .children(found),
            )
            .children(flags)
            .children(flags::outside(&marked, &t))
            .children(chosen_flag)
            .children(flags::handles(&marked, &t))
    }
}
