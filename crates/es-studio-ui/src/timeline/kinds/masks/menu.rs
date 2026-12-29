use super::{EFFECTS, icon, is_same, name};
use crate::keys::Command;
use crate::timeline::Timeline;
use crate::timeline::menu::{Choices, keyed};
use es_model::studio::{Mask, MaskEffect};
use es_ui::components::{Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::Context;

pub fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
    let can_edit = timeline.can_edit(cx);
    let chosen = timeline.chosen_levelled::<Mask>(cx).into_iter();
    let chosen: Vec<MaskEffect> = chosen.map(|mask| mask.effect).collect();
    let effects = EFFECTS.map(|effect| {
        MenuEntry::new(name(effect))
            .icon(icon(effect))
            .checked(chosen.iter().all(|other| is_same(*other, effect)))
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.set_mask_effect(effect, cx)))
    });
    Choices {
        own: vec![effects.into()],
        ..Choices::default()
    }
}

pub fn add_row(
    timeline: &Timeline,
    words: String,
    here: Option<i64>,
    cx: &mut Context<Timeline>,
) -> MenuEntry {
    let effects = EFFECTS.map(|effect| {
        let row = MenuEntry::new(name(effect)).icon(icon(effect));
        let row = match effect {
            MaskEffect::Blur { .. } => keyed(row, Command::AddBlur, here.is_some()),
            MaskEffect::Highlight { .. } => keyed(row, Command::AddHighlight, here.is_some()),
            MaskEffect::Pixelate { .. } => row,
        };
        row.on_click(cx.listener(move |t, _, window, cx| {
            t.add_mask(effect, here.unwrap_or_else(|| t.now(cx)), window, cx);
        }))
    });
    MenuEntry::submenu(words, Menu::new().items(effects))
        .icon(IconName::Droplet)
        .disabled(!timeline.can_edit(cx) || !timeline.has_clips())
}
