use super::CaptionsWanted;
use crate::inspector::{Subtitles, captions_shown};
use crate::strings::fl;
use crate::timeline::SettingsWanted;
use crate::timeline::Timeline;
use crate::timeline::kinds::PieceKind;
use crate::timeline::menu::{Asked, Choices};
use es_ui::components::{Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::Context;

pub fn choices(timeline: &Timeline, asked: &Asked, cx: &mut Context<Timeline>) -> Choices {
    let item = asked.at.0;
    let is_alone = timeline.selected(PieceKind::Captions, cx).len() == 1;
    let edit = MenuEntry::new(fl!("studio-menu-caption-edit"))
        .icon(IconName::Pencil)
        .disabled(!is_alone || !timeline.can_edit(cx))
        .on_click(cx.listener(move |t, _, window, cx| t.edit_caption(item, window, cx)));
    Choices {
        own: vec![vec![edit]],
        ..Choices::default()
    }
}

pub fn hide(timeline: &Timeline, cx: &mut Context<Timeline>) -> MenuEntry {
    let (step, op) = captions_shown(false);
    MenuEntry::new(step.clone())
        .icon(IconName::EyeOff)
        .disabled(!timeline.can_edit(cx))
        .on_click(cx.listener(move |t, _, _, cx| t.change(step.clone(), op.clone(), cx)))
}

pub fn save(cx: &mut Context<Timeline>) -> MenuEntry {
    let kinds = Subtitles::ALL.map(|kind| {
        MenuEntry::new(kind.label())
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(CaptionsWanted::Subtitles(kind))))
    });
    MenuEntry::submenu(fl!("studio-captions-save"), Menu::new().items(kinds))
        .icon(IconName::Captions)
}

pub fn add_row(timeline: &Timeline, cx: &mut Context<Timeline>) -> Option<MenuEntry> {
    let row = MenuEntry::new(fl!("studio-tab-captions"))
        .icon(IconName::Captions)
        .on_click(cx.listener(|_, _, _, cx| {
            cx.emit(SettingsWanted {
                kind: PieceKind::Captions,
                track: None,
            });
        }));
    (!timeline.captions.is_shown).then_some(row)
}
