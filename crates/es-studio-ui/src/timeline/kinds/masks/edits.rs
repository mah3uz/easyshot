use super::{is_same, least, name};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::images::frames;
use crate::timeline::kinds::{At, PieceKind, stretch};
use crate::window::part_seen;
use es_model::studio::{MIN_CLIP, MaskEffect, SourceSpan, Ticks, UnitRect};
use es_studio::ops::{MaskAdd, MaskSet, Op};
use gpui::{App, Context, Window};

const LENGTH: Ticks = Ticks(3 * Ticks::PER_SECOND);
/// With less than this left of the video, a new one starts earlier instead of being this short.
const LEAST_NEW: Ticks = Ticks::from_millis(500);

fn middle(seen: UnitRect) -> UnitRect {
    let (w, h) = (seen.w / 3., seen.h / 3.);
    UnitRect {
        x: seen.x + w,
        y: seen.y + h,
        w,
        h,
    }
}

impl Timeline {
    pub(super) fn add_mask(
        &mut self,
        effect: MaskEffect,
        frame: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit(cx) {
            return;
        }
        let Some(range) = self.span_for_a_mask(frame) else {
            return self.refuse(fl!("studio-mask-outside").into(), cx);
        };
        let add = MaskAdd {
            range: range.into(),
            rect: middle(self.seen_at(frame, cx)),
            effect,
            r#as: None,
        };
        let label = fl!("studio-step-mask-add", name = name(effect));
        self.add_piece(PieceKind::Masks, label, add.into(), window, cx);
    }

    fn seen_at(&self, frame: i64, cx: &App) -> UnitRect {
        let session = self.session.read(cx);
        let document = session.document();
        let player = self.playback.read(cx).in_the_player();
        let seen = document.zip(player).and_then(|(document, (_, records))| {
            part_seen(document.clone(), &records, session.dir(), frame)
        });
        seen.or_else(|| document?.crop).unwrap_or(UnitRect::FULL)
    }

    fn span_for_a_mask(&self, frame: i64) -> Option<SourceSpan> {
        let (fps, run) = (self.map.fps(), stretch::run(&self.map, frame));
        let length = frames(fps, LENGTH);
        let is_near_the_end = run.end - frame < frames(fps, LEAST_NEW);
        let start = if is_near_the_end {
            run.start.max(run.end - length)
        } else {
            frame
        };
        stretch::span_of(&self.map, &(start..run.end.min(start + length)))
    }

    pub(super) fn copy_of_a_mask(&self, (item, place): At) -> Option<(String, Vec<Op>)> {
        let (mask, map) = (self.mask(item)?, &self.map);
        let first = &mask.stretches.get(place)?.frames;
        let run = stretch::run(map, first.start);
        let after = first.end..run.end.min(first.end + first.end - first.start);
        let after = Some(after).filter(|a| a.end - a.start >= least(map.fps()));
        let after = after.and_then(|after| stretch::span_of(map, &after));
        let own = [mask.span];
        let after = after.and_then(|span| stretch::apart(span, span.end, &own, Ticks::MAX));
        let add = MaskAdd {
            range: after.unwrap_or(mask.span).into(),
            rect: mask.what.rect,
            effect: mask.what.effect,
            r#as: None,
        };
        let name = name(mask.what.effect);
        let label = fl!("studio-step-placed-duplicate", name = name);
        Some((label, vec![add.into()]))
    }

    pub(super) fn split_masks(&mut self, items: &[Item], frame: i64, cx: &mut Context<Self>) {
        let masks = items.iter().filter_map(|item| self.mask(*item));
        let there = masks.filter_map(|mask| {
            let place = mask.places().into_iter().find(|p| p.contains(&frame))?;
            Some((mask, place))
        });
        let there: Vec<_> = there.collect();
        if there.is_empty() {
            return self.refuse(fl!("studio-mask-split-outside").into(), cx);
        }
        let least = least(self.map.fps());
        if (there.iter()).any(|(_, p)| (frame - p.start).min(p.end - frame) < least) {
            let seconds = MIN_CLIP.to_seconds();
            let why = fl!("studio-mask-split-too-short", seconds = seconds);
            return self.refuse(why.into(), cx);
        }
        let mut ops: Vec<Op> = Vec::new();
        for (mask, place) in &there {
            let Some(second) = stretch::span_of(&self.map, &(frame..place.end)) else {
                continue;
            };
            let (first, second) = (
                SourceSpan {
                    end: second.start,
                    ..mask.span
                },
                SourceSpan {
                    start: second.start,
                    ..mask.span
                },
            );
            let set = MaskSet {
                range: Some(first.into()),
                ..MaskSet::new(mask.what.id)
            };
            let add = MaskAdd {
                range: second.into(),
                rect: mask.what.rect,
                effect: mask.what.effect,
                r#as: None,
            };
            ops.extend([set.into(), add.into()]);
        }
        self.change_all(fl!("studio-step-mask-split"), ops, cx);
    }

    pub(crate) fn set_mask_effect(&mut self, effect: MaskEffect, cx: &mut Context<Self>) {
        let chosen = self.selected_masks(cx).into_iter();
        let chosen = chosen.filter_map(|item| self.mask(item));
        let others = chosen.filter(|mask| !is_same(mask.what.effect, effect));
        let ops = others.map(|mask| {
            Op::from(MaskSet {
                effect: Some(effect),
                ..MaskSet::new(mask.what.id)
            })
        });
        self.change_all(fl!("studio-step-mask-effect"), ops.collect(), cx);
    }
}
