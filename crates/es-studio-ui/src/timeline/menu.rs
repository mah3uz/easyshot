use super::Timeline;
use super::pieces::speed_label;
use super::points::Flag;
use super::rows::RULER;
use super::sounds::restorable;
use crate::Item;
use crate::keys::{Command, Run};
use crate::strings::fl;
use es_model::studio::{Clip, ClipId, EditDocument, SpedAudio, Speed, ZoomId};
use es_studio::ClipEditError;
use es_studio::ops::{ClipSet, Op};
use es_ui::icons::IconName;
use gpui::{
    AnyElement, Context, DismissEvent, Entity, Focusable, IntoElement, Modifiers, MouseDownEvent,
    ParentElement, Pixels, Point, Subscription, Window, anchored, deferred, point, px,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Side};

const SPEEDS: [u32; 7] = [50, 75, 100, 125, 150, 200, 400];
/// Also how far from the right of the window the speeds still open to the right.
const WIDEST: Pixels = px(300.);

type Act = Box<dyn Fn(&mut Timeline, &mut Context<Timeline>)>;

pub(super) struct OpenMenu {
    menu: Entity<PopupMenu>,
    at: Point<Pixels>,
    is_a_flags: bool,
    _closed: Subscription,
}

struct About {
    can_edit: bool,
    speed: Option<Speed>,
    has_other_speed: bool,
    is_muted: bool,
    is_cursor_hidden: bool,
    cursor_in_video: bool,
    can_restore_sound: bool,
    delete: String,
}

fn about(
    document: &EditDocument,
    clips: &[&Clip],
    can_edit: bool,
    cursor_in_video: bool,
    delete: String,
) -> About {
    let first = clips.first().map(|c| c.speed_percent);
    let sped = clips.iter().filter(|c| c.speed_percent != Speed::NORMAL);
    About {
        can_edit,
        speed: first.filter(|speed| clips.iter().all(|c| c.speed_percent == *speed)),
        has_other_speed: sped.clone().next().is_some(),
        is_muted: sped.clone().next().is_some()
            && sped.clone().all(|c| c.sped_audio == SpedAudio::Mute),
        is_cursor_hidden: clips.iter().all(|c| c.hide_cursor),
        cursor_in_video,
        can_restore_sound: clips.iter().any(|c| !restorable(document, c).is_empty()),
        delete,
    }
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
        self.current = Some(id);
        window.focus(&self.focus, cx);
        if !self.selected_clips(cx).contains(&id) {
            let item = Item::Clip(id);
            self.session.update(cx, |s, cx| s.select([item], cx));
        }
        let at = pointer.map_or_else(|| self.beside_clip(id), |(at, _)| at);
        let split_at = match pointer {
            Some((at, keys)) => self.split_place(at.x, keys),
            None => self.playback.read(cx).frame(),
        };
        let split = split_words(pointer.is_some());
        let session = self.session.read(cx);
        let document = session.document().cloned().unwrap_or_default();
        let chosen = self.selected_clips(cx);
        let clips = document.clips.iter().filter(|c| chosen.contains(&c.id));
        let clips: Vec<&Clip> = clips.collect();
        let about = about(
            &document,
            &clips,
            self.can_edit(cx),
            session.cursor_in_video(),
            self.delete_label(cx),
        );
        let this = cx.entity();
        let focus = self.focus.clone();
        let menu = PopupMenu::build(window, cx, |menu, window, cx| {
            let menu = menu
                .action_context(focus)
                .check_side(Side::Right)
                .max_w(WIDEST);
            rows(menu, &this, &about, (split, split_at), window, cx)
        });
        self.show_menu(menu, at, false, window, cx);
    }

    pub(super) fn show_menu(
        &mut self,
        menu: Entity<PopupMenu>,
        at: Point<Pixels>,
        is_a_flags: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        menu.focus_handle(cx).focus(window, cx);
        self.menu = Some(OpenMenu {
            _closed: cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
                this.menu = None;
                cx.notify();
            }),
            menu,
            at,
            is_a_flags,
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
        let focus = self.flag_focus.clone();
        let [rename, delete] = [(); 2].map(|()| cx.entity());
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let rename = PopupMenuItem::new(fl!("studio-menu-rename"))
                .icon(Icon::new(IconName::Pencil))
                .disabled(!can_edit)
                .on_click(move |_, window, cx| {
                    rename.update(cx, |t, cx| t.start_naming(id, clip, window, cx));
                });
            let delete = PopupMenuItem::new(fl!("studio-step-marker-delete"))
                .icon(Icon::new(IconName::Trash))
                .action(Box::new(Run(Command::DeleteClips)))
                .disabled(!can_edit)
                .on_click(move |_, _, cx| delete.update(cx, |t, cx| t.remove_marker(id, cx)));
            menu.action_context(focus).item(rename).item(delete)
        });
        self.show_menu(menu, pointer.unwrap_or(below), true, window, cx);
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
        let add = add_zoom_item(&cx.entity(), frame).disabled(!self.can_edit(cx));
        let menu = PopupMenu::build(window, cx, |menu, _, _| menu.item(add));
        self.show_menu(menu, event.position, false, window, cx);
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
        self.current_zoom = Some(id);
        window.focus(&self.zoom_focus, cx);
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
        let (can_edit, focus) = (self.can_edit(cx), self.zoom_focus.clone());
        let [go, lock, remove] = [(); 3].map(|()| cx.entity());
        let delete = self.delete_label(cx);
        let lock_words = if is_locked {
            fl!("studio-step-zoom-unlock", zooms = count)
        } else {
            fl!("studio-step-zoom-lock", zooms = count)
        };
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let go = PopupMenuItem::new(fl!("studio-menu-zoom-go"))
                .icon(Icon::new(IconName::SkipForward))
                .on_click(move |_, _, cx| go.update(cx, |t, cx| t.go_to_zoom(id, bar, cx)));
            let lock = PopupMenuItem::new(lock_words)
                .icon(Icon::new(IconName::Lock))
                .disabled(!can_edit)
                .on_click(move |_, _, cx| lock.update(cx, |t, cx| t.lock_zooms(!is_locked, cx)));
            let remove = PopupMenuItem::new(delete)
                .icon(Icon::new(IconName::Trash))
                .action(Box::new(Run(Command::DeleteClips)))
                .disabled(!can_edit)
                .on_click(move |_, _, cx| remove.update(cx, |t, cx| t.delete_selected(cx)));
            let menu = menu.action_context(focus).item(go).item(lock);
            menu.separator().item(remove)
        });
        self.show_menu(menu, pointer.unwrap_or(below), false, window, cx);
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
        self.current_sound = Some(item);
        window.focus(&self.sound_focus, cx);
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
        let split_words = split_words(pointer.is_some());
        let (mute_words, mute_icon) = if is_muted {
            let words = fl!("studio-step-sound-unmute", sounds = count);
            (words, IconName::Volume2)
        } else {
            let words = fl!("studio-step-sound-mute", sounds = count);
            (words, IconName::VolumeOff)
        };
        let remove_words = self.delete_label(cx);
        let (can_edit, focus) = (self.can_edit(cx), self.sound_focus.clone());
        let [go, split, mute, remove] = [(); 4].map(|()| cx.entity());
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let go = PopupMenuItem::new(fl!("studio-menu-zoom-go"))
                .icon(Icon::new(IconName::SkipForward))
                .on_click(move |_, _, cx| go.update(cx, |t, cx| t.go_to_sound(item, cx)));
            let split = PopupMenuItem::new(split_words)
                .icon(Icon::new(IconName::Scissors))
                .disabled(!can_edit)
                .on_click(move |_, _, cx| {
                    split.update(cx, |t, cx| t.split_sounds(&[item], split_at, cx));
                });
            let mute = PopupMenuItem::new(mute_words)
                .icon(Icon::new(mute_icon))
                .disabled(!can_edit)
                .on_click(move |_, _, cx| mute.update(cx, |t, cx| t.mute_sounds(!is_muted, cx)));
            let remove = PopupMenuItem::new(remove_words)
                .icon(Icon::new(IconName::Trash))
                .action(Box::new(Run(Command::DeleteClips)))
                .disabled(!can_edit)
                .on_click(move |_, _, cx| remove.update(cx, |t, cx| t.delete_selected(cx)));
            let menu = menu.action_context(focus).item(go).item(split).item(mute);
            menu.separator().item(remove)
        });
        self.show_menu(menu, at, false, window, cx);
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
        let open = self.menu.as_ref()?;
        // Opens upwards near the foot of the window, so that no row is under the pointer yet.
        let menu = anchored().position(open.at).child(open.menu.clone());
        Some(deferred(menu).with_priority(1).into_any_element())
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

fn split_words(is_here: bool) -> String {
    if is_here {
        fl!("studio-menu-split-here")
    } else {
        fl!("studio-menu-split-playhead")
    }
}

fn add_zoom_item(timeline: &Entity<Timeline>, frame: i64) -> PopupMenuItem {
    let timeline = timeline.clone();
    PopupMenuItem::new(fl!("studio-menu-add-zoom"))
        .icon(Icon::new(IconName::ZoomIn))
        .on_click(move |_, window, cx| {
            timeline.update(cx, |timeline, cx| timeline.add_zoom(frame, window, cx));
        })
}

fn rows(
    menu: PopupMenu,
    timeline: &Entity<Timeline>,
    about: &About,
    (split, split_at): (String, i64),
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let act = |label: String, act: Act| {
        let timeline = timeline.clone();
        PopupMenuItem::new(label)
            .on_click(move |_, _, cx| timeline.update(cx, |timeline, cx| act(timeline, cx)))
    };
    let split = act(split, Box::new(move |t, cx| t.split(split_at, cx)))
        .icon(Icon::new(IconName::Scissors))
        .disabled(!about.can_edit);
    let zoom = add_zoom_item(timeline, split_at).disabled(!about.can_edit);
    let menu = menu.item(split).item(zoom).separator();
    let chosen = about.speed;
    let timer = Icon::new(IconName::Timer);
    let menu = if about.can_edit {
        let timeline = timeline.clone();
        menu.submenu_with_icon(
            Some(timer),
            fl!("studio-menu-speed"),
            window,
            cx,
            move |menu, _, _| {
                let speeds = SPEEDS.iter().filter_map(|p| Speed::from_percent(*p).ok());
                speeds.fold(menu.min_w(px(96.)), |menu, speed| {
                    let timeline = timeline.clone();
                    let item = PopupMenuItem::new(speed_label(speed))
                        .checked(chosen == Some(speed))
                        .on_click(move |_, _, cx| {
                            timeline.update(cx, |timeline, cx| timeline.set_speed(speed, cx));
                        });
                    menu.item(item)
                })
            },
        )
    } else {
        let speed = PopupMenuItem::new(fl!("studio-menu-speed"));
        menu.item(speed.icon(timer).disabled(true))
    };
    let is_muted = about.is_muted;
    let mute = act(
        fl!("studio-menu-mute"),
        Box::new(move |t, cx| t.set_muted(!is_muted, cx)),
    )
    .icon(Icon::new(IconName::VolumeOff))
    .checked(is_muted)
    .disabled(!about.can_edit || !about.has_other_speed);
    let is_hidden = about.is_cursor_hidden;
    let cursor = if about.cursor_in_video {
        fl!("studio-menu-cursor-in-video")
    } else {
        fl!("studio-menu-hide-cursor")
    };
    let cursor = act(
        cursor,
        Box::new(move |t, cx| t.set_cursor_hidden(!is_hidden, cx)),
    )
    .icon(Icon::new(IconName::MousePointer2Off))
    .checked(is_hidden && !about.cursor_in_video)
    .disabled(!about.can_edit || about.cursor_in_video);
    let delete = act(
        about.delete.clone(),
        Box::new(|t, cx| t.delete_selected(cx)),
    )
    .icon(Icon::new(IconName::Trash))
    .action(Box::new(Run(Command::DeleteClips)))
    .disabled(!about.can_edit);
    let restore = about.can_restore_sound.then(|| {
        let words = fl!("studio-step-sound-restore");
        act(words, Box::new(|t, cx| t.restore_sounds(cx)))
            .icon(Icon::new(IconName::Volume2))
            .disabled(!about.can_edit)
    });
    let menu = restore.into_iter().fold(menu.item(mute), PopupMenu::item);
    menu.item(cursor).separator().item(delete)
}
