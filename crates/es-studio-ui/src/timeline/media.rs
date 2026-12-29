use super::lanes::Lanes;
use crate::playback::CACHE;
use es_media::{LaneError, Peaks, Thumb, Thumbs};
use es_model::AudioTrack;
use es_model::studio::{EditDocument, SoundMedia, SoundTrack, SourceId, Ticks};
use es_project::Lost;
use es_render::beautify::wallpaper::shrink;
use es_render::picture::{PictureFile, PictureProblem};
use es_ui::convert::render_image;
use gpui::{AppContext, Context, ImageId, RenderImage, Task};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

enum Lane<T> {
    Opening { _task: Task<()> },
    Open(T),
    Failed,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Movie {
    path: PathBuf,
    rotation: u16,
}

type Track = (PathBuf, usize);

/// Enough for a row of images on a 3× display.
const STILL: u32 = 96;

#[derive(Clone)]
pub struct Picture {
    pub image: Arc<RenderImage>,
    pub is_settled: bool,
}

pub struct Media {
    folder: PathBuf,
    wake: async_channel::Sender<()>,
    thumbs: HashMap<Movie, Lane<Thumbs>>,
    peaks: HashMap<Track, Lane<Peaks>>,
    images: HashMap<(SourceId, Ticks, u32), Arc<RenderImage>>,
    stills: HashMap<PathBuf, Lane<Arc<RenderImage>>>,
    _listening: Task<()>,
}

pub fn later(doc: &EditDocument, track: &SoundTrack) -> Ticks {
    let offsets = doc.source(track.source).map(|s| s.offsets);
    let offsets = offsets.unwrap_or_default();
    match track.role {
        Some(AudioTrack::Mic) => offsets.mic,
        Some(AudioTrack::System) => offsets.system,
        None => Ticks::ZERO,
    }
}

fn movie(doc: &EditDocument, source: SourceId) -> Option<Movie> {
    let source = doc.source(source)?;
    Some(Movie {
        path: source.path.clone(),
        rotation: source.rotation,
    })
}

fn sound(doc: &EditDocument, media: SoundMedia) -> Option<Track> {
    Some(match media {
        SoundMedia::Track {
            source,
            audio_index,
        } => (doc.source(source)?.path.clone(), audio_index as usize),
        SoundMedia::File { file } => (doc.audio.file(file)?.path.clone(), 0),
    })
}

fn image(thumb: &Thumb) -> Option<Arc<RenderImage>> {
    let buffer = image::RgbaImage::from_raw(thumb.width, thumb.height, thumb.bgra.to_vec())?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// It covers a square of this side, whatever its shape is.
fn still(file: &Path) -> Result<Arc<RenderImage>, LaneError> {
    let failed = |why: PictureProblem| LaneError::Failed(why.to_string());
    let whole = PictureFile::open(file).and_then(PictureFile::read);
    let whole = whole.map_err(failed)?;
    let shortest = whole.width().min(whole.height());
    let factor = f64::from(STILL) / f64::from(shortest);
    let small = if factor < 1. {
        shrink(&whole, factor)
    } else {
        Some(whole)
    };
    let image = small.and_then(|small| render_image(&small));
    image.ok_or_else(|| failed(PictureProblem::Damaged))
}

impl Media {
    pub fn new(folder: PathBuf, cx: &mut Context<Lanes>) -> Self {
        let (wake, woken) = async_channel::bounded(1);
        let listening = cx.spawn(async move |this, cx| {
            while woken.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Media {
            folder,
            wake,
            thumbs: HashMap::new(),
            peaks: HashMap::new(),
            images: HashMap::new(),
            stills: HashMap::new(),
            _listening: listening,
        }
    }

    pub fn open(&mut self, doc: &EditDocument, cx: &mut Context<Lanes>) {
        let played: HashSet<SourceId> = doc.clips.iter().map(|c| c.span.source).collect();
        for movie in played.iter().filter_map(|id| movie(doc, *id)) {
            if self.thumbs.contains_key(&movie) {
                continue;
            }
            let (key, rotation) = (movie.clone(), movie.rotation);
            let open = move |source: &Path, cache: &Path, ready| {
                Thumbs::open(source, rotation, cache, ready)
            };
            let put = move |media: &mut Media, lane| {
                media.thumbs.insert(key, lane);
            };
            let lane = self.start(&movie.path, open, put, cx);
            self.thumbs.insert(movie, lane);
        }
        let heard = doc.audio.tracks.iter();
        let heard = heard.filter(|t| played.contains(&t.source));
        let heard = heard.map(|t| SoundMedia::Track {
            source: t.source,
            audio_index: t.audio_index,
        });
        let heard = heard.chain(doc.audio.pieces.iter().map(|p| p.media));
        for track in heard.filter_map(|media| sound(doc, media)) {
            if self.peaks.contains_key(&track) {
                continue;
            }
            let (key, index) = (track.clone(), track.1);
            let open =
                move |source: &Path, cache: &Path, ready| Peaks::open(source, index, cache, ready);
            let put = move |media: &mut Media, lane| {
                media.peaks.insert(key, lane);
            };
            let lane = self.start(&track.0, open, put, cx);
            self.peaks.insert(track, lane);
        }
        for path in doc.images.iter().map(|image| &image.path) {
            if self.stills.contains_key(path) {
                continue;
            }
            let key = path.clone();
            let put = move |media: &mut Media, lane| {
                media.stills.insert(key, lane);
            };
            let lane = self.start(path, |file, _, _| still(file), put, cx);
            self.stills.insert(path.clone(), lane);
        }
    }

    pub fn still(&self, path: &Path) -> Option<Arc<RenderImage>> {
        match self.stills.get(path)? {
            Lane::Open(image) => Some(image.clone()),
            Lane::Opening { .. } | Lane::Failed => None,
        }
    }

    fn start<T: Send + 'static>(
        &self,
        path: &Path,
        open: impl FnOnce(&Path, &Path, Box<dyn Fn() + Send>) -> Result<T, LaneError> + Send + 'static,
        put: impl FnOnce(&mut Media, Lane<T>) + 'static,
        cx: &mut Context<Lanes>,
    ) -> Lane<T> {
        let (source, cache) = (self.folder.join(path), self.folder.join(CACHE));
        let wake = self.wake.clone();
        let opening = cx.background_spawn(async move {
            let ready = Box::new(move || {
                let _ = wake.try_send(());
            });
            open(&source, &cache, ready)
        });
        let task = cx.spawn(async move |this, cx| {
            let lane = opening.await.map_or_else(
                |error| {
                    tracing::warn!(%error, "a timeline lane stays plain");
                    Lane::Failed
                },
                Lane::Open,
            );
            let _ = this.update(cx, |this, cx| {
                put(&mut this.media, lane);
                cx.notify();
            });
        });
        Lane::Opening { _task: task }
    }

    pub fn pictures(
        &mut self,
        doc: &EditDocument,
        source: SourceId,
        times: &[Ticks],
        height: u32,
    ) -> Vec<Option<Picture>> {
        let lane = movie(doc, source).and_then(|movie| self.thumbs.get(&movie));
        let Some(Lane::Open(thumbs)) = lane else {
            return vec![None; times.len()];
        };
        let made = thumbs.want(times, height);
        let mut picture = |thumb: Thumb| {
            let key = (source, thumb.time, thumb.height);
            let known = self.images.get(&key).cloned();
            let image = known.or_else(|| image(&thumb))?;
            self.images.insert(key, image.clone());
            Some(Picture {
                image,
                is_settled: thumb.settled,
            })
        };
        made.into_iter().map(|t| t.and_then(&mut picture)).collect()
    }

    pub fn keep_only(&mut self, shown: &HashSet<ImageId>, cx: &mut Context<Lanes>) {
        for (_, image) in self.images.extract_if(|_, i| !shown.contains(&i.id)) {
            cx.drop_image(image, None);
        }
    }

    pub fn peaks(&self, doc: &EditDocument, media: SoundMedia) -> Option<&Peaks> {
        match self.peaks.get(&sound(doc, media)?)? {
            Lane::Open(peaks) if !peaks.is_empty() => Some(peaks),
            _ => None,
        }
    }

    pub fn is_listening(&self) -> bool {
        let is_opening = |still: &Lane<_>| matches!(still, Lane::Opening { .. });
        let mut stills = self.stills.values();
        stills.any(is_opening)
            || self.peaks.values().any(|lane| match lane {
                Lane::Opening { .. } => true,
                Lane::Open(peaks) => !peaks.is_complete() && peaks.error().is_none(),
                Lane::Failed => false,
            })
    }

    /// As with `stop`, what this gives is dropped off the UI thread.
    pub fn forget(
        &mut self,
        doc: &EditDocument,
        files: &HashSet<Lost>,
        cx: &mut Context<Lanes>,
    ) -> impl Send + 'static + use<> {
        let paths = files.iter().filter_map(|file| match file {
            Lost::Source(id) => doc.source(*id).map(|s| &s.path),
            Lost::Sound(id) => doc.audio.file(*id).map(|f| &f.path),
            Lost::Image(id) => doc.images.iter().find(|i| i.id == *id).map(|i| &i.path),
        });
        let paths: HashSet<&PathBuf> = paths.collect();
        for (_, still) in self.stills.extract_if(|path, _| paths.contains(path)) {
            if let Some(image) = still.opened() {
                cx.drop_image(image, None);
            }
        }
        let thumbs = self
            .thumbs
            .extract_if(|movie, _| paths.contains(&movie.path));
        let thumbs: Vec<Thumbs> = thumbs.filter_map(|(_, lane)| lane.opened()).collect();
        let peaks = self.peaks.extract_if(|(path, _), _| paths.contains(path));
        let peaks: Vec<Peaks> = peaks.filter_map(|(_, lane)| lane.opened()).collect();
        (thumbs, peaks)
    }

    /// Dropping what this gives waits for programs to end, which is not for the UI thread.
    pub fn stop(&mut self) -> impl Send + 'static + use<> {
        let thumbs = std::mem::take(&mut self.thumbs).into_values();
        let peaks = std::mem::take(&mut self.peaks).into_values();
        let thumbs: Vec<Thumbs> = thumbs.filter_map(Lane::opened).collect();
        let peaks: Vec<Peaks> = peaks.filter_map(Lane::opened).collect();
        (thumbs, peaks)
    }
}

impl<T> Lane<T> {
    fn opened(self) -> Option<T> {
        match self {
            Lane::Open(lane) => Some(lane),
            Lane::Opening { .. } | Lane::Failed => None,
        }
    }
}
