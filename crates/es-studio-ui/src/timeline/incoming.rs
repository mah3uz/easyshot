use super::clips::landing;
use super::gesture::Gesture;
use super::kinds::{PieceKind, captions, drawings, masks, titles};
use super::layout::same_picture;
use super::menu::Choices;
use super::rows::RULER;
use super::{NAMES, Timeline};
use crate::keys::{Command, Run};
use crate::strings::fl;
use crate::{EditError, Item};
use es_engine::player::Seek;
use es_model::studio::{
    ClipId, EditDocument, IdCounter, ImagePiece, ImagePlace, Music, SoundId, Source, SourceId,
    SourceTime, Ticks,
};
use es_project::{ImageFound, Lost, SoundFound};
use es_studio::ops::{
    Batch, ClipAdd, DuckingChange, ImageAdd, Op, Ref, SoundAdd, SoundSet, SourceAdd, Span, Split,
};
use es_studio::{TimeMap, frame_ratio, music_as_piece};
use es_ui::components::tooltip::with_key;
use es_ui::components::{EditorButton, Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::{
    Context, DragMoveEvent, EventEmitter, ExternalPaths, IntoElement, SharedString, Window, point,
    px,
};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    End,
    Before(ClipId),
    /// The moment under the playhead, which stays the same one when clips before it change.
    Playhead {
        frame: i64,
        time: SourceTime,
    },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Landing {
    pub spot: Spot,
    pub frame: i64,
    /// The middle of the images, in parts of the frame.
    pub on_picture: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Videos(Spot),
    Images(Option<i64>),
    Sounds(Option<i64>),
    Music,
    Dropped(Vec<PathBuf>, Spot, i64),
    Replacement(Item),
}

pub enum Found {
    Video { source: Source, sound_tracks: usize },
    Image(ImageFound),
    Sound(SoundFound),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Arriving {
    gap: usize,
    frame: i64,
    are_free: bool,
}

const SOUND_FILES: [&str; 11] = [
    "aac", "aif", "aiff", "flac", "m4a", "mp3", "oga", "ogg", "opus", "wav", "wma",
];

const IMAGE_FILES: [&str; 5] = ["jpeg", "jpg", "png", "svg", "webp"];

/// By their names only: what they are is known once they are read.
fn all_end_in(files: &[PathBuf], kinds: &[&[&str]]) -> bool {
    let is_one = |file: &PathBuf| {
        let ending = file.extension().map(|e| e.to_ascii_lowercase());
        let mut known = kinds.iter().copied().flatten();
        ending.is_some_and(|e| known.any(|known| e == *known))
    };
    !files.is_empty() && files.iter().all(is_one)
}

pub(crate) fn look_free(files: &[PathBuf]) -> bool {
    all_end_in(files, &[&SOUND_FILES, &IMAGE_FILES])
}

pub(crate) fn look_like_images(files: &[PathBuf]) -> bool {
    all_end_in(files, &[&IMAGE_FILES])
}

impl EventEmitter<Incoming> for Timeline {}

fn place_of(spot: Spot, doc: &EditDocument) -> (Option<Ticks>, usize) {
    let end = (None, doc.clips.len());
    let (near, time) = match spot {
        Spot::End => return end,
        Spot::Before(id) => {
            let at = doc.clips.iter().position(|c| c.id == id);
            return at.map_or(end, |at| (None, at));
        }
        Spot::Playhead { frame, time } => (frame, time),
    };
    let map = TimeMap::new(doc);
    let frame = map.frames_of(time).min_by_key(|f| (f - near).abs());
    let Some((frame, (index, clip))) = frame.and_then(|f| Some((f, map.clip_at(f)?))) else {
        return end;
    };
    if es_studio::split(&mut doc.clone(), frame).is_ok() {
        return (Some(doc.fps.frame_start(frame)), index + 1);
    }
    let clip = clip.output();
    let is_late = clip.end - frame < frame - clip.start;
    (None, index + usize::from(is_late))
}

struct Placed {
    ops: Vec<Op>,
    index: usize,
    at: Ticks,
}

fn clip_ops(videos: &[(&Source, usize)], spot: Spot, doc: &EditDocument) -> Placed {
    let (split, index) = place_of(spot, doc);
    let at = split.unwrap_or_else(|| {
        let map = TimeMap::new(doc);
        let next = map.clips().get(index);
        doc.fps
            .frame_start(next.map_or(map.frames(), |c| c.first_frame))
    });
    let split = split.map(|at| Split {
        output_at: Some(at),
        ..Split::default()
    });
    let mut ops: Vec<Op> = split.into_iter().map(Op::from).collect();
    let mut named: HashSet<SourceId> = HashSet::new();
    for (i, (source, sound_tracks)) in videos.iter().enumerate() {
        let is_there = |s: &Source| s.path == source.path;
        let id = if doc.source(source.id).is_some_and(is_there) {
            source.id.into()
        } else {
            let name = format!("added-{}", source.id);
            if named.insert(source.id) {
                ops.push(Op::from(SourceAdd {
                    kind: source.kind,
                    path: source.path.clone(),
                    camera_path: None,
                    duration: source.duration,
                    width: source.width,
                    height: source.height,
                    rotation: source.rotation,
                    fps: source.fps,
                    sound_tracks: vec![None; *sound_tracks],
                    r#as: Some(name.clone()),
                }));
            }
            Ref::Name(name)
        };
        ops.push(Op::from(ClipAdd {
            range: Span {
                source: id,
                start: Ticks::ZERO,
                end: source.duration,
            },
            index: Some(index + i),
            r#as: None,
        }));
    }
    Placed { ops, index, at }
}

fn sound_ops(sounds: &[&SoundFound], first: Ticks) -> impl Iterator<Item = Op> {
    sounds.iter().scan(first, |next, sound| {
        let at = *next;
        *next = at + sound.duration;
        let add = SoundAdd {
            path: sound.path.clone(),
            duration: sound.duration,
            at,
            start: None,
            end: None,
            r#as: None,
        };
        Some(add.into())
    })
}

fn image_ops(
    images: &[&ImageFound],
    first: Ticks,
    on_picture: Option<[f64; 2]>,
    frame_ratio: f64,
) -> impl Iterator<Item = Op> {
    (0..).zip(images).map(move |(i, image)| {
        let ratio = f64::from(image.width) / f64::from(image.height);
        let add = ImageAdd {
            path: image.path.clone(),
            at: first + Ticks(ImagePiece::LENGTH.0 * i),
            width: Some(image.width),
            height: Some(image.height),
            length: None,
            place: on_picture.map(|at| ImagePlace::first(at, ratio, frame_ratio)),
            r#as: None,
        };
        add.into()
    })
}

fn music_ops(found: &SoundFound) -> Option<Vec<Op>> {
    let music = Music::new(found.path.clone());
    let (file, piece) = music_as_piece(&music, found.duration, &mut IdCounter::default())?;
    let name = "music".to_owned();
    let add = SoundAdd {
        path: file.path,
        duration: file.duration,
        at: piece.at,
        start: None,
        end: None,
        r#as: Some(name.clone()),
    };
    let ducking = piece.ducking.map(|ducking| DuckingChange {
        enabled: Some(ducking.enabled),
        ratio: Some(ducking.ratio),
        threshold: Some(ducking.threshold),
    });
    let set = SoundSet {
        volume: Some(piece.volume),
        fade_out: Some(piece.fade_out),
        repeat: Some(piece.repeat),
        ducking: Some(ducking),
        ..SoundSet::new(Ref::<SoundId>::Name(name))
    };
    Some(vec![add.into(), set.into()])
}

fn step_name(videos: usize, images: usize, sounds: usize) -> String {
    match (videos, images, sounds) {
        (videos, 0, 0) => fl!("studio-step-add", videos = videos),
        (0, images, 0) => fl!("studio-step-add-images", images = images),
        (0, 0, sounds) => fl!("studio-step-add-sounds", sounds = sounds),
        _ => {
            let files: usize = videos + images + sounds;
            fl!("studio-step-add-files", files = files)
        }
    }
}

impl Timeline {
    fn playhead_spot(&self, cx: &gpui::App) -> Option<Spot> {
        let frame = self.playback.read(cx).frame();
        let (_, time) = self.map.source_at(frame)?;
        Some(Spot::Playhead { frame, time })
    }

    pub(crate) fn follow_files(
        &mut self,
        missing: HashSet<Lost>,
        why_no_more: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let back: HashSet<Lost> = self.missing.difference(&missing).copied().collect();
        if missing == self.missing && why_no_more == self.why_no_more {
            return;
        }
        self.missing = missing;
        self.why_no_more = why_no_more;
        self.lanes
            .update(cx, |lanes, cx| lanes.open_again(&back, cx));
        self.redraw(cx);
    }

    pub fn is_missing(&self, file: impl Into<Lost>) -> bool {
        self.missing.contains(&file.into())
    }

    /// A drag under way must not carry on over clips that have moved away from it.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        match self.gesture {
            None | Some(Gesture::Over) => {}
            Some(Gesture::Trimming(_) | Gesture::Sliding(_)) => {
                self.release(cx);
            }
            Some(_) => {
                self.cancel_gesture(cx);
            }
        }
    }

    pub(crate) fn add_found(
        &mut self,
        found: &[Found],
        landing: Landing,
        cx: &mut Context<Self>,
    ) -> Result<(), EditError> {
        self.let_go(cx);
        let Landing { spot, frame, .. } = landing;
        let Some(document) = self.session.read(cx).document().cloned() else {
            return Err(EditError::NotEditable);
        };
        let (mut videos, mut images, mut sounds) = (Vec::new(), Vec::new(), Vec::new());
        for found in found {
            match found {
                Found::Video {
                    source,
                    sound_tracks,
                } => videos.push((source, *sound_tracks)),
                Found::Image(image) => images.push(image),
                Found::Sound(sound) => sounds.push(sound),
            }
        }
        let placed = match videos.is_empty() {
            false => clip_ops(&videos, spot, &document),
            true => Placed {
                ops: Vec::new(),
                index: 0,
                at: document.fps.frame_start(frame),
            },
        };
        let ratio = frame_ratio(&document);
        let images_added = image_ops(&images, placed.at, landing.on_picture, ratio);
        let batch = Batch {
            label: Some(step_name(videos.len(), images.len(), sounds.len())),
            ..Batch::new(
                (placed.ops.into_iter())
                    .chain(images_added)
                    .chain(sound_ops(&sounds, placed.at)),
            )
        };
        let before = TimeMap::new(&document);
        let playhead = self.playback.read(cx).frame();
        self.session.update(cx, |s, cx| s.apply(&batch, cx))?;

        let after = self.document_map(cx);
        let clips = &after.clips()[placed.index..placed.index + videos.len()];
        let clips = clips.iter().map(|c| Item::Clip(c.id));
        let document = self.session.read(cx).document();
        let pieces = document.map_or(&[][..], |doc| &doc.audio.pieces);
        let pieces = pieces.iter().skip(pieces.len() - sounds.len());
        let pieces = pieces.map(|p| Item::FreeSound(p.id));
        let all = document.map_or(&[][..], |doc| &doc.images);
        let seen = all.iter().skip(all.len() - images.len());
        let seen: Vec<Item> = seen.map(|i| Item::Image(i.id)).collect();
        let first_seen = seen.first().copied().filter(|_| videos.is_empty());
        let added: Vec<Item> = clips.chain(seen).chain(pieces).collect();
        for item in added.iter().rev() {
            self.set_current(*item);
        }
        let shown = added.first().copied();
        self.session.update(cx, |s, cx| s.select(added, cx));
        let first = after.fps().nearest_frame(placed.at);
        let to = match spot {
            _ if videos.is_empty() => playhead,
            Spot::Playhead { .. } => first,
            Spot::End | Spot::Before(_) => same_picture(&before, &after, playhead),
        };
        let (this, playback) = (cx.weak_entity(), self.playback.clone());
        // After the player and the scale have been told of the edit.
        cx.defer(move |cx| {
            if to != playhead {
                playback.update(cx, |p, cx| p.seek(to, Seek::Exact, cx));
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(to) = first_seen.and_then(|image| this.best_seen((image, 0))) {
                    this.seek(to, cx);
                }
                this.scale.bring(first);
                if let Some(item) = shown {
                    this.bring_row_of(item, cx);
                }
                this.redraw(cx);
            });
        });
        Ok(())
    }

    pub(crate) fn add_music(
        &mut self,
        found: &SoundFound,
        cx: &mut Context<Self>,
    ) -> Result<(), EditError> {
        self.let_go(cx);
        let ops = music_ops(found).unwrap_or_default();
        self.edit(fl!("studio-step-add-music"), ops, cx)?;
        if let Some(music) = self.newest_sound(cx) {
            self.now_chosen(vec![music], cx);
            self.bring_later(music, cx);
        }
        Ok(())
    }

    pub fn arriving(&self, cx: &gpui::App) -> Option<i64> {
        let arriving = self.arriving.filter(|_| cx.has_active_drag())?;
        if arriving.are_free {
            return Some(arriving.frame);
        }
        let clip = self.map.clips().get(arriving.gap);
        Some(clip.map_or(self.map.frames(), |c| c.first_frame))
    }

    pub(super) fn files_over(
        &mut self,
        event: &DragMoveEvent<ExternalPaths>,
        cx: &mut Context<Self>,
    ) {
        let (at, keys) = (event.event.position, event.event.modifiers);
        let is_over = event.bounds.contains(&at) && self.why_no_more.is_none();
        let are_free = look_free(event.drag(cx).paths());
        let arriving = is_over.then(|| Arriving {
            gap: self.nearest_join(self.scale.frame(self.across(at.x))),
            frame: self.split_place(at.x, keys),
            are_free,
        });
        if arriving != self.arriving {
            self.arriving = arriving;
            self.redraw(cx);
        }
    }

    fn nearest_join(&self, frame: f64) -> usize {
        let clips = self.map.clips().iter();
        let middles = clips.map(|c| c.first_frame as f64 + c.frames as f64 / 2.);
        landing(middles, frame)
    }

    fn spot_at(&self, join: usize) -> Spot {
        let clip = self.map.clips().get(join);
        clip.map_or(Spot::End, |clip| Spot::Before(clip.id))
    }

    pub(super) fn drop_files(&mut self, files: &ExternalPaths, cx: &mut Context<Self>) {
        let arriving = self.arriving.take();
        let spot = arriving.map_or(Spot::End, |a| self.spot_at(a.gap));
        let frame = arriving.map_or(self.frame, |a| a.frame);
        cx.emit(Incoming::Dropped(files.paths().to_vec(), spot, frame));
        self.redraw(cx);
    }

    pub fn open_add_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dragging() || self.why_no_more.is_some() {
            return;
        }
        let below = self.room.origin + point(px(8.) - NAMES, px(RULER as f32 - 4.));
        let videos = self.videos_menu(cx);
        let video = MenuEntry::submenu(fl!("studio-add-video"), videos).icon(IconName::Film);
        let image = Incoming::Images(None);
        let image = self.files_row(fl!("studio-add-image"), IconName::Images, image, cx);
        let sound = Incoming::Sounds(None);
        let sound = self.files_row(fl!("studio-add-sound"), IconName::AudioLines, sound, cx);
        let music = self.files_row(
            fl!("studio-add-music"),
            IconName::Music,
            Incoming::Music,
            cx,
        );
        let zoom = MenuEntry::new(fl!("studio-add-zoom"))
            .icon(IconName::ZoomIn)
            .key(Run(Command::AddZoom))
            .disabled(!self.has_clips())
            .on_click(cx.listener(|this, _, window, cx| this.add_zoom_here(window, cx)));
        let words = [fl!("studio-drawing-text"), fl!("studio-add-shape")];
        let [text, shape] = drawings::add_rows(self, words, None, cx);
        let title = titles::add_row(self, fl!("studio-add-title"), None, cx);
        let mask = masks::add_row(self, fl!("studio-add-mask"), None, cx);
        let words = [text, shape, title]
            .into_iter()
            .chain(captions::add_row(self, cx));
        let choices = Choices {
            own: vec![
                vec![video, image, sound, music],
                words.collect(),
                vec![zoom, mask],
            ],
            ..Choices::default()
        };
        let back = self.focus_of(PieceKind::Clips).clone();
        self.show_menu(choices, below, back, window, cx);
    }

    fn files_row(
        &self,
        words: String,
        icon: IconName,
        wanted: Incoming,
        cx: &mut Context<Self>,
    ) -> MenuEntry {
        MenuEntry::new(words)
            .icon(icon)
            .disabled(self.why_no_more.is_some())
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(wanted.clone())))
    }

    fn videos_menu(&self, cx: &mut Context<Self>) -> Menu {
        let end = fl!("studio-add-at-end");
        let end = self.files_row(end, IconName::SkipForward, Incoming::Videos(Spot::End), cx);
        let playhead = self.playhead_spot(cx);
        let here = Incoming::Videos(playhead.unwrap_or(Spot::End));
        let words = fl!("studio-add-at-playhead");
        let here = self.files_row(words, IconName::UnfoldVertical, here, cx);
        let here = if playhead.is_none() {
            here.disabled(true)
        } else {
            here
        };
        Menu::new().items([end, here])
    }

    pub(super) fn add_videos_row(&self, here: Option<i64>, cx: &mut Context<Self>) -> MenuEntry {
        if let Some(frame) = here {
            let spot = self.spot_at(self.nearest_join(frame as f64));
            let words = fl!("studio-menu-add-video-here");
            return self.files_row(words, IconName::Film, Incoming::Videos(spot), cx);
        }
        MenuEntry::submenu(fl!("studio-menu-add-video"), self.videos_menu(cx))
            .icon(IconName::Film)
            .disabled(self.why_no_more.is_some())
    }

    pub(super) fn add_images_row(&self, here: Option<i64>, cx: &mut Context<Self>) -> MenuEntry {
        let words = if here.is_some() {
            fl!("studio-menu-add-image-here")
        } else {
            fl!("studio-menu-add-image")
        };
        self.files_row(words, IconName::Images, Incoming::Images(here), cx)
    }

    pub(super) fn add_sounds_rows(
        &self,
        here: Option<i64>,
        cx: &mut Context<Self>,
    ) -> [MenuEntry; 2] {
        let words = if here.is_some() {
            fl!("studio-menu-add-sound-here")
        } else {
            fl!("studio-menu-add-sound")
        };
        let sound = self.files_row(words, IconName::AudioLines, Incoming::Sounds(here), cx);
        let music = fl!("studio-menu-add-music");
        let music = self.files_row(music, IconName::Music, Incoming::Music, cx);
        [sound, music]
    }

    pub(super) fn add_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let why = self.why_no_more.clone();
        let help = || with_key(fl!("studio-add-help"), &Run(Command::AddMenu), cx);
        EditorButton::new("add")
            .icon(IconName::Plus)
            .label(fl!("studio-add"))
            .height(px(28.))
            .disabled(why.is_some())
            .tip(why.unwrap_or_else(help))
            .on_click(cx.listener(|this, _, window, cx| this.open_add_menu(window, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::document;
    use super::*;

    fn at(doc: &EditDocument, frame: i64) -> Spot {
        let (_, time) = TimeMap::new(doc)
            .source_at(frame)
            .unwrap_or_else(|| panic!());
        Spot::Playhead { frame, time }
    }

    #[test]
    fn the_playhead_splits_a_clip_only_where_both_halves_can_stay() {
        let doc = document(&[(0, 10, 100), (20, 30, 100)]);
        let place = |frame| place_of(at(&doc, frame), &doc);
        assert_eq!(place(150), (Some(doc.fps.frame_start(150)), 1));
        assert_eq!(place(450), (Some(doc.fps.frame_start(450)), 2));
        assert_eq!(place(0), (None, 0));
        assert_eq!(place(1), (None, 0), "too short a first half");
        assert_eq!(place(299), (None, 1));
        assert_eq!(place(300), (None, 1));
        assert_eq!(place(599), (None, 2));
    }

    #[test]
    fn a_place_holds_while_other_clips_come_and_go() {
        let doc = document(&[(0, 10, 100), (20, 30, 100), (40, 50, 100)]);
        let (spot, before) = (at(&doc, 450), Spot::Before(doc.clips[1].id));
        let mut without_first = doc.clone();
        without_first.clips.remove(0);
        let half = doc.fps.frame_start(150);
        assert_eq!(place_of(spot, &without_first), (Some(half), 1));
        assert_eq!(place_of(before, &without_first), (None, 0));
        let mut gone = doc.clone();
        gone.clips.remove(1);
        assert_eq!(place_of(spot, &gone), (None, 2));
        assert_eq!(place_of(before, &gone), (None, 2));
    }
}
