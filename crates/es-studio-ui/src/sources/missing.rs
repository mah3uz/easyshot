use super::{Sources, Wanted, words};
use crate::State;
use crate::inspector::Wanted as Choice;
use crate::window::Fix;
use es_model::BackgroundStyle;
use es_model::studio::{EditDocument, ImageId, SoundFileId, SoundMedia, SourceId};
use es_project::{HeldBy, Lost, sources_of};
use gpui::{AppContext, Context, SharedString};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Source(SourceId),
    Sound(SoundFileId),
    Image(ImageId),
    Wallpaper,
    Watermark,
    Music,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub what: What,
    pub path: PathBuf,
}

impl What {
    pub(super) fn lost(self) -> Option<Lost> {
        match self {
            What::Source(id) => Some(id.into()),
            What::Sound(id) => Some(id.into()),
            What::Image(id) => Some(id.into()),
            What::Wallpaper | What::Watermark | What::Music => None,
        }
    }
}

/// Only what the video needs: a source that no clip plays can be gone.
fn named(doc: &EditDocument) -> Vec<Missing> {
    let played: HashSet<SourceId> = doc.clips.iter().map(|c| c.span.source).collect();
    let sources = doc.sources.iter().filter(|s| played.contains(&s.id));
    let sources = sources.map(|s| (What::Source(s.id), s.path.clone()));
    let sounds = doc.audio.files.iter();
    let sounds = sounds.filter(|f| {
        let media = SoundMedia::File { file: f.id };
        doc.audio.pieces.iter().any(|p| p.media == media)
    });
    let sounds = sounds.map(|f| (What::Sound(f.id), f.path.clone()));
    let images = doc.images.iter();
    let images = images.map(|i| (What::Image(i.id), i.path.clone()));
    let wallpaper = match &doc.style.background {
        BackgroundStyle::Wallpaper { path } => Some((What::Wallpaper, path.clone())),
        _ => None,
    };
    let watermark = doc.style.watermark.as_ref();
    let watermark = watermark.map(|w| (What::Watermark, w.image.clone()));
    let music = doc.audio.music.as_ref().filter(|m| m.volume > 0.);
    let music = music.map(|m| (What::Music, m.path.clone()));
    sources
        .chain(sounds)
        .chain(images)
        .chain(wallpaper)
        .chain(watermark)
        .chain(music)
        .map(|(what, path)| Missing { what, path })
        .collect()
}

/// A project whose own movie is gone does not open, but its list of sources can still be read.
fn movie(dir: &Path) -> Vec<Missing> {
    let first = sources_of(dir).ok().and_then(|s| s.into_iter().next());
    let movie = first.map(|s| Missing {
        what: What::Source(s.id),
        path: s.path,
    });
    movie.into_iter().collect()
}

pub(crate) struct Bar {
    pub message: SharedString,
    pub misfit: Option<SharedString>,
    pub fixes: Vec<Fix>,
    pub is_busy: bool,
}

impl Sources {
    pub fn missing(&self) -> &[Missing] {
        &self.missing
    }

    pub fn misfit(&self) -> Option<&SharedString> {
        self.misfit.as_ref()
    }

    pub(super) fn look_for_new_names(&mut self, cx: &mut Context<Self>) {
        let doc = self.session.read(cx).document();
        if doc.is_some_and(|doc| named(doc) != self.named) {
            self.look(cx);
        }
    }

    pub fn look(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        if *session.state() == State::Opening {
            return;
        }
        let dir = session.dir().to_path_buf();
        let named = session.document().map(|doc| named(doc));
        self.named = named.clone().unwrap_or_default();
        let looking = cx.background_spawn(async move {
            let mut files = named.unwrap_or_else(|| movie(&dir));
            files.retain(|m| !dir.join(&m.path).is_file());
            files
        });
        self.looking = Some(cx.spawn(async move |this, cx| {
            let missing = looking.await;
            let _ = this.update(cx, |this, cx| this.looked(missing, cx));
        }));
    }

    fn looked(&mut self, missing: Vec<Missing>, cx: &mut Context<Self>) {
        if missing == self.missing {
            return;
        }
        let before = std::mem::replace(&mut self.missing, missing);
        let is_back = |m: &Missing| !self.missing.contains(m) && self.named.contains(m);
        if before.iter().any(is_back) {
            self.playback.update(cx, |p, cx| p.start_again(cx));
        }
        self.misfit = None;
        self.tell_timeline(cx);
    }

    pub(crate) fn bar(&self, cx: &gpui::App) -> Option<Bar> {
        let first = self.missing.first()?;
        let inspector = self.inspector.read(cx);
        let refused = |wanted| inspector.refused(wanted).cloned();
        let another = vec![Fix::ChooseAnother, Fix::Remove];
        let (fixes, misfit) = match first.what {
            What::Source(_) => (vec![Fix::FindFile], self.misfit.clone()),
            What::Sound(_) | What::Image(_) => {
                (vec![Fix::FindFile, Fix::Remove], self.misfit.clone())
            }
            What::Wallpaper => (another, refused(Choice::Wallpaper)),
            What::Watermark => (another, refused(Choice::Watermark)),
            What::Music => (vec![Fix::Remove], None),
        };
        // Two images can show the same file.
        let files: HashSet<&PathBuf> = self.missing.iter().map(|m| &m.path).collect();
        Some(Bar {
            message: words::missing(first, files.len() - 1),
            misfit,
            fixes,
            is_busy: self.is_relinking,
        })
    }

    pub fn find_file(&mut self, cx: &mut Context<Self>) {
        let Some(lost) = self.missing.first().and_then(|m| m.what.lost()) else {
            return;
        };
        let wanted = match lost {
            Lost::Source(_) => Wanted::LostVideo,
            Lost::Sound(_) => Wanted::LostSound,
            Lost::Image(_) => Wanted::LostImage,
        };
        let choosing = (self.chooser)(wanted, cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = choosing.await.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| this.relink(lost, path, cx));
        })
        .detach();
    }

    fn relink(&mut self, lost: Lost, path: PathBuf, cx: &mut Context<Self>) {
        if self.is_relinking {
            return;
        }
        self.is_relinking = true;
        self.misfit = None;
        self.tell_timeline(cx);
        let name = words::name(&path);
        let session = self.session.clone();
        let has_failed = matches!(session.read(cx).state(), State::Failed(_));
        let relinking = if has_failed {
            let dir = session.read(cx).dir().to_path_buf();
            cx.background_spawn(
                async move { es_project::relink(&dir, HeldBy::Window, lost, &path) },
            )
        } else {
            session.update(cx, |session, cx| session.relink(lost, path, cx))
        };
        cx.spawn(async move |this, cx| {
            let relinked = relinking.await;
            let _ = this.update(cx, |this, cx| {
                this.is_relinking = false;
                match relinked {
                    Ok(()) => this.session.update(cx, |s, cx| s.try_again(cx)),
                    Err(error) => {
                        tracing::warn!(%error, "a file was not put in place of the missing one");
                        this.misfit = Some(words::refusal(name, &error));
                    }
                }
                this.tell_timeline(cx);
            });
        })
        .detach();
    }

    pub fn choose_another(&mut self, cx: &mut Context<Self>) {
        let wanted = match self.missing.first().map(|m| m.what) {
            Some(What::Wallpaper) => Choice::Wallpaper,
            Some(What::Watermark) => Choice::Watermark,
            Some(What::Source(_) | What::Sound(_) | What::Image(_) | What::Music) | None => return,
        };
        self.inspector.update(cx, |i, cx| i.choose(wanted, cx));
    }

    pub fn remove(&mut self, cx: &mut Context<Self>) {
        match self.missing.first().map(|m| m.what) {
            Some(What::Wallpaper) => self.inspector.update(cx, |inspector, cx| {
                inspector.set_background(BackgroundStyle::None, cx);
            }),
            Some(What::Watermark) => self
                .inspector
                .update(cx, |inspector, cx| inspector.remove_watermark(cx)),
            Some(What::Sound(id)) => {
                self.timeline.update(cx, |t, cx| t.remove_file(id, cx));
            }
            Some(What::Image(id)) => {
                self.timeline
                    .update(cx, |t, cx| t.remove_image_file(id, cx));
            }
            Some(What::Music) => self
                .inspector
                .update(cx, |inspector, cx| inspector.remove_music(cx)),
            Some(What::Source(_)) | None => {}
        }
    }
}
