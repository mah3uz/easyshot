use super::arrange::clip_of;
use super::{Counts, chosen, speed_label};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::sounds::{mute_row, restorable, set_of};
use crate::timeline::kinds::{Parts, zooms};
use crate::timeline::menu::{Asked, Choices};
use es_model::studio::Speed;
use es_studio::ops::{ClipAdd, ClipSet, ClipSoundSet, Op, Ref};
use es_ui::components::{Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::{App, Context, Pixels, px};
use std::ops::Range;

const SPEEDS: [u32; 7] = [50, 75, 100, 125, 150, 200, 400];
const SPEEDS_WIDTH: Range<Pixels> = px(96.)..px(300.);

pub fn choices(timeline: &Timeline, asked: &Asked, cx: &mut Context<Timeline>) -> Choices {
    let session = timeline.session.read(cx);
    let document = session.document().cloned().unwrap_or_default();
    let cursor_in_video = session.cursor_in_video();
    let can_edit = timeline.can_edit(cx);
    let clips = chosen(&document, &timeline.selected_clips(cx));
    let first = clips.first().map(|c| c.speed_percent);
    let shared = first.filter(|speed| clips.iter().all(|c| c.speed_percent == *speed));
    let are = Counts::of(&document, &clips);
    let is_muted = are.with_sound > 0 && are.muted == are.with_sound;
    let is_muted_when_sped = are.sped > 0 && are.muted_when_sped == are.sped;
    let is_hidden = are.without_cursor == clips.len();
    let can_restore_sound = clips.iter().any(|c| !restorable(&document, c).is_empty());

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
    let mute = mute_row(is_muted, 1)
        .disabled(!can_edit || are.with_sound == 0)
        .on_click(cx.listener(move |t, _, _, cx| t.mute_clips(!is_muted, cx)));
    let mute_when_sped = MenuEntry::new(fl!("studio-menu-mute"))
        .icon(IconName::VolumeOff)
        .checked(is_muted_when_sped)
        .disabled(!can_edit || are.sped == 0)
        .on_click(cx.listener(move |t, _, _, cx| t.mute_when_sped(!is_muted_when_sped, cx)));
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
    let looks = [speed, mute_when_sped]
        .into_iter()
        .chain(restore)
        .chain([cursor]);
    Choices {
        mute: Some(mute),
        own: vec![
            looks.collect(),
            zooms::Zooms.adds(timeline, asked.pointed_at(), cx),
        ],
        ..Choices::default()
    }
}

pub fn copy(timeline: &Timeline, item: Item, cx: &App) -> Option<(String, Vec<Op>)> {
    let (id, document) = (clip_of(item)?, timeline.session.read(cx).document()?);
    let at = document.clips.iter().position(|c| c.id == id)?;
    let clip = &document.clips[at];
    let name = "copy".to_owned();
    let add = ClipAdd {
        range: clip.span.into(),
        index: Some(at + 1),
        r#as: Some(name.clone()),
    };
    let set = ClipSet {
        speed_percent: Some(clip.speed_percent),
        sped_audio: Some(clip.sped_audio),
        hide_cursor: Some(clip.hide_cursor),
        ..ClipSet::new(Ref::Name(name.clone()))
    };
    let sounds = clip.sounds.iter().map(|sound| {
        Op::from(ClipSoundSet {
            clip: Ref::Name(name.clone()),
            volume: Some(sound.volume),
            mute: Some(sound.mute),
            removed: Some(sound.removed),
            ..set_of(id, sound.audio_index)
        })
    });
    let ops = [add.into(), set.into()].into_iter().chain(sounds);
    Some((fl!("studio-step-duplicate"), ops.collect()))
}
