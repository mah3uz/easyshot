use super::{Inspector, Said};
use crate::export::sentence;
use crate::strings::fl;
use es_engine::export::captions;
use es_model::studio::{EditDocument, Transcript};
use es_store::atomic::{write_atomic, write_new};
use es_store::naming::typed_name;
use es_studio::{Cue, srt, vtt};
use gpui::{App, AppContext, Context, Task};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subtitles {
    Srt,
    Vtt,
}

pub type Saver = Rc<dyn Fn(&Path, &str, &mut App) -> Task<Option<PathBuf>>>;

pub(super) fn ask_where(folder: &Path, name: &str, cx: &mut App) -> Task<Option<PathBuf>> {
    let chosen = cx.prompt_for_new_path(folder, Some(name));
    cx.background_spawn(async move { chosen.await.ok()?.ok()? })
}

impl Subtitles {
    pub(super) const ALL: [Subtitles; 2] = [Subtitles::Srt, Subtitles::Vtt];

    fn extension(self) -> &'static str {
        match self {
            Subtitles::Srt => "srt",
            Subtitles::Vtt => "vtt",
        }
    }

    fn text(self, cues: &[Cue]) -> String {
        match self {
            Subtitles::Srt => srt(cues),
            Subtitles::Vtt => vtt(cues),
        }
    }

    pub(super) fn label(self) -> String {
        match self {
            Subtitles::Srt => fl!("studio-captions-srt"),
            Subtitles::Vtt => fl!("studio-captions-vtt"),
        }
    }

    pub(super) fn help(self) -> String {
        match self {
            Subtitles::Srt => fl!("studio-captions-srt-help"),
            Subtitles::Vtt => fl!("studio-captions-vtt-help"),
        }
    }
}

fn write(
    kind: Subtitles,
    document: &EditDocument,
    transcript: &Transcript,
    chosen: PathBuf,
) -> Result<PathBuf, String> {
    let cues = captions(document, transcript).map_err(|e| sentence(&e, document))?;
    if cues.is_empty() {
        return Err(fl!("studio-captions-none"));
    }
    let text = kind.text(&cues);
    let extension = kind.extension();
    let is_named = chosen
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension));
    let (path, written) = if is_named {
        let written = write_atomic(&chosen, text.as_bytes());
        (chosen, written)
    } else {
        // The file chooser asked about replacing another name than this one.
        let mut path = chosen.into_os_string();
        path.push(".");
        path.push(extension);
        let path = PathBuf::from(path);
        let written = write_new(&path, text.as_bytes());
        (path, written)
    };
    match written {
        Ok(()) => Ok(path),
        Err(error) => Err(fl!("studio-captions-not-saved", reason = error.to_string())),
    }
}

impl Inspector {
    pub fn set_saver(&mut self, saver: Saver) {
        self.captions.saver = saver;
    }

    pub fn save_subtitles(&mut self, kind: Subtitles, cx: &mut Context<Self>) {
        let extension = kind.extension();
        let name = typed_name(&self.session.read(cx).name(), extension);
        let name = name.unwrap_or_else(|| format!("easyshot.{extension}"));
        let saver = self.captions.saver.clone();
        let choosing = saver(&self.paths.videos_dir(), &name, cx);
        self.captions.said = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let Some(chosen) = choosing.await else {
                return;
            };
            let now = this.update(cx, |this, cx| {
                let records = this.playback.read(cx).records().cloned();
                Some((this.document(cx)?, records?))
            });
            let Ok(Some((document, records))) = now else {
                return;
            };
            let writing = cx.background_spawn(async move {
                let transcript = records.transcript.as_ref();
                let none = || fl!("studio-captions-none");
                write(kind, &document, transcript.ok_or_else(none)?, chosen)
            });
            let written = writing.await;
            let _ = this.update(cx, |this, cx| {
                let (words, is_wrong) = match written {
                    Ok(path) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        (fl!("studio-captions-saved", name = name), false)
                    }
                    Err(why) => (why, true),
                };
                this.captions.said = Some(Said {
                    words: words.into(),
                    is_wrong,
                });
                cx.notify();
            });
        })
        .detach();
    }
}
