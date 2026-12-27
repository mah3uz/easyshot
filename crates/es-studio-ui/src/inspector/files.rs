use super::{Inspector, audio};
use crate::playback::CACHE;
use crate::strings::fl;
use es_media::LaneError;
use es_render::beautify::wallpaper::decode_wallpaper;
use es_store::wallpapers;
use gpui::{App, AppContext, Context, PathPromptOptions, SharedString, Task};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Wallpaper,
    Watermark,
    Music,
}

impl Wanted {
    pub(super) fn prompt(self) -> String {
        match self {
            Wanted::Wallpaper => fl!("studio-choose-wallpaper"),
            Wanted::Watermark => fl!("studio-choose-watermark"),
            Wanted::Music => fl!("studio-choose-music"),
        }
    }
}

pub type Chooser = Rc<dyn Fn(Wanted, &mut App) -> Task<Option<PathBuf>>>;

pub(super) fn ask_for_a_file(wanted: Wanted, cx: &mut App) -> Task<Option<PathBuf>> {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(wanted.prompt().into()),
    });
    cx.background_spawn(async move { chosen.await.ok()?.ok()??.into_iter().next() })
}

/// Wallpapers are never read through a link, and a watermark that cannot be read stops the picture.
fn usable(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;
    decode_wallpaper(&wallpapers::read(&path)?).map(|_| path)
}

fn check(wanted: Wanted, path: &Path, cache: &Path) -> Result<PathBuf, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if wanted != Wanted::Music {
        return usable(path).ok_or_else(|| fl!("studio-not-a-picture", name = name));
    }
    match audio::check_sound(path, cache) {
        Ok(()) => std::path::absolute(path).map_err(|e| e.to_string()),
        Err(LaneError::NoFfmpeg) => Err(fl!("studio-sound-needs", tool = "ffmpeg")),
        Err(error) => {
            tracing::warn!(%error, "the music was not used");
            Err(fl!("studio-not-a-sound", name = name))
        }
    }
}

impl Inspector {
    pub fn set_chooser(&mut self, chooser: Chooser) {
        self.chooser = chooser;
    }

    pub fn refused(&self, wanted: Wanted) -> Option<&SharedString> {
        let (what, why) = self.refused.as_ref()?;
        (*what == wanted).then_some(why)
    }

    pub fn choose(&mut self, wanted: Wanted, cx: &mut Context<Self>) {
        let choosing = (self.chooser)(wanted, cx);
        let cache = self.session.read(cx).dir().join(CACHE);
        cx.spawn(async move |this, cx| {
            let Some(path) = choosing.await else {
                return;
            };
            let checked = cx.background_spawn(async move { check(wanted, &path, &cache) });
            let checked = checked.await;
            let _ = this.update(cx, |this, cx| {
                this.refused = None;
                match (checked, wanted) {
                    (Ok(path), Wanted::Wallpaper) => this.add_wallpaper(path, cx),
                    (Ok(path), Wanted::Watermark) => this.set_watermark(path, cx),
                    (Ok(path), Wanted::Music) => this.set_music(path, cx),
                    (Err(why), _) => this.refused = Some((wanted, why.into())),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
