use super::arrange::clip_of;
use super::speed_label;
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::sounds::{restorable, set_of};
use crate::timeline::kinds::{Parts, zooms};
use crate::timeline::menu::{Asked, Choices};
use es_model::studio::{Clip, SpedAudio, Speed};
use es_studio::ClipEditError;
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
    let chosen = timeline.selected_clips(cx);
    let clips = document.clips.iter().filter(|c| chosen.contains(&c.id));
    let clips: Vec<&Clip> = clips.collect();
    let first = clips.first().map(|c| c.speed_percent);
    let shared = first.filter(|speed| clips.iter().all(|c| c.speed_percent == *speed));
    let mut sped = clips.iter().filter(|c| c.speed_percent != Speed::NORMAL);
    let has_sped = sped.clone().next().is_some();
    let is_muted = has_sped && sped.all(|c| c.sped_audio == SpedAudio::Mute);
    let is_hidden = clips.iter().all(|c| c.hide_cursor);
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
    let looks = [speed, mute].into_iter().chain(restore).chain([cursor]);
    Choices {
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

impl Timeline {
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
