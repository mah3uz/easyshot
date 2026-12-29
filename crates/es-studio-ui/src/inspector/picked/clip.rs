use super::{PickedKnob, buttons, header, mute_name, named};
use crate::Item;
use crate::inspector::rows::{column, reason};
use crate::inspector::{Inspector, What};
use crate::keys::{Command, Run};
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::{Parts, PieceKind, clips};
use es_model::studio::{ClipId, EditDocument, SourceKind, Speed};
use es_ui::components::tooltip::with_key;
use es_ui::components::{ButtonKind, EditorButton};
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Window};
use std::path::Path;

fn some(name: String, on: usize, all: usize) -> String {
    match (1..all).contains(&on) {
        true => fl!("studio-clip-some", name = name, on = on, clips = all),
        false => name,
    }
}

impl Inspector {
    pub(in crate::inspector) fn selected_clips(&self, cx: &App) -> Vec<ClipId> {
        let selection = self.session.read(cx).selection().iter();
        selection.filter_map(|item| clips::clip_of(*item)).collect()
    }

    pub(in crate::inspector) fn slide_speed(
        &mut self,
        value: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(speed) = Speed::from_percent((value * 100.).round() as u32) else {
            return;
        };
        let what = What::Picked(PickedKnob::ClipSpeed);
        if !self.goes_on(what, cx) || self.playback.read(cx).is_playing() {
            self.picked.seen = Some(self.timeline.read(cx).seen(cx));
        }
        let ops = clips::speed_ops(&self.picked.clips, speed);
        let changed = self.try_changing(what, fl!("studio-step-speed"), ops, cx);
        self.timeline
            .update(cx, |t, cx| match (&changed, &self.picked.seen) {
                (Ok(()), Some(seen)) => t.keep_seen(seen, cx),
                (Ok(()), None) => {}
                (Err(error), _) => t.refuse_speed(speed, error, cx),
            });
        if let Some(document) = self.document(cx).filter(|_| changed.is_err()) {
            self.follow_picked(&document, window, cx);
        }
    }

    fn clip_switch(
        &self,
        id: &'static str,
        (name, on, all): (String, usize, usize),
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
        turn: fn(&mut Timeline, bool, &mut Context<Timeline>),
    ) -> AnyElement {
        let named = (name, on > 0 && on == all);
        let can_change = can_change && self.can_edit(cx) && all > 0;
        self.switch_row(id, named, can_change, t, cx, move |this, on, cx| {
            this.timeline.update(cx, |t, cx| turn(t, on, cx));
        })
        .into_any_element()
    }

    pub(in crate::inspector) fn picked_clip_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let chosen = clips::chosen(doc, &self.picked.clips);
        let Some(first) = chosen.first() else {
            return Vec::new();
        };
        let (count, clip) = (chosen.len(), Item::Clip(first.id));
        let session = self.session.read(cx);
        let cursor_in_video = session.cursor_in_video();
        let source = doc.source(first.span.source).filter(|_| count == 1);
        let file: Option<(String, &Path)> = source.map(|source| match source.kind {
            SourceKind::Recorded => (session.name().to_string(), session.dir()),
            SourceKind::Imported => named(&source.path),
        });
        let words = fl!("studio-clip-selected", clips = count);
        let mut rows = vec![
            header(words, file, t),
            self.picked
                .slider(PickedKnob::ClipSpeed)
                .clone()
                .into_any_element(),
        ];
        let are = clips::Counts::of(doc, &chosen);
        let mute = self.clip_switch(
            "picked-clip-muted",
            (
                mute_name(are.muted, are.with_sound),
                are.muted,
                are.with_sound,
            ),
            true,
            t,
            cx,
            Timeline::mute_clips,
        );
        let mute_when_sped = self.clip_switch(
            "picked-clip-muted-when-sped",
            (
                some(
                    fl!("studio-clip-mute-when-sped"),
                    are.muted_when_sped,
                    are.sped,
                ),
                are.muted_when_sped,
                are.sped,
            ),
            true,
            t,
            cx,
            Timeline::mute_when_sped,
        );
        let hide_cursor = self.clip_switch(
            "picked-clip-cursor",
            (
                some(fl!("studio-clip-hide-cursor"), are.without_cursor, count),
                are.without_cursor,
                count,
            ),
            !cursor_in_video,
            t,
            cx,
            Timeline::set_cursor_hidden,
        );
        let why = cursor_in_video.then(|| reason(fl!("studio-cursor-in-video"), t));
        rows.extend([
            column(t.metrics.row_spacing)
                .child(mute)
                .child(mute_when_sped)
                .into_any_element(),
            column(t.metrics.group_label_spacing)
                .child(hide_cursor)
                .children(why)
                .into_any_element(),
        ]);
        let duplicate = (count == 1).then(|| {
            let name = fl!("studio-menu-duplicate");
            EditorButton::new("picked-duplicate")
                .kind(ButtonKind::Bordered)
                .icon(IconName::Copy)
                .tip(with_key(name.clone(), &Run(Command::Duplicate), cx))
                .label(name)
                .disabled(!self.can_edit(cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.timeline.update(cx, |t, cx| t.duplicate((clip, 0), cx));
                }))
        });
        let remove = self
            .remove_button(clips::Clips.removal_label(count), cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.timeline
                    .update(cx, |t, cx| t.delete_selected_of(PieceKind::Clips, cx));
            }));
        rows.push(buttons(duplicate, remove));
        rows
    }
}
