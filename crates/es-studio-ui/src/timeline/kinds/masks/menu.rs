use super::{EFFECTS, icon, is_same, name};
use crate::timeline::Timeline;
use crate::timeline::menu::Choices;
use es_model::studio::MaskEffect;
use es_ui::components::{Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::Context;

pub fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
    let can_edit = timeline.can_edit(cx);
    let chosen = timeline.selected_masks(cx);
    let chosen = chosen.iter().filter_map(|item| timeline.mask(*item));
    let chosen: Vec<MaskEffect> = chosen.map(|mask| mask.what.effect).collect();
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
        MenuEntry::new(name(effect))
            .icon(icon(effect))
            .on_click(cx.listener(move |t, _, window, cx| {
                t.add_mask(effect, here.unwrap_or_else(|| t.now(cx)), window, cx);
            }))
    });
    MenuEntry::submenu(words, Menu::new().items(effects))
        .icon(IconName::Droplet)
        .disabled(!timeline.can_edit(cx) || !timeline.has_clips())
}
