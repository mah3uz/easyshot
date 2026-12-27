use super::Timeline;
use super::layout::{self, Bar, Cut};
use super::media::{Media, Picture, later};
use super::rows::{self, Kind, Row};
use super::ruler;
use super::scale::{self, Scale};
use crate::Item;
use crate::keys::CLIPS;
use crate::strings::fl;
use crate::window::clock;
use es_model::Swatch;
use es_model::studio::{Clip, ClipId, EditDocument, ItemId, SourceId, SpedAudio, Speed, Ticks};
use es_studio::{MappedClip, TimeMap};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::Tip;
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Bounds, Context, Corners, Div, Hsla, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, Stateful, StatefulInteractiveElement, Styled, WeakEntity,
    Window, canvas, div, fill, point, prelude::FluentBuilder, px, size,
};
use gpui_component::Icon;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

const RADIUS: Pixels = px(6.);
const PICTURE_HEIGHT: f32 = 72.;
const NARROWEST_TILE: f64 = 24.;
/// How far a clip is laid out past the edge of the view, so that its own edge is not seen there.
const OUT_OF_VIEW: f64 = 16.;
const ROOM_FOR_A_BADGE: f64 = 44.;
const MARK: f64 = 16.;
const QUIETEST: f64 = 2.;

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

struct Shown<'a> {
    clip: &'a Clip,
    mapped: &'a MappedClip,
    left: f64,
    right: f64,
    is_selected: bool,
    colour: Option<Hsla>,
}

struct Placed {
    left: f64,
    right: f64,
    whole: f64,
    picture: Picture,
}

fn clip_label(map: &TimeMap, index: usize, clip: &MappedClip) -> String {
    let time = |frame| clock(map.fps().frame_start(frame));
    let number = index + 1;
    fl!(
        "studio-clip-a11y",
        number = number,
        clips = map.clips().len(),
        start = time(clip.first_frame),
        length = time(clip.frames),
        speed = speed_label(clip.speed)
    )
}

fn speed_label(speed: Speed) -> String {
    let times = f64::from(speed.percent()) / 100.;
    fl!("studio-speed", times = times.to_string())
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

    pub fn drawn(&self) -> Drawn {
        self.drawn
    }

    fn placed(
        &mut self,
        scale: &Scale,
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
            let tiles = layout::tiles(scale, self.map.fps(), shown.mapped, whole);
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

    fn bars(&mut self, scale: &Scale, track: usize, shown: &Shown) -> Vec<Bar> {
        let doc = &self.document;
        let Some(track) = doc.audio.tracks.get(track) else {
            return Vec::new();
        };
        let Some(peaks) = self.media.peaks(doc, track) else {
            return Vec::new();
        };
        let later = later(doc, track);
        let read = |level, range| peaks.read(level, range);
        let bars = layout::bars(scale, self.map.fps(), shown.mapped, later, read);
        self.drawn.bars += bars.len();
        bars
    }

    fn piece(&self, id: (&'static str, u64), row: &Row, shown: &Shown) -> Stateful<Div> {
        let width = shown.right - shown.left;
        let timeline = self.timeline.clone();
        let clip = shown.clip.id;
        div()
            .id(id)
            .group("clip")
            .absolute()
            .left(px(shown.left as f32))
            .w(px(width as f32))
            .h(px(row.height as f32))
            .rounded(radius(shown))
            .overflow_hidden()
            .on_click(move |event, window, cx| {
                let _ = timeline.update(cx, |timeline, cx| {
                    timeline.click_clip(clip, event, window, cx);
                });
                cx.stop_propagation();
            })
    }
}

fn radius(shown: &Shown) -> Pixels {
    RADIUS.min(px((shown.right - shown.left) as f32 / 3.))
}

fn over(shown: &Shown, t: &Tokens, is_focused: bool) -> Div {
    let hover = t.hover_fill;
    let wide = shown.right - shown.left > 6.;
    let edge = if wide { px(2.) } else { px(1.) };
    div()
        .absolute()
        .inset_0()
        .rounded(radius(shown))
        .group_hover("clip", move |s| s.bg(hover))
        .when(shown.is_selected, |d| {
            d.border(edge)
                .border_color(t.accent)
                .bg(t.accent.opacity(0.22))
        })
        .when(is_focused, |d| {
            d.child(
                div()
                    .absolute()
                    .inset(if shown.is_selected { px(2.) } else { px(0.) })
                    .rounded(RADIUS - px(2.))
                    .border(t.metrics.focus_ring)
                    .border_color(t.text),
            )
        })
}

fn strip(shown: &Shown, placed: Vec<Placed>) -> impl IntoElement {
    let (left, right) = (shown.left, shown.right);
    canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            let radius = RADIUS.min(room.size.width / 3.);
            for tile in placed {
                let corner = room.origin + point(px((tile.left - left) as f32), px(0.));
                let whole = Bounds::new(corner, size(px(tile.whole as f32), room.size.height));
                let end = tile.right.min(right);
                let seen = size(px((end - tile.left) as f32), room.size.height);
                let (first, last) = (tile.left <= left, end >= right);
                let round = |is_edge| if is_edge { radius } else { px(0.) };
                let corners = Corners {
                    top_left: round(first),
                    bottom_left: round(first),
                    top_right: round(last),
                    bottom_right: round(last),
                };
                let seen = Bounds::new(corner, seen);
                let _ = window.paint_image(seen, whole, corners, tile.picture.image, 0, false);
            }
        },
    )
    .absolute()
    .size_full()
}

fn badge(shown: &Shown, t: &Tokens) -> Option<impl IntoElement + use<>> {
    let room = shown.right - shown.left.max(0.);
    let is_changed = shown.clip.speed_percent != Speed::NORMAL;
    (is_changed && room >= ROOM_FOR_A_BADGE).then(|| {
        div()
            .absolute()
            .top(px(5.))
            .left(px((-shown.left).max(0.) as f32 + 5.))
            .h(px(16.))
            .px(px(5.))
            .flex()
            .items_center()
            .rounded(px(4.))
            .bg(t.window.opacity(0.85))
            .text_color(t.text)
            .typeset(t.type_scale.value)
            .text_size(px(10.))
            .child(speed_label(shown.clip.speed_percent))
    })
}

fn wave(bars: Vec<Bar>, left: f64, colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            let most = f64::from(room.size.height) - 10.;
            for bar in bars {
                let tall = px((bar.loudness.sqrt() * most).max(QUIETEST) as f32);
                let across = px((bar.x - left) as f32);
                let corner = room.origin + point(across, (room.size.height - tall) / 2.);
                let quad = fill(Bounds::new(corner, size(px(2.), tall)), colour);
                window.paint_quad(quad.corner_radii(px(1.)));
            }
        },
    )
    .absolute()
    .size_full()
}

fn marks(cuts: Vec<Cut>, scale: &Scale, row: &Row, end: i64, t: &Tokens) -> Vec<AnyElement> {
    let mut before = f64::NEG_INFINITY;
    let mut marks = Vec::new();
    for cut in cuts {
        let x = scale.x(cut.frame as f64);
        let left = match cut.frame {
            0 => x + 4.,
            frame if frame == end => x - MARK - 5.,
            _ => x - MARK / 2.,
        };
        if left < before + MARK + 4. || left < -MARK || left > scale.width() {
            continue;
        }
        before = left;
        let words = fl!("studio-cut-out", length = clock(cut.removed));
        let mark = div()
            .id(("cut", cut.frame as u64))
            .accessible(Role::Label, words.clone())
            .absolute()
            .left(px(left as f32))
            .top(px((row.top + row.height - MARK - 5.) as f32))
            .size(px(MARK as f32))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(t.window.opacity(0.85))
            .text_color(t.text)
            .tip(words)
            .child(Icon::new(IconName::Scissors).size(px(10.)));
        marks.push(mark.into_any_element());
    }
    marks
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
        let rows = rows::rows(&document);
        let down = timeline.down(&rows);
        let head = scale.x(timeline.frame as f64);
        let tab_stop = timeline.tab_stop();
        let focus = timeline.focus.clone();
        let is_focused = timeline.is_focused(window) && window.last_input_was_keyboard();
        let selection = timeline.session.read(cx).selection().clone();
        let colours = colours(&document);

        let visible = layout::visible(&map, &scale);
        let first = visible.first().map(|c| c.id);
        let first = map.clips().iter().position(|c| Some(c.id) == first);
        let first = first.unwrap_or_default();
        let clips: Vec<Shown> = document.clips[first..]
            .iter()
            .zip(visible)
            .map(|(clip, mapped)| {
                let (left, right) = layout::edges(&scale, mapped);
                let gap = if right - left > 4. { 1. } else { 0.5 };
                let left = left.max(-OUT_OF_VIEW);
                Shown {
                    clip,
                    mapped,
                    left,
                    right: (right - gap)
                        .min(scale.width() + OUT_OF_VIEW)
                        .max(left + 1.),
                    is_selected: selection.contains(&Item::Clip(clip.id)),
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
                Kind::Clips => {
                    let density = window.scale_factor();
                    let mut placed = self.placed(&scale, &clips, row, head, density, cx);
                    let pieces = clips.iter().enumerate().map(|(i, shown)| {
                        let id = shown.clip.id;
                        let is_stop = Some(id) == tab_stop;
                        let pictures = placed.remove(&id).unwrap_or_default();
                        self.piece(("clip", id.number()), row, shown)
                            .accessible(
                                Role::ListBoxOption,
                                clip_label(&map, first + i, shown.mapped),
                            )
                            .aria_selected(shown.is_selected)
                            .aria_position_in_set(first + i + 1)
                            .aria_size_of_set(map.clips().len())
                            .when(is_stop, |d| d.key_context(CLIPS).track_focus(&focus))
                            .bg(t.fill)
                            .child(strip(shown, pictures))
                            .children(shown.colour.map(|colour| {
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(radius(shown))
                                    .border_b(px(4.))
                                    .border_color(colour)
                            }))
                            .children(badge(shown, &t))
                            .child(over(shown, &t, is_stop && is_focused))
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
                            self.bars(&scale, track, shown)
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
                            .child(over(shown, &t, false))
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
        let marks = rows.first().map(|row| {
            let row = Row {
                top: row.top - down,
                ..row.clone()
            };
            let cuts = layout::cuts(&document, &map);
            marks(cuts, &scale, &row, map.frames(), &t)
        });
        let timeline = self.timeline.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(ruler::bar(
                &self.timeline,
                scale::ruler(&scale, map.fps()),
                scale.width(),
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
    }
}
