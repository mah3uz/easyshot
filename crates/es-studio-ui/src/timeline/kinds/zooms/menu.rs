use super::zoom_of;
use crate::keys::Command;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::At;
use crate::timeline::menu::{Choices, keyed};
use es_studio::ops::{Op, Ref, ZoomAdd, ZoomSet};
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use gpui::Context;

pub fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
    let chosen = timeline.selected_zooms(cx);
    let mut zooms = timeline.zooms().iter();
    let is_locked = zooms.all(|z| z.what.locked || !chosen.contains(&z.what.id));
    let lock = if is_locked {
        fl!("studio-step-zoom-unlock", zooms = chosen.len())
    } else {
        fl!("studio-step-zoom-lock", zooms = chosen.len())
    };
    let lock = MenuEntry::new(lock)
        .icon(IconName::Lock)
        .disabled(!timeline.can_edit(cx))
        .on_click(cx.listener(move |t, _, _, cx| t.lock_zooms(!is_locked, cx)));
    Choices {
        own: vec![vec![lock]],
        ..Choices::default()
    }
}

pub fn add(timeline: &Timeline, here: Option<i64>, cx: &mut Context<Timeline>) -> MenuEntry {
    let words = if here.is_some() {
        fl!("studio-menu-add-zoom-here")
    } else {
        fl!("studio-menu-add-zoom")
    };
    let row = MenuEntry::new(words).icon(IconName::ZoomIn);
    keyed(row, Command::AddZoom, here.is_some())
        .disabled(!timeline.can_edit(cx) || !timeline.has_clips())
        .on_click(cx.listener(move |t, _, window, cx| {
            t.add_zoom(here.unwrap_or_else(|| t.now(cx)), window, cx);
        }))
}

pub fn copy(timeline: &Timeline, (item, place): At) -> Option<(String, Vec<Op>)> {
    let zoom = timeline.zoomed(zoom_of(item)?)?;
    let frames = &zoom.stretches.get(place)?.frames;
    let length = frames.end - frames.start;
    let range = timeline.room_for_a_zoom(frames.end, length).ok()?;
    let name = "copy".to_owned();
    let add = ZoomAdd {
        range: range.into(),
        scale: Some(zoom.what.scale),
        focus: Some(zoom.what.focus),
        ease: Some(zoom.what.ease),
        r#as: Some(name.clone()),
    };
    let lock = zoom.what.locked.then(|| {
        Op::from(ZoomSet {
            locked: Some(true),
            ..ZoomSet::new(Ref::Name(name))
        })
    });
    let ops = [add.into()].into_iter().chain(lock);
    Some((fl!("studio-step-zoom-duplicate"), ops.collect()))
}
