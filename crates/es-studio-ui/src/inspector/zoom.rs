use super::rows::{beside, column, group, heading, label, reason};
use super::{Inspector, Knob};
use crate::strings::fl;
use es_engine::player::Seek;
use es_model::PointerLevel;
use es_model::recording::PressPhase;
use es_model::streams::ClickRecord;
use es_model::studio::{CueOrigin, EditDocument, SourceKind, ZoomCue, ZoomSpeed};
use es_studio::TimeMap;
use es_studio::motion::{ZoomStrength, auto_zoom};
use es_studio::ops::{AutoCue, AutoZoom, Op, Span, ZoomApplyAll, ZoomRemove};
use es_ui::components::{ButtonKind, EditorButton, Segment, Segmented};
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, App, AppContext, Context, IntoElement, ParentElement, Styled, Task, div, px,
};
use std::sync::Arc;

const SPEEDS: [ZoomSpeed; 3] = [ZoomSpeed::Slow, ZoomSpeed::Normal, ZoomSpeed::Fast];
const STRENGTHS: [ZoomStrength; 3] = [
    ZoomStrength::Gentle,
    ZoomStrength::Balanced,
    ZoomStrength::Intense,
];
const ALL_AS_THEY_ARE: ZoomApplyAll = ZoomApplyAll {
    scale: None,
    enabled: None,
    speed: None,
};

#[derive(Default)]
pub(super) struct Zooms {
    strength: ZoomStrength,
    found_none: bool,
    making: Option<Task<()>>,
}

fn is_replaced(cue: &ZoomCue) -> bool {
    !cue.locked && cue.origin == CueOrigin::Auto
}

fn at_clicks(doc: &EditDocument, clicks: &[ClickRecord], strength: ZoomStrength) -> Vec<AutoCue> {
    let recorded = doc.sources.iter().find(|s| s.kind == SourceKind::Recorded);
    let Some(source) = recorded else {
        return Vec::new();
    };
    let cues = auto_zoom(
        source.id,
        source.duration,
        clicks,
        &TimeMap::new(doc),
        &doc.zoom.cues,
        strength,
        &mut doc.next_id.clone(),
    );
    let cues = cues.into_iter().map(|cue| AutoCue {
        range: Span {
            source: cue.span.source.into(),
            start: cue.span.start,
            end: cue.span.end,
        },
        scale: Some(cue.scale),
        focus: Some(cue.focus),
        ease: Some(cue.ease),
    });
    cues.collect()
}

/// Where each zoom that plays starts. A cut inside a zoom does not start it again.
fn starts(doc: &EditDocument) -> Vec<Vec<i64>> {
    let map = TimeMap::new(doc);
    let of = |cue: &ZoomCue| {
        let mut end = None;
        let played = map.spans_of(cue.span);
        let firsts = played.filter(|part| end.replace(part.end) != Some(part.start));
        firsts.map(|part| part.start).collect::<Vec<_>>()
    };
    let all = doc.zoom.cues.iter().map(of);
    all.filter(|starts| !starts.is_empty()).collect()
}

impl Inspector {
    pub(super) fn has_pointer(&self, cx: &App) -> bool {
        self.session.read(cx).pointer() != PointerLevel::None
    }

    fn has_clicks(&self, cx: &App) -> bool {
        let clicks = self.session.read(cx).clicks();
        clicks.iter().any(|c| c.phase == PressPhase::Down)
    }

    pub fn go_to_next_zoom(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let at = self.playback.read(cx).frame();
        let starts: Vec<i64> = starts(&document).concat();
        let next = starts.iter().filter(|start| **start > at).min();
        if let Some(&to) = next.or(starts.iter().min()) {
            self.playback
                .update(cx, |playback, cx| playback.seek(to, Seek::Exact, cx));
        }
    }

    pub fn zoom_at_clicks(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let clicks = self.session.read(cx).clicks().clone();
        let (doc, strength) = (document.clone(), self.zooms.strength);
        let made = cx.background_spawn(async move { at_clicks(&doc, &clicks, strength) });
        self.zooms.making = Some(cx.spawn(async move |this, cx| {
            let cues = made.await;
            let _ = this.update(cx, |this, cx| this.put_zooms(&document, cues, cx));
        }));
    }

    fn put_zooms(&mut self, from: &Arc<EditDocument>, cues: Vec<AutoCue>, cx: &mut Context<Self>) {
        let Some(now) = self.document(cx) else {
            return;
        };
        if (&now.clips, &now.zoom) != (&from.clips, &from.zoom) {
            return self.zoom_at_clicks(cx);
        }
        self.zooms.found_none = cues.is_empty();
        if !cues.is_empty() || now.zoom.cues.iter().any(is_replaced) {
            self.change(fl!("studio-step-zoom-at-clicks"), AutoZoom { cues }, cx);
        }
        cx.notify();
    }

    pub(super) fn clips_changed(&mut self) {
        self.zooms.found_none = false;
    }

    fn remove_zooms(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let cues = document.zoom.cues.iter();
        let ops = cues.map(|cue| Op::from(ZoomRemove { id: cue.id.into() }));
        self.change_all(fl!("studio-step-no-zooms"), ops, cx);
    }

    fn found_row(&self, doc: &EditDocument, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let (all, played) = (doc.zoom.cues.len(), starts(doc).len());
        if played == 0 {
            let why = match all {
                0 => fl!("studio-zooms-none"),
                _ => fl!("studio-zooms-cut-out", zooms = all),
            };
            return label(why, t).into_any_element();
        }
        let next = EditorButton::new("zoom-next")
            .kind(ButtonKind::Bordered)
            .height(px(28.))
            .label(fl!("studio-zoom-next"))
            .accessible_label(fl!("studio-zoom-next-a11y"))
            .on_click(cx.listener(|this, _, _, cx| this.go_to_next_zoom(cx)));
        beside(fl!("studio-zooms", zooms = played), next, t).into_any_element()
    }

    fn strength_row(&self, can_make: bool, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let names = [
            fl!("studio-zoom-gentle"),
            fl!("studio-zoom-balanced"),
            fl!("studio-zoom-intense"),
        ];
        let pick = cx.listener(|this, i: &usize, _, cx| {
            this.zooms.strength = STRENGTHS[*i];
            cx.notify();
        });
        let at = STRENGTHS.iter().position(|s| *s == self.zooms.strength);
        let names = names.map(Segment::text);
        let strength = Segmented::new("zoom-strength", fl!("studio-zoom-strength"), names)
            .selected(at.unwrap_or(0))
            .disabled(!can_make)
            .on_select(move |i, window, cx| pick(&i, window, cx));
        let make = EditorButton::new("zoom-at-clicks")
            .kind(ButtonKind::Bordered)
            .icon(IconName::ZoomIn)
            .label(fl!("studio-step-zoom-at-clicks"))
            .disabled(!can_make)
            .on_click(cx.listener(|this, _, _, cx| this.zoom_at_clicks(cx)));
        column(t.metrics.row_spacing)
            .child(group(fl!("studio-zoom-strength"), t).child(strength))
            .child(div().flex().child(make))
            .into_any_element()
    }

    fn speed_row(
        &self,
        chosen: ZoomSpeed,
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let names = [
            fl!("studio-zoom-slow"),
            fl!("studio-zoom-normal"),
            fl!("studio-zoom-fast"),
        ];
        let pick = cx.listener(|this, i: &usize, _, cx| {
            let op = ZoomApplyAll {
                speed: Some(SPEEDS[*i]),
                ..ALL_AS_THEY_ARE
            };
            this.change(fl!("studio-step-zoom-speed"), op, cx);
        });
        let at = SPEEDS.iter().position(|s| *s == chosen);
        let speed = Segmented::new(
            "zoom-speed",
            fl!("studio-zoom-speed"),
            names.map(Segment::text),
        )
        .selected(at.unwrap_or(0))
        .disabled(!can_change)
        .on_select(move |i, window, cx| pick(&i, window, cx));
        group(fl!("studio-zoom-speed"), t)
            .child(speed)
            .into_any_element()
    }

    fn amount_row(&self, doc: &EditDocument, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let slider = self.slider(Knob::ZoomAmount).read(cx);
        let amount = slider.value();
        let differs = doc.zoom.cues.iter().any(|cue| cue.scale != amount);
        let can_apply = differs && !slider.is_disabled();
        let apply = EditorButton::new("zoom-apply-all")
            .kind(ButtonKind::Bordered)
            .label(fl!("studio-zoom-apply-all"))
            .disabled(!can_apply)
            .on_click(cx.listener(|this, _, _, cx| {
                let amount = this.slider(Knob::ZoomAmount).read(cx).value();
                let knob = Knob::ZoomAmount;
                this.change(knob.step(), knob.op(amount), cx);
            }));
        column(t.metrics.row_spacing)
            .child(self.slider_row(Knob::ZoomAmount))
            .child(div().flex().child(apply))
            .into_any_element()
    }

    pub(super) fn zoom_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let zoom = &doc.zoom;
        let (can_edit, has_pointer) = (self.can_edit(cx), self.has_pointer(cx));
        let has_zooms = !zoom.cues.is_empty();
        let can_change = can_edit && has_pointer && zoom.enabled;
        let show = (fl!("studio-zoom-show"), zoom.enabled);
        let can_show = can_edit && (has_pointer || has_zooms);
        let show = self.switch_row("zoom-show", show, can_show, t, cx, |this, on, cx| {
            let step = match on {
                true => fl!("studio-step-show-zooms"),
                false => fl!("studio-step-hide-zooms"),
            };
            let op = ZoomApplyAll {
                enabled: Some(on),
                ..ALL_AS_THEY_ARE
            };
            this.change(step, op, cx);
        });
        let has_clicks = self.has_clicks(cx);
        let why = match has_clicks {
            _ if !has_pointer => None,
            false => Some(fl!("studio-no-clicks")),
            true if self.zooms.found_none && !zoom.cues.iter().any(is_replaced) => {
                Some(fl!("studio-no-click-to-use"))
            }
            true => None,
        };
        let remove = EditorButton::new("zoom-remove-all")
            .kind(ButtonKind::Bordered)
            .icon(IconName::Trash)
            .label(fl!("studio-step-no-zooms"))
            .disabled(!(can_edit && has_zooms))
            .on_click(cx.listener(|this, _, _, cx| this.remove_zooms(cx)));
        let mut rows = self.picked_rows(doc, t, cx);
        rows.extend([
            show.into_any_element(),
            self.found_row(doc, t, cx),
            heading(fl!("studio-clicks"), t),
        ]);
        rows.extend(why.map(|why| reason(why, t)));
        rows.extend([
            self.strength_row(can_change && has_clicks, t, cx),
            heading(fl!("studio-zoom-all"), t),
            self.speed_row(zoom.speed, can_change, t, cx),
            self.amount_row(doc, t, cx),
            div().flex().child(remove).into_any_element(),
        ]);
        rows
    }
}
