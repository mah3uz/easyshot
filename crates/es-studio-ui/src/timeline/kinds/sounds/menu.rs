use super::{Sound, quieter_ops, repeat_ops};
use crate::Item;
use crate::strings::fl;
use crate::timeline::kinds::PieceKind;
use crate::timeline::menu::{go_row, split_row};
use crate::timeline::{Incoming, SettingsWanted, Timeline};
use es_model::studio::Repeat;
use es_ui::components::{Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::{Context, Modifiers, Pixels, Point, Window, point, px};

impl Timeline {
    pub(in crate::timeline) fn open_sound_menu(
        &mut self,
        item: Item,
        pointer: Option<(Point<Pixels>, Modifiers)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dragging() {
            return;
        }
        self.focus_piece(item, window, cx);
        if !self.selected_sounds(cx).contains(&item) {
            self.session.update(cx, |s, cx| s.select([item], cx));
        }
        let count = self.selected_sounds(cx).len();
        let is_muted = self.are_selected_sounds(|s| s.is_muted, cx);
        let first = self.sound(item).map_or(0, |s| s.frames.start);
        let first = first.max(self.scale.visible().start);
        let beside = self.sound_place(item, first, cx).unwrap_or_default();
        let (at, split_at) = match pointer {
            Some((at, keys)) => (at, self.split_place(at.x, keys)),
            None => {
                let playhead = self.playback.read(cx).frame();
                (beside + point(px(8.), px(8.)), playhead)
            }
        };
        let can_edit = self.can_edit(cx);
        let go = go_row().on_click(cx.listener(move |t, _, _, cx| t.go_to(item, 0, cx)));
        let split = split_row(pointer.is_some())
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.split_sounds(&[item], split_at, cx)));
        let mute = if is_muted {
            let words = fl!("studio-step-sound-unmute", sounds = count);
            MenuEntry::new(words).icon(IconName::Volume2)
        } else {
            let words = fl!("studio-step-sound-mute", sounds = count);
            MenuEntry::new(words).icon(IconName::VolumeOff)
        };
        let mute = mute
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.mute_sounds(!is_muted, cx)));
        let is_one = count == 1;
        let copy = (is_one && matches!(item, Item::FreeSound(_))).then(|| {
            MenuEntry::new(fl!("studio-menu-duplicate"))
                .icon(IconName::Copy)
                .disabled(!can_edit || self.copy_of(item, cx).is_none())
                .on_click(cx.listener(move |t, _, _, cx| t.duplicate_sound(item, cx)))
        });
        let replace = is_one.then(|| {
            MenuEntry::new(fl!("studio-sound-replace"))
                .icon(IconName::RefreshCw)
                .disabled(self.why_no_more.is_some())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Incoming::Replacement(item))))
        });
        let repeats = self.are_selected_sounds(Sound::repeats, cx);
        let repeat = MenuEntry::new(fl!("studio-menu-repeat"))
            .icon(IconName::Repeat)
            .checked(repeats)
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| {
                let change = |sound: &Sound| match repeats {
                    true => repeat_ops(sound, Repeat::No),
                    false if sound.repeats() => Vec::new(),
                    false => repeat_ops(sound, Repeat::ToEnd),
                };
                t.change_sounds(fl!("studio-step-sound-repeat"), change, cx);
            }));
        let is_quieter = self.are_selected_sounds(Sound::is_quieter, cx);
        let quieter = MenuEntry::new(fl!("studio-menu-quieter"))
            .icon(IconName::Volume1)
            .checked(is_quieter)
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| {
                let change = |sound: &Sound| quieter_ops(sound, !is_quieter);
                t.change_sounds(fl!("studio-step-sound-quieter"), change, cx);
            }));
        let settings = MenuEntry::new(fl!("studio-menu-settings"))
            .icon(IconName::Settings)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsWanted)));
        let menu = Menu::new()
            .items([go, split])
            .item(mute)
            .items(copy)
            .items(replace)
            .separator()
            .items([repeat, quieter])
            .separator()
            .item(settings)
            .separator()
            .item(self.delete_row(cx));
        self.show_menu(
            menu,
            at,
            self.focus_of(PieceKind::Sounds).clone(),
            window,
            cx,
        );
    }
}
