use super::kinds::{At, PieceKind, Pointer};
use super::points::Flag;
use super::rows::RULER;
use super::{Incoming, Timeline};
use crate::Item;
use crate::keys::{Command, Run};
use crate::strings::fl;
use crate::window::clock;
use es_ui::components::{self, Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::{AnyElement, Context, FocusHandle, Pixels, Point, SharedString, Window, point, px};
use std::ops::Range;

const WIDTH: Range<Pixels> = px(128.)..px(300.);

pub(super) struct OpenMenu {
    menu: components::OpenMenu,
    choices: Vec<(SharedString, bool)>,
    is_about: FocusHandle,
}

/// Every menu of the timeline is made of these, which keeps its rows in one order.
#[derive(Default)]
pub struct Choices {
    pub go: Option<MenuEntry>,
    pub split: Option<MenuEntry>,
    pub mute: Option<MenuEntry>,
    pub duplicate: Option<MenuEntry>,
    pub replace: Option<MenuEntry>,
    pub own: Vec<Vec<MenuEntry>>,
    pub settings: Option<MenuEntry>,
    pub remove: Option<MenuEntry>,
}

impl Choices {
    fn menu(self) -> Menu {
        let first = [self.go, self.split, self.mute, self.duplicate, self.replace];
        let first: Vec<MenuEntry> = first.into_iter().flatten().collect();
        let last = [self.settings, self.remove].map(|row| row.into_iter().collect());
        let groups = [first].into_iter().chain(self.own).chain(last);
        let groups = groups.filter(|group| !group.is_empty()).enumerate();
        groups.fold(Menu::new().width(WIDTH), |menu, (i, group)| {
            let menu = if i > 0 { menu.separator() } else { menu };
            menu.items(group)
        })
    }
}

/// A key acts at the playhead, so a row about another place does not name it.
pub fn keyed(row: MenuEntry, command: Command, is_elsewhere: bool) -> MenuEntry {
    match is_elsewhere {
        true => row,
        false => row.key(Run(command)),
    }
}

pub struct Asked {
    pub at: At,
    pub frame: i64,
    pub is_here: bool,
}

impl Asked {
    pub fn pointed_at(&self) -> Option<i64> {
        self.is_here.then_some(self.frame)
    }
}

impl Timeline {
    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }

    pub fn menu_choices(&self) -> &[(SharedString, bool)] {
        self.menu.as_ref().map_or(&[], |menu| &menu.choices)
    }

    pub(super) fn has_menu_about(&self, focus: &FocusHandle) -> bool {
        self.menu.as_ref().is_some_and(|m| m.is_about == *focus)
    }

    pub(super) fn is_about_a_flag(&self) -> bool {
        self.naming.is_some() || self.has_menu_about(&self.flag_focus)
    }

    pub(super) fn open_piece_menu(
        &mut self,
        (item, place): At,
        pointer: Option<Pointer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(kind) = PieceKind::of(item).filter(|_| !self.is_dragging()) else {
            return;
        };
        self.focus_piece(item, window, cx);
        if !self.selected(kind, cx).contains(&item) {
            self.session.update(cx, |s, cx| s.select([item], cx));
        }
        let at = pointer.map_or_else(|| self.beside(item, cx), |(at, _)| at);
        let asked = Asked {
            at: (item, place),
            frame: pointer.map_or_else(|| self.now(cx), |(at, keys)| self.split_place(at.x, keys)),
            is_here: pointer.is_some(),
        };
        let choices = self.piece_choices(kind, &asked, cx);
        self.show_menu(choices, at, self.focus_of(kind).clone(), window, cx);
    }

    fn piece_choices(&self, kind: PieceKind, asked: &Asked, cx: &mut Context<Self>) -> Choices {
        let (parts, can_edit) = (kind.parts(), self.can_edit(cx));
        let ((item, place), frame) = (asked.at, asked.frame);
        let go = MenuEntry::new(fl!("studio-menu-go"))
            .icon(IconName::SkipForward)
            .on_click(cx.listener(move |t, _, _, cx| t.go_to(item, place, cx)));
        let split = parts.can_be_split().then(|| {
            let words = if asked.is_here {
                fl!("studio-menu-split-here")
            } else {
                fl!("studio-menu-split-playhead")
            };
            let row = MenuEntry::new(words)
                .icon(IconName::Scissors)
                .disabled(!can_edit);
            let row = keyed(row, Command::Split, asked.is_here);
            row.on_click(cx.listener(move |t, _, _, cx| kind.parts().split(t, &[item], frame, cx)))
        });
        let is_alone = self.selected(kind, cx).len() == 1;
        let duplicate = (is_alone && parts.can_be_copied()).then(|| {
            MenuEntry::new(fl!("studio-menu-duplicate"))
                .icon(IconName::Copy)
                .key(Run(Command::Duplicate))
                .disabled(!can_edit || parts.copy(self, (item, place), cx).is_none())
                .on_click(cx.listener(move |t, _, _, cx| t.duplicate((item, place), cx)))
        });
        let replace = (is_alone && parts.can_be_replaced()).then(|| {
            MenuEntry::new(fl!("studio-menu-replace"))
                .icon(IconName::RefreshCw)
                .disabled(self.why_no_more.is_some())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Incoming::Replacement(item))))
        });
        let remove = MenuEntry::removing(self.delete_label(cx))
            .key(Run(Command::DeleteClips))
            .disabled(!can_edit)
            .on_click(cx.listener(|t, _, _, cx| t.delete_selected(cx)));
        Choices {
            go: Some(go),
            split,
            duplicate,
            replace,
            settings: Some(self.settings_row(kind, None, cx)),
            remove: Some(remove),
            ..parts.choices(self, asked, cx)
        }
    }

    pub(super) fn show_menu(
        &mut self,
        choices: Choices,
        at: Point<Pixels>,
        is_about: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = choices.menu();
        let choices = menu.choices();
        let closed = |this: &mut Self| this.menu = None;
        let menu = components::OpenMenu::new(menu, at, is_about.clone(), closed, window, cx);
        self.menu = Some(OpenMenu {
            menu,
            choices,
            is_about,
        });
        self.redraw(cx);
    }

    pub(super) fn open_flag_menu(
        &mut self,
        flag: &Flag,
        pointer: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dragging() {
            return;
        }
        let (id, clip) = (flag.id, flag.clip);
        self.focus_flag(id, clip, window, cx);
        let below = self.flag_place(flag.frame) + point(px(4.), px(12.));
        let can_edit = self.can_edit(cx);
        let rename = MenuEntry::new(fl!("studio-menu-rename"))
            .icon(IconName::Pencil)
            .key(Run(Command::Rename))
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, window, cx| t.start_naming(id, clip, window, cx)));
        let delete = MenuEntry::removing(fl!("studio-step-marker-delete"))
            .key(Run(Command::DeleteClips))
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.remove_marker(id, cx)));
        let choices = Choices {
            own: vec![vec![rename]],
            remove: Some(delete),
            ..Choices::default()
        };
        let at = pointer.unwrap_or(below);
        self.show_menu(choices, at, self.flag_focus.clone(), window, cx);
    }

    pub(super) fn open_ruler_menu(
        &mut self,
        pointer: Option<Pointer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dragging() {
            return;
        }
        let below = |frame| self.place(frame) + point(px(4.), px(12.));
        let (at, frame) = match pointer {
            Some((at, keys)) => (at, self.seek_place(at.x, keys)),
            None => (below(self.now(cx)), self.now(cx)),
        };
        let can_edit = self.can_edit(cx) && self.has_clips();
        let keyed = |row, command| keyed(row, command, pointer.is_some());
        let marker = MenuEntry::new(fl!("studio-step-marker-add"))
            .icon(IconName::Flag)
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, window, cx| t.add_or_name_marker(frame, window, cx)));
        let marker = keyed(marker, Command::Marker);
        let start = MenuEntry::new(fl!("studio-step-range-start"))
            .icon(IconName::ArrowRightFromLine)
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.set_range_start(frame, cx)));
        let start = keyed(start, Command::RangeStart);
        let end = MenuEntry::new(fl!("studio-step-range-end"))
            .icon(IconName::ArrowLeftFromLine)
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.set_range_end(frame, cx)));
        let end = keyed(end, Command::RangeEnd);
        let clear = MenuEntry::new(fl!("studio-step-range-clear"))
            .icon(IconName::X)
            .key(Run(Command::ClearRange))
            .disabled(!can_edit || self.range_now(cx).is_none())
            .on_click(cx.listener(|t, _, _, cx| t.clear_range(cx)));
        let choices = Choices {
            go: pointer.map(|_| self.go_there_row(frame, cx)),
            own: vec![vec![marker], vec![start, end, clear]],
            ..Choices::default()
        };
        self.show_menu(choices, at, self.ruler_focus.clone(), window, cx);
    }

    pub(super) fn open_empty_menu(
        &mut self,
        (at, keys): Pointer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dragging() {
            return;
        }
        let frame = self.split_place(at.x, keys);
        let kinds = match self.row_at(at.y, cx) {
            Some(row) => vec![PieceKind::of_row(&row)],
            None => PieceKind::ALL.to_vec(),
        };
        let adds = kinds.into_iter();
        let adds = adds.flat_map(|kind| kind.parts().adds(self, Some(frame), cx));
        let adds = adds.collect();
        let all = MenuEntry::new(fl!("studio-menu-select-all"))
            .icon(IconName::SquareDashed)
            .key(Run(Command::SelectAll))
            .disabled(!self.has_clips())
            .on_click(cx.listener(|t, _, _, cx| t.select_all(cx)));
        let choices = Choices {
            go: Some(self.go_there_row(frame, cx)),
            own: vec![adds, vec![all]],
            ..Choices::default()
        };
        let back = self.focus_of(PieceKind::Clips).clone();
        self.show_menu(choices, at, back, window, cx);
    }

    fn go_there_row(&self, frame: i64, cx: &mut Context<Self>) -> MenuEntry {
        let frame = frame.min(self.map.frames() - 1).max(0);
        let at = clock(self.map.fps().frame_start(frame));
        MenuEntry::new(fl!("studio-menu-go-there", at = at))
            .icon(IconName::SkipForward)
            .disabled(!self.has_clips())
            .on_click(cx.listener(move |t, _, _, cx| t.seek(frame, cx)))
    }

    pub(crate) fn open_menu_with_a_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(flag) = self.focused_flag(window).cloned() {
            self.open_flag_menu(&flag, None, window, cx);
        } else if let Some(track) = self.focused_track(window, cx) {
            self.open_track_menu(track, None, window, cx);
        } else if self.ruler_focus.is_focused(window) {
            self.open_ruler_menu(None, window, cx);
        } else {
            let kind = self.focused_kind(window).unwrap_or(PieceKind::Clips);
            if let Some(item) = self.stop(kind) {
                self.open_piece_menu((item, 0), None, window, cx);
            }
        }
    }

    fn beside(&self, item: Item, cx: &gpui::App) -> Point<Pixels> {
        let first = self.piece(item).map_or(0, |piece| piece.first_frame());
        let first = first.max(self.scale.visible().start);
        let row = self.row_of(item);
        let middle = row.and_then(|row| self.middle_of(row, cx));
        let down = middle.unwrap_or(px(RULER as f32));
        point(self.place(first).x + px(8.), down + px(8.))
    }

    pub(super) fn menu(&self) -> Option<AnyElement> {
        Some(self.menu.as_ref()?.menu.element())
    }
}
