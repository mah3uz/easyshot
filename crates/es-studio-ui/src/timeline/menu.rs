use super::Timeline;
use super::clips::speed_label;
use super::kinds::PieceKind;
use super::points::Flag;
use super::rows::RULER;
use super::sounds::restorable;
use crate::Item;
use crate::keys::{Command, Run};
use crate::strings::fl;
use es_model::studio::{Clip, ClipId, SpedAudio, Speed, ZoomId};
use es_studio::ClipEditError;
use es_studio::ops::{ClipSet, Op};
use es_ui::components::{self, Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::{
    AnyElement, Context, FocusHandle, Modifiers, MouseDownEvent, Pixels, Point, Window, point, px,
};
use std::ops::Range;

const SPEEDS: [u32; 7] = [50, 75, 100, 125, 150, 200, 400];
const WIDTH: Range<Pixels> = px(128.)..px(300.);
const SPEEDS_WIDTH: Range<Pixels> = px(96.)..px(300.);

pub(super) struct OpenMenu {
    menu: components::OpenMenu,
    is_a_flags: bool,
}

impl Timeline {
    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }

    pub(super) fn is_about_a_flag(&self) -> bool {
        let menu = self.menu.as_ref();
        self.naming.is_some() || menu.is_some_and(|menu| menu.is_a_flags)
    }

    pub(super) fn open_menu(
        &mut self,
        id: ClipId,
        pointer: Option<(Point<Pixels>, Modifiers)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dragging() {
            return;
        }
        self.focus_piece(Item::Clip(id), window, cx);
        if !self.selected_clips(cx).contains(&id) {
            let item = Item::Clip(id);
            self.session.update(cx, |s, cx| s.select([item], cx));
        }
        let at = pointer.map_or_else(|| self.beside_clip(id), |(at, _)| at);
        let split_at = match pointer {
            Some((at, keys)) => self.split_place(at.x, keys),
            None => self.playback.read(cx).frame(),
        };
        let menu = self.clip_menu(pointer.is_some(), split_at, cx);
        self.show_menu(
            menu,
            at,
            self.focus_of(PieceKind::Clips).clone(),
            window,
            cx,
        );
    }

    fn clip_menu(&self, is_here: bool, split_at: i64, cx: &mut Context<Self>) -> Menu {
        let session = self.session.read(cx);
        let document = session.document().cloned().unwrap_or_default();
        let cursor_in_video = session.cursor_in_video();
        let can_edit = self.can_edit(cx);
        let chosen = self.selected_clips(cx);
        let clips = document.clips.iter().filter(|c| chosen.contains(&c.id));
        let clips: Vec<&Clip> = clips.collect();
        let first = clips.first().map(|c| c.speed_percent);
        let shared = first.filter(|speed| clips.iter().all(|c| c.speed_percent == *speed));
        let mut sped = clips.iter().filter(|c| c.speed_percent != Speed::NORMAL);
        let has_sped = sped.clone().next().is_some();
        let is_muted = has_sped && sped.all(|c| c.sped_audio == SpedAudio::Mute);
        let is_hidden = clips.iter().all(|c| c.hide_cursor);
        let can_restore_sound = clips.iter().any(|c| !restorable(&document, c).is_empty());

        let split = split_row(is_here)
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.split(split_at, cx)));
        let speeds = SPEEDS.iter().filter_map(|p| Speed::from_percent(*p).ok());
        let speeds = speeds.map(|speed| {
            MenuEntry::new(speed_label(speed))
                .checked(shared == Some(speed))
                .on_click(cx.listener(move |t, _, _, cx| t.set_speed(speed, cx)))
        });
        let speeds = Menu::new().width(SPEEDS_WIDTH).items(speeds);
        let speed = MenuEntry::submenu(fl!("studio-menu-speed"), speeds)
            .icon(IconName::Timer)
            .disabled(!can_edit);
        let mute = MenuEntry::new(fl!("studio-menu-mute"))
            .icon(IconName::VolumeOff)
            .checked(is_muted)
            .disabled(!can_edit || !has_sped)
            .on_click(cx.listener(move |t, _, _, cx| t.set_muted(!is_muted, cx)));
        let restore = can_restore_sound.then(|| {
            MenuEntry::new(fl!("studio-step-sound-restore"))
                .icon(IconName::Volume2)
                .disabled(!can_edit)
                .on_click(cx.listener(|t, _, _, cx| t.restore_sounds(cx)))
        });
        let cursor = if cursor_in_video {
            fl!("studio-menu-cursor-in-video")
        } else {
            fl!("studio-menu-hide-cursor")
        };
        let cursor = MenuEntry::new(cursor)
            .icon(IconName::MousePointer2Off)
            .checked(is_hidden && !cursor_in_video)
            .disabled(!can_edit || cursor_in_video)
            .on_click(cx.listener(move |t, _, _, cx| t.set_cursor_hidden(!is_hidden, cx)));
        Menu::new()
            .width(WIDTH)
            .items([split, self.add_zoom_row(split_at, cx)])
            .separator()
            .items([speed, mute])
            .items(restore)
            .item(cursor)
            .separator()
            .item(self.delete_row(cx))
    }

    pub(super) fn show_menu(
        &mut self,
        menu: Menu,
        at: Point<Pixels>,
        focus_after: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_a_flags = focus_after == self.flag_focus;
        let closed = |this: &mut Self| this.menu = None;
        let menu = components::OpenMenu::new(menu, at, focus_after, closed, window, cx);
        self.menu = Some(OpenMenu { menu, is_a_flags });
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
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, window, cx| t.start_naming(id, clip, window, cx)));
        let delete = MenuEntry::removing(fl!("studio-step-marker-delete"))
            .key(Run(Command::DeleteClips))
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.remove_marker(id, cx)));
        let menu = Menu::new().items([rename, delete]);
        let at = pointer.unwrap_or(below);
        self.show_menu(menu, at, self.flag_focus.clone(), window, cx);
    }

    pub(super) fn open_zoom_lane_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dragging() {
            return;
        }
        let frame = self.split_place(event.position.x, event.modifiers);
        let menu = Menu::new().item(self.add_zoom_row(frame, cx));
        self.show_menu(
            menu,
            event.position,
            self.focus_of(PieceKind::Clips).clone(),
            window,
            cx,
        );
    }

    pub(super) fn open_zoom_menu(
        &mut self,
        id: ZoomId,
        bar: usize,
        pointer: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dragging() {
            return;
        }
        self.focus_piece(Item::Zoom(id), window, cx);
        if !self.selected_zooms(cx).contains(&id) {
            let item = Item::Zoom(id);
            self.session.update(cx, |s, cx| s.select([item], cx));
        }
        let zooms = self.zooms().iter();
        let mut chosen = zooms.filter(|z| self.selected_zooms(cx).contains(&z.cue.id));
        let is_locked = chosen.all(|z| z.cue.locked);
        let count = self.selected_zooms(cx).len();
        let first = self.zooms().iter().find(|z| z.cue.id == id);
        let first = first.map_or(0, |z| z.stretches[0].frames.start);
        let below = self.zoom_place(first) + point(px(8.), px(20.));
        let go =
            go_row().on_click(cx.listener(move |t, _, _, cx| t.go_to(Item::Zoom(id), bar, cx)));
        let lock = if is_locked {
            fl!("studio-step-zoom-unlock", zooms = count)
        } else {
            fl!("studio-step-zoom-lock", zooms = count)
        };
        let lock = MenuEntry::new(lock)
            .icon(IconName::Lock)
            .disabled(!self.can_edit(cx))
            .on_click(cx.listener(move |t, _, _, cx| t.lock_zooms(!is_locked, cx)));
        let menu = Menu::new().items([go, lock]).separator();
        let menu = menu.item(self.delete_row(cx));
        let at = pointer.unwrap_or(below);
        self.show_menu(
            menu,
            at,
            self.focus_of(PieceKind::Zooms).clone(),
            window,
            cx,
        );
    }

    pub(super) fn open_sound_menu(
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
        let is_muted = self.are_selected_sounds_muted(cx);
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
        let menu = Menu::new().items([go, split, mute]).separator();
        let menu = menu.item(self.delete_row(cx));
        self.show_menu(
            menu,
            at,
            self.focus_of(PieceKind::Sounds).clone(),
            window,
            cx,
        );
    }

    pub(crate) fn open_menu_with_a_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(flag) = self.focused_flag(window).cloned() {
            self.open_flag_menu(&flag, None, window, cx);
        } else if let Some(id) = self.focused_zoom(window) {
            self.open_zoom_menu(id, 0, None, window, cx);
        } else if let Some(item) = self.focused_sound(window) {
            self.open_sound_menu(item, None, window, cx);
        } else if let Some(id) = self.tab_stop() {
            self.open_menu(id, None, window, cx);
        }
    }

    fn beside_clip(&self, id: ClipId) -> Point<Pixels> {
        let clip = self.map.clips().iter().find(|c| c.id == id);
        let left = clip.map_or(0., |c| self.scale.x(c.first_frame as f64));
        let left = left.clamp(0., self.scale.width());
        let down = RULER + self.clips_top + 32.;
        self.room.origin + point(px(left as f32 + 16.), px(down as f32))
    }

    pub(super) fn menu(&self) -> Option<AnyElement> {
        Some(self.menu.as_ref()?.menu.element())
    }

    fn add_zoom_row(&self, frame: i64, cx: &mut Context<Self>) -> MenuEntry {
        MenuEntry::new(fl!("studio-menu-add-zoom"))
            .icon(IconName::ZoomIn)
            .disabled(!self.can_edit(cx))
            .on_click(cx.listener(move |t, _, window, cx| t.add_zoom(frame, window, cx)))
    }

    fn delete_row(&self, cx: &mut Context<Self>) -> MenuEntry {
        MenuEntry::removing(self.delete_label(cx))
            .key(Run(Command::DeleteClips))
            .disabled(!self.can_edit(cx))
            .on_click(cx.listener(|t, _, _, cx| t.delete_selected(cx)))
    }

    fn set_clips(
        &mut self,
        label: String,
        change: impl Fn(&Clip) -> Option<ClipSet>,
        cx: &mut Context<Self>,
    ) -> Result<(), crate::EditError> {
        let Some(document) = self.session.read(cx).document().cloned() else {
            return Ok(());
        };
        let chosen = self.selected_clips(cx);
        let clips = document.clips.iter().filter(|c| chosen.contains(&c.id));
        let ops = clips.filter_map(change).map(Op::from).collect();
        self.edit(label, ops, cx)
    }

    fn set_speed(&mut self, speed: Speed, cx: &mut Context<Self>) {
        let set = |clip: &Clip| {
            (clip.speed_percent != speed).then(|| ClipSet {
                speed_percent: Some(speed),
                ..ClipSet::new(clip.id)
            })
        };
        let Err(error) = self.set_clips(fl!("studio-step-speed"), set, cx) else {
            return;
        };
        let document = self.session.read(cx).document().cloned();
        let is_too_short = document.is_some_and(|document| {
            self.selected_clips(cx).into_iter().any(|id| {
                let tried = es_studio::set_speed(&mut (*document).clone(), id, speed);
                matches!(tried, Err(ClipEditError::TooShort { .. }))
            })
        });
        let why = if is_too_short {
            let least = es_model::studio::MIN_CLIP.to_seconds();
            fl!("studio-speed-too-short", seconds = least)
        } else {
            error.to_string()
        };
        self.refuse(why.into(), cx);
    }

    fn set_muted(&mut self, is_muted: bool, cx: &mut Context<Self>) {
        let (label, sped_audio) = if is_muted {
            (fl!("studio-step-mute"), SpedAudio::Mute)
        } else {
            (fl!("studio-step-unmute"), SpedAudio::KeepPitch)
        };
        let set = |clip: &Clip| {
            let is_sped = clip.speed_percent != Speed::NORMAL;
            (is_sped && clip.sped_audio != sped_audio).then(|| ClipSet {
                sped_audio: Some(sped_audio),
                ..ClipSet::new(clip.id)
            })
        };
        if let Err(error) = self.set_clips(label, set, cx) {
            self.refuse(error.to_string().into(), cx);
        }
    }

    fn set_cursor_hidden(&mut self, is_hidden: bool, cx: &mut Context<Self>) {
        let label = if is_hidden {
            fl!("studio-step-hide-cursor")
        } else {
            fl!("studio-step-show-cursor")
        };
        let set = |clip: &Clip| {
            (clip.hide_cursor != is_hidden).then(|| ClipSet {
                hide_cursor: Some(is_hidden),
                ..ClipSet::new(clip.id)
            })
        };
        if let Err(error) = self.set_clips(label, set, cx) {
            self.refuse(error.to_string().into(), cx);
        }
    }
}

fn go_row() -> MenuEntry {
    MenuEntry::new(fl!("studio-menu-zoom-go")).icon(IconName::SkipForward)
}

fn split_row(is_here: bool) -> MenuEntry {
    let words = if is_here {
        fl!("studio-menu-split-here")
    } else {
        fl!("studio-menu-split-playhead")
    };
    MenuEntry::new(words).icon(IconName::Scissors)
}
