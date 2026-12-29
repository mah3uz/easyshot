use super::{is_same, name};
use crate::strings::fl;
use crate::timeline::Timeline;
use es_model::studio::{Mask, MaskEffect, SourceSpan, UnitRect};
use es_studio::ops::{MaskAdd, MaskSet, Op};
use gpui::{Context, Window};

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
    pub(crate) fn add_mask_here(
        &mut self,
        effect: MaskEffect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_clips() {
            self.add_mask(effect, self.now(cx), window, cx);
        }
    }

    pub(super) fn add_mask(
        &mut self,
        effect: MaskEffect,
        frame: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rect = middle(self.seen_at(frame, cx));
        let label = fl!("studio-step-placed-add", name = name(effect));
        let add = |span: SourceSpan| {
            let add = MaskAdd {
                range: span.into(),
                rect,
                effect,
                r#as: None,
            };
            add.into()
        };
        self.add_levelled::<Mask>((frame, label), add, window, cx);
    }

    pub(crate) fn set_mask_effect(&mut self, effect: MaskEffect, cx: &mut Context<Self>) {
        let chosen = self.chosen_levelled::<Mask>(cx).into_iter();
        let others = chosen.filter(|mask| !is_same(mask.effect, effect));
        let ops = others.map(|mask| {
            Op::from(MaskSet {
                effect: Some(effect),
                ..MaskSet::new(mask.id)
            })
        });
        self.change_all(fl!("studio-step-mask-effect"), ops.collect(), cx);
    }
}
