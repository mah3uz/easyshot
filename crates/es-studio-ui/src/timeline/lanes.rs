use super::Timeline;
use super::edit::Tool;
use super::flags;
use super::layout::{self, Bar};
use super::media::{Media, later};
use super::pieces::{
    Placed, RADIUS, Shown, badges, gone, handles, marks, over, radius, speed_label, strip, wave,
};
use super::rows::{Kind, Row};
use super::ruler;
use super::scale::{self, Scale};
use super::trim::Edge;
use super::zoom_lane;
use crate::Item;
use crate::keys::CLIPS;
use crate::strings::fl;
use crate::window::clock;
use es_model::Swatch;
use es_model::studio::{ClipId, EditDocument, ItemId, SourceId, SpedAudio, Ticks};
use es_studio::TimeMap;
use es_ui::a11y::{Accessible, Role};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use gpui::{
    AppContext, Context, Div, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Render, Stateful, StatefulInteractiveElement, Styled, WeakEntity, Window, div,
    prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

const PICTURE_HEIGHT: f32 = 72.;
const NARROWEST_TILE: f64 = 24.;
/// How far a clip is laid out past the edge of the view, so that its own edge is not seen there.
const OUT_OF_VIEW: f64 = 16.;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drawn {
    pub times: usize,
    pub clips: usize,
    pub pictures: usize,
    pub bars: usize,
    pub is_waiting: bool,
}

pub struct Lanes {
    timeline: WeakEntity<Timeline>,
    document: Arc<EditDocument>,
    map: TimeMap,
    pub(super) media: Media,
    drawn: Drawn,
}

fn clip_label(map: &TimeMap, shown: &Shown) -> String {
    let time = |frame| clock(map.fps().frame_start(frame));
    let (number, clip) = (shown.number + 1, shown.mapped);
    let label = fl!(
        "studio-clip-a11y",
        number = number,
        clips = map.clips().len(),
        start = time(clip.first_frame),
        length = time(clip.frames),
        speed = speed_label(clip.speed)
    );
    if shown.is_missing {
        fl!("studio-clip-missing-a11y", clip = label)
    } else {
        label
    }
}

fn width(shown: &Shown) -> f64 {
    shown.right - shown.left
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

    pub fn open_again(&mut self, sources: &HashSet<SourceId>, cx: &mut Context<Self>) {
        let ending = self.media.forget(&self.document, sources);
        cx.background_spawn(async move { drop(ending) }).detach();
        self.media.open(&self.document.clone(), cx);
    }

    pub fn drawn(&self) -> Drawn {
        self.drawn
    }

    fn placed(
        &mut self,
        clips: &[Shown],
        row: &Row,
        head: f64,
        density: f32,
        cx: &mut Context<Self>,
    ) -> HashMap<ClipId, Vec<Placed>> {
        let mut wanted: HashMap<SourceId, Vec<(ClipId, layout::Tile, f64)>> = HashMap::new();
        for shown in clips {
            let id = shown.clip.span.source;
            let Some(source) = self.document.source(id) else {
                continue;
            };
            let shape = f64::from(source.width) / f64::from(source.height.max(1));
            let whole = (row.height * shape).max(NARROWEST_TILE);
            let tiles = layout::tiles(shown.scale, self.map.fps(), shown.mapped, whole);
            let tiles = tiles.into_iter().map(|tile| (shown.clip.id, tile, whole));
            wanted.entry(id).or_default().extend(tiles);
        }
        let height = (PICTURE_HEIGHT * density).ceil() as u32;
        let mut placed: HashMap<ClipId, Vec<Placed>> = HashMap::new();
        let mut kept = HashSet::new();
        for (source, mut tiles) in wanted {
            let away = |tile: &layout::Tile| (tile.left.max(head) - tile.right.min(head)).max(0.);
            tiles.sort_by(|a, b| away(&a.1).total_cmp(&away(&b.1)));
            let times: Vec<Ticks> = tiles.iter().map(|(_, tile, _)| tile.at).collect();
            let document = self.document.clone();
            let pictures = self.media.pictures(&document, source, &times, height);
            for ((clip, tile, whole), picture) in tiles.into_iter().zip(pictures) {
                self.drawn.pictures += 1;
                self.drawn.is_waiting |= picture.as_ref().is_none_or(|p| !p.is_settled);
                let Some(picture) = picture else {
                    continue;
                };
                kept.insert(picture.image.id);
                placed.entry(clip).or_default().push(Placed {
                    left: tile.left,
                    right: tile.right,
                    whole,
                    picture,
                });
            }
        }
        self.media.keep_only(&kept, cx);
        placed
    }

    fn bars(&mut self, track: usize, shown: &Shown) -> Vec<Bar> {
        let doc = &self.document;
        let Some(track) = doc.audio.tracks.get(track) else {
            return Vec::new();
        };
        let Some(peaks) = self.media.peaks(doc, track) else {
            return Vec::new();
        };
        let later = later(doc, track);
        let read = |level, range| peaks.read(level, range);
        let bars = layout::bars(shown.scale, self.map.fps(), shown.mapped, later, read);
        self.drawn.bars += bars.len();
        bars
    }

    fn piece(&self, id: (&'static str, u64), row: &Row, shown: &Shown) -> Stateful<Div> {
        let width = width(shown);
        let [press, menu, timeline] = [(); 3].map(|()| self.timeline.clone());
        let clip = shown.clip.id;
        let has_edges = row.kind == Kind::Clips;
        div()
            .id(id)
            .group("clip")
            .absolute()
            .left(px(shown.left as f32))
            .w(px(width as f32))
            .h(px(row.height as f32))
            .rounded(radius(width))
            .overflow_hidden()
            .when(shown.is_lifted, |d| {
                d.top(px(-4.)).opacity(0.95).shadow_lg()
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let _ = press.update(cx, |timeline, cx| {
                    timeline.press(clip, has_edges, event.position.x, window, cx);
                });
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                let at = Some((event.position, event.modifiers));
                let _ = menu.update(cx, |timeline, cx| {
                    timeline.open_menu(clip, at, window, cx);
                });
            })
            .on_click(move |event, window, cx| {
                let _ = timeline.update(cx, |timeline, cx| {
                    timeline.click_clip(clip, event, window, cx);
                });
                cx.stop_propagation();
            })
    }
}

impl Render for Lanes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        self.drawn = Drawn {
            times: self.drawn.times + 1,
            is_waiting: self.media.is_listening(),
            ..Drawn::default()
        };
        let Some(timeline) = self.timeline.upgrade() else {
            return div();
        };
        let timeline = timeline.read(cx);
        let scale = timeline.scale;
        if scale.width() <= 0. {
            return div();
        }
        let document = self.document.clone();
        let map = self.map.clone();
        let rows = timeline.rows(cx);
        let down = timeline.down(&rows);
        let head = scale.x(timeline.frame as f64);
        let tab_stop = timeline.tab_stop();
        let focus = timeline.focus.clone();
        let is_focused = timeline.is_focused(window) && window.last_input_was_keyboard();
        let selection = timeline.session.read(cx).selection().clone();
        let missing = timeline.missing.clone();
        let colours = colours(&document);

        let can_edit = timeline.can_edit(cx) && timeline.tool(cx) == Tool::Select;
        let has_handles = can_edit && timeline.moving().is_none();
        let (lifted, by) = timeline.lifted().unwrap_or_default();
        let lifted: HashSet<ClipId> = lifted.iter().copied().collect();
        let lifted_scale = scale.shifted(by);
        let points = timeline.points().clone();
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
            can_edit: timeline.can_edit(cx),
        };

        let zooms = timeline.zooms_now();
        let zoom_focus = timeline.zoom_focus.clone();
        let zoomed = zoom_lane::Shown {
            timeline: &self.timeline.clone(),
            zooms: &zooms,
            selection: &selection,
            scale: &scale,
            fps: map.fps(),
            stop: timeline.zoom_stop(),
            has_ring: zoom_focus.is_focused(window) && window.last_input_was_keyboard(),
            focus: &zoom_focus,
            has_handles: can_edit,
        };

        let numbered = |scale: &Scale| {
            let visible = layout::visible(&map, scale);
            let first = visible.first().map(|c| c.id);
            let first = map.clips().iter().position(|c| Some(c.id) == first);
            (first.unwrap_or_default()..).zip(visible)
        };
        let still = numbered(&scale).map(|clip| (clip, &scale, false));
        let moving = numbered(&lifted_scale).map(|clip| (clip, &lifted_scale, true));
        let clips: Vec<Shown> = still
            .chain(moving)
            .filter(|((_, mapped), _, is_lifted)| lifted.contains(&mapped.id) == *is_lifted)
            .map(|((number, mapped), scale, is_lifted)| {
                let clip = &document.clips[number];
                let (left, right) = layout::edges(scale, mapped);
                let gap = if right - left > 4. { 1. } else { 0.5 };
                let left = left.max(-OUT_OF_VIEW);
                Shown {
                    scale,
                    number,
                    is_lifted,
                    clip,
                    mapped,
                    left,
                    right: (right - gap)
                        .min(scale.width() + OUT_OF_VIEW)
                        .max(left + 1.),
                    is_selected: selection.contains(&Item::Clip(clip.id)),
                    is_missing: missing.contains(&clip.span.source),
                    colour: colours.get(&clip.span.source).copied(),
                }
            })
            .collect();
        self.drawn.clips = clips.len();

        let mut lanes = Vec::new();
        for row in &rows {
            let lane = div()
                .absolute()
                .left_0()
                .right_0()
                .top(px((row.top - down) as f32))
                .h(px(row.height as f32));
            let lane = match row.kind {
                Kind::Zooms => zoom_lane::lane(lane, row, &zoomed, &t),
                Kind::Clips => {
                    let density = window.scale_factor();
                    let mut placed = self.placed(&clips, row, head, density, cx);
                    let pieces = clips.iter().map(|shown| {
                        let id = shown.clip.id;
                        let is_stop = Some(id) == tab_stop;
                        let pictures = placed.remove(&id).unwrap_or_default();
                        self.piece(("clip", id.number()), row, shown)
                            .accessible(Role::ListBoxOption, clip_label(&map, shown))
                            .aria_selected(shown.is_selected)
                            .aria_position_in_set(shown.number + 1)
                            .aria_size_of_set(map.clips().len())
                            .when(is_stop, |d| d.key_context(CLIPS).track_focus(&focus))
                            .bg(t.fill)
                            .child(strip(shown, pictures))
                            .when(shown.is_missing, |d| d.child(gone(width(shown), &t)))
                            .children(shown.colour.map(|colour| {
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(radius(width(shown)))
                                    .border_b(px(4.))
                                    .border_color(colour)
                            }))
                            .child(over(
                                width(shown),
                                shown.is_selected,
                                is_stop && is_focused,
                                &t,
                            ))
                            .child(badges(shown, &t))
                            .when(has_handles, |d| {
                                let (left, right) = layout::edges(shown.scale, shown.mapped);
                                let edges = [Edge::Start, Edge::End];
                                let (wide, over_pictures) = (right - left, t.window.opacity(0.85));
                                let is_selected = shown.is_selected;
                                d.children(handles(wide, is_selected, &edges, over_pictures, &t))
                            })
                    });
                    lane.id("clips")
                        .accessible(Role::ListBox, fl!("studio-clips-a11y"))
                        .children(pieces.collect::<Vec<_>>())
                        .when(clips.is_empty(), |d| {
                            d.child(
                                div()
                                    .size_full()
                                    .mx(px(12.))
                                    .rounded(RADIUS)
                                    .bg(t.bordered_fill),
                            )
                        })
                }
                Kind::Sound(track) => {
                    let source = document.audio.tracks[track].source;
                    let heard = clips.iter().filter(|c| c.clip.span.source == source);
                    let pieces = heard.map(|shown| {
                        let is_off = shown.clip.sped_audio == SpedAudio::Mute;
                        let bars = if is_off {
                            Vec::new()
                        } else {
                            self.bars(track, shown)
                        };
                        let colour = shown.colour.unwrap_or(t.text_secondary);
                        let id = ("sound", shown.clip.id.number());
                        self.piece(id, row, shown)
                            .bg(t.bordered_fill)
                            .child(wave(bars, shown.left, colour))
                            .when(is_off && shown.right - shown.left > 24., |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left(px((-shown.left).max(0.) as f32 + 6.))
                                        .top_0()
                                        .bottom_0()
                                        .flex()
                                        .items_center()
                                        .text_color(t.text_tertiary)
                                        .child(Icon::new(IconName::VolumeOff).size(px(12.))),
                                )
                            })
                            .child(over(width(shown), shown.is_selected, false, &t))
                    });
                    let pieces: Vec<_> = pieces.collect();
                    lane.id(("sound-lane", track))
                        .accessible(Role::Group, row.name.clone())
                        .when(row.is_off, |d| d.opacity(0.4))
                        .children(pieces)
                }
            };
            lanes.push(lane);
        }
        let marks = rows.iter().find(|row| row.kind == Kind::Clips).map(|row| {
            let row = Row {
                top: row.top - down,
                ..row.clone()
            };
            let cuts = layout::cuts(&document, &map);
            marks(cuts, &scale, &row, map.frames(), &t)
        });
        let (flags, chosen_flag) = flags::flags(&marked, &t);
        let timeline = self.timeline.clone();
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
                        let _ = timeline.update(cx, |timeline, cx| timeline.click_nothing(cx));
                    })
                    .children(lanes)
                    .children(marks.into_iter().flatten()),
            )
            .children(flags)
            .children(flags::outside(&marked, &t))
            .children(chosen_flag)
            .children(flags::handles(&marked, &t))
    }
}
