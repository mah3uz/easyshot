use super::camera::{self, Camera, CameraSource, NoCue, View};
use super::cursor::CursorTrack;
use super::keys::Chips;
use super::ramp;
use crate::TimeMap;
use es_geom::{Point, Rect};
use es_model::recording::PressPhase;
use es_model::streams::{ClickRecord, KeyRecord, PointerRecord};
use es_model::studio::{
    Anchor, CursorLayer, EditDocument, FramePlan, KeysLayer, MotionBlur, RippleLayer, ShadowLayer,
    SourceId, SourceTime, Ticks, UnitRect, VideoFit, VideoLayer, VideoStyle,
};
use es_render::beautify::shadow::shadow_layer;

pub(crate) const REFERENCE_SHORT_SIDE: f64 = 1080.0;
const CURSOR_HEIGHT: f64 = 60.0;
const CHIP_HEIGHT: f64 = 80.0;
const CHIP_SLIDE: f64 = 6.0;
const CURSOR_BLUR_CAP: f64 = 480.0;
const BLUR_FROM: f64 = 1.0;
const BLUR_FPS: f64 = 60.0;

#[derive(Debug, Clone, Copy)]
pub struct SourceRecords<'a> {
    pub source: SourceId,
    pub pointer: &'a [PointerRecord],
    pub clicks: &'a [ClickRecord],
    pub keys: &'a [KeyRecord],
}

struct Placed {
    place: Rect,
    base: (f64, f64),
}

struct Source {
    id: SourceId,
    placed: Placed,
    cursor: Option<CursorTrack>,
    clicks: Vec<(Ticks, Ticks)>,
}

pub struct Motion {
    map: TimeMap,
    style: VideoStyle,
    hidden: Vec<bool>,
    crop: UnitRect,
    size: (u32, u32),
    sources: Vec<Source>,
    camera: Camera,
    chips: Chips,
}

fn placed(style: &VideoStyle, (width, height): (u32, u32), picture: f64) -> Placed {
    let (width, height) = (f64::from(width), f64::from(height));
    let padding = style.padding.clamp(0.0, 0.45) * width.min(height);
    let room = (width - 2.0 * padding, height - 2.0 * padding);
    let shape = room.0 / room.1;
    let (card, base) = match style.fit {
        VideoFit::Fit if shape > picture => ((room.1 * picture, room.1), (1.0, 1.0)),
        VideoFit::Fit => ((room.0, room.0 / picture), (1.0, 1.0)),
        VideoFit::Fill | VideoFit::FollowPointer => (
            room,
            ((shape / picture).min(1.0), (picture / shape).min(1.0)),
        ),
    };
    let (x, y) = ((width - card.0) / 2.0, (height - card.1) / 2.0);
    Placed {
        place: Rect::new(x, y, x + card.0, y + card.1),
        base,
    }
}

fn output_times(map: &TimeMap, source: SourceId, at: Ticks) -> impl Iterator<Item = Ticks> {
    let fps = map.fps();
    let time = SourceTime { source, at };
    map.clips()
        .iter()
        .filter(move |c| c.span.contains(time))
        .map(move |c| {
            let into = i128::from((at - c.span.start).0) * 100 / i128::from(c.speed.percent());
            fps.frame_start(c.first_frame) + Ticks(into as i64)
        })
}

fn shown(base: (f64, f64), view: View) -> UnitRect {
    let (w, h) = (base.0 / view.zoom, base.1 / view.zoom);
    UnitRect {
        x: view.travel[0] * (1.0 - w),
        y: view.travel[1] * (1.0 - h),
        w,
        h,
    }
}

fn on_frame(place: Rect, view: UnitRect, p: [f64; 2]) -> Point {
    Point::new(
        place.x0 + (p[0] - view.x) / view.w * place.width(),
        place.y0 + (p[1] - view.y) / view.h * place.height(),
    )
}

impl Motion {
    pub fn new(
        doc: &EditDocument,
        map: &TimeMap,
        records: &[SourceRecords<'_>],
        size: (u32, u32),
    ) -> Motion {
        let crop = doc.crop.unwrap_or(UnitRect::FULL);
        let local = move |x: f64, y: f64| {
            [
                ((x - crop.x) / crop.w).clamp(0.0, 1.0),
                ((y - crop.y) / crop.h).clamp(0.0, 1.0),
            ]
        };
        let mut sources = Vec::new();
        let mut cameras = Vec::new();
        let mut pressed: Vec<(Ticks, &KeyRecord)> = Vec::new();
        for source in &doc.sources {
            let empty = SourceRecords {
                source: source.id,
                pointer: &[],
                clicks: &[],
                keys: &[],
            };
            let r = records.iter().find(|r| r.source == source.id);
            let r = r.copied().unwrap_or(empty);
            let picture = f64::from(source.width) * crop.w / (f64::from(source.height) * crop.h);
            let placed = placed(&doc.style, size, picture);
            let mut path: camera::Path = r.pointer.iter().map(|p| (p.t, local(p.x, p.y))).collect();
            if path.is_empty() {
                path = r
                    .clicks
                    .iter()
                    .filter_map(|c| Some((c.t, local(c.x?, c.y?))))
                    .collect();
            }
            cameras.push(CameraSource {
                id: source.id,
                base: placed.base,
                path,
                crop: [crop.x, crop.y, crop.w, crop.h],
            });
            let out = |t: Ticks| output_times(map, source.id, t);
            let mut clicks: Vec<(Ticks, Ticks)> = r
                .clicks
                .iter()
                .filter(|c| c.phase == PressPhase::Down && c.x.is_some())
                .flat_map(|c| out(c.t).map(|o| (o, c.t)))
                .collect();
            clicks.sort();
            pressed.extend(r.keys.iter().flat_map(|k| out(k.t()).map(move |o| (o, k))));
            sources.push(Source {
                id: source.id,
                placed,
                cursor: CursorTrack::new(
                    &doc.style.cursor,
                    source.duration,
                    r.pointer,
                    r.clicks,
                    r.keys,
                    local,
                ),
                clicks,
            });
        }
        pressed.sort_by_key(|p| p.0);
        let no_cue = match doc.style.fit {
            VideoFit::Fit => NoCue::Hold,
            VideoFit::Fill => NoCue::Centre,
            VideoFit::FollowPointer => NoCue::Follow,
        };
        Motion {
            camera: Camera::new(map, &doc.zoom, cameras, no_cue),
            chips: Chips::new(&pressed),
            hidden: doc.clips.iter().map(|c| c.hide_cursor).collect(),
            map: map.clone(),
            style: doc.style.clone(),
            crop,
            size,
            sources,
        }
    }

    pub(crate) fn magnification(&self, layer: &VideoLayer) -> f64 {
        let source = self.sources.iter().find(|s| s.id == layer.source);
        source.map_or(1.0, |s| s.placed.base.0) * self.crop.w / layer.crop.w
    }

    pub fn fill(&self, frame: i64, plan: &mut FramePlan) {
        (plan.width, plan.height) = self.size;
        plan.screen.clear();
        plan.cursor = None;
        plan.keys = None;
        let Some((index, clip)) = self.map.clip_at(frame) else {
            return;
        };
        let Some((_, at)) = self.map.source_at(frame) else {
            return;
        };
        let Some(source) = self.sources.iter().find(|s| s.id == at.source) else {
            return;
        };
        let short = f64::from(self.size.0.min(self.size.1));
        let unit = short / REFERENCE_SHORT_SIDE;
        let fps = self.map.fps();
        let now = fps.frame_start(frame);
        let view = shown(source.placed.base, self.camera.at(now));
        let previous = (frame > 0).then(|| {
            shown(
                source.placed.base,
                self.camera.at(fps.frame_start(frame - 1)),
            )
        });
        let place = source.placed.place;
        let per_frame = fps.as_f64() / BLUR_FPS;

        let mut blur = MotionBlur::default();
        if let Some(was) = previous {
            let amount = self.style.motion_blur * per_frame;
            let middle = [view.x + view.w / 2.0, view.y + view.h / 2.0];
            let moved = place.center() - on_frame(place, was, middle);
            let grew = (was.w / view.w - 1.0).abs();
            if moved.x.hypot(moved.y) >= BLUR_FROM * unit {
                (blur.x, blur.y) = (moved.x * amount, moved.y * amount);
            }
            if grew * place.width().max(place.height()) / 2.0 >= BLUR_FROM * unit {
                blur.radial = grew * amount;
                blur.center = place.center();
            }
        }
        let crop = self.crop;
        let shadow = shadow_layer(
            self.style.shadow_style,
            self.style.shadow,
            place.width().min(place.height()),
        );
        plan.screen.push(VideoLayer {
            source: source.id,
            at: at.at,
            crop: UnitRect {
                x: crop.x + view.x * crop.w,
                y: crop.y + view.y * crop.h,
                w: view.w * crop.w,
                h: view.h * crop.h,
            },
            place,
            corner_radius: self.style.corner_radius * short,
            shadow: shadow.map(|s| ShadowLayer {
                y_offset: s.y_offset,
                radius: s.radius,
                opacity: s.alpha,
            }),
            mirror: false,
            opacity: 1.0,
            blur,
        });
        plan.keys = self.keys(now, unit);

        let style = &self.style.cursor;
        let Some(track) = &source.cursor else { return };
        if !style.show || self.hidden.get(index).copied().unwrap_or(false) {
            return;
        }
        let hotspot = on_frame(place, view, track.position(at.at));
        let opacity = track.opacity(style, at.at);
        let ripples = self.ripples(source, track, view, now);
        let inside = place.inflate(1e-6, 1e-6).contains(hotspot);
        if (!inside || opacity <= 0.0) && ripples.is_empty() {
            return;
        }
        let mut blur = MotionBlur::default();
        if let Some(was) = previous
            && frame > clip.first_frame
            && let Some((_, before)) = self.map.source_at(frame - 1)
        {
            let moved = hotspot - on_frame(place, was, track.position(before.at));
            let length = moved.x.hypot(moved.y);
            if length >= BLUR_FROM * unit {
                let amount = style.motion_blur * per_frame;
                let cut = (CURSOR_BLUR_CAP * unit / (length * amount)).min(1.0);
                (blur.x, blur.y) = (moved.x * amount * cut, moved.y * amount * cut);
            }
        }
        let picture = (place.width() / view.w).min(place.height() / view.h);
        plan.cursor = Some(CursorLayer {
            source: source.id,
            shape: track.shape(at.at).into(),
            hotspot,
            height: CURSOR_HEIGHT / REFERENCE_SHORT_SIDE
                * picture
                * style.scale
                * self.press(source, now),
            opacity: if inside { opacity } else { 0.0 },
            ripples,
            blur,
        });
    }

    fn press(&self, source: &Source, now: Ticks) -> f64 {
        let style = &self.style.cursor;
        let time = style.click_time;
        let from = source.clicks.partition_point(|c| c.0 <= now - time);
        source.clicks[from..]
            .iter()
            .take_while(|c| c.0 < now + time)
            .map(|c| {
                let away = Ticks((now - c.0).0.abs());
                1.0 - (1.0 - style.click_scale) * (1.0 - ramp(away, time))
            })
            .fold(1.0, f64::min)
    }

    fn ripples(
        &self,
        source: &Source,
        track: &CursorTrack,
        view: UnitRect,
        now: Ticks,
    ) -> Vec<RippleLayer> {
        let ripple = &self.style.cursor.ripple;
        if !ripple.enabled {
            return Vec::new();
        }
        let place = source.placed.place;
        let picture = (place.width() / view.w).min(place.height() / view.h);
        let full = CURSOR_HEIGHT / REFERENCE_SHORT_SIDE * picture * ripple.scale;
        let from = source
            .clicks
            .partition_point(|c| c.0 <= now - ripple.duration);
        source.clicks[from..]
            .iter()
            .take_while(|c| c.0 <= now)
            .filter_map(|c| {
                let t = (now - c.0).0 as f64 / ripple.duration.0 as f64;
                let center = on_frame(place, view, track.position(c.1));
                place.contains(center).then(|| RippleLayer {
                    center,
                    radius: full * (1.0 - (1.0 - t).powi(3)),
                    color: ripple.color,
                    opacity: ripple.strength * (1.0 - t).powf(1.5),
                })
            })
            .collect()
    }

    fn keys(&self, now: Ticks, unit: f64) -> Option<KeysLayer> {
        let style = &self.style.keys;
        if !style.show {
            return None;
        }
        let shown = self.chips.at(style, now)?;
        let (width, height) = (f64::from(self.size.0), f64::from(self.size.1));
        let at = style.placement;
        Some(KeysLayer {
            keys: shown.keys,
            anchor: Anchor {
                point: Point::new(
                    width * (0.05 + 0.9 * at.x_factor()),
                    height * (0.15 + 0.7 * at.y_factor()) + shown.slide * CHIP_SLIDE * unit,
                ),
                at,
            },
            height: CHIP_HEIGHT * unit * style.scale,
            opacity: shown.opacity,
        })
    }
}
