use super::{Missing, What};
use crate::strings::fl;
use es_model::studio::MIN_CLIP;
use es_project::Error;
use es_render::picture::PictureProblem;
use gpui::SharedString;
use std::fmt::Display;
use std::io::ErrorKind;
use std::path::Path;

pub fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

pub fn missing(missing: &Missing, more: usize) -> SharedString {
    let name = name(&missing.path);
    let words = match missing.what {
        What::Source(_) => fl!("studio-missing-source", name = name),
        What::Sound(_) => fl!("studio-missing-sound", name = name),
        What::Image(_) => fl!("studio-missing-image", name = name),
        What::Wallpaper => fl!("studio-missing-wallpaper", name = name),
        What::Watermark => fl!("studio-missing-watermark", name = name),
        What::Music => fl!("studio-missing-music", name = name),
    };
    match more {
        0 => words.into(),
        more => format!("{words} {}", fl!("studio-missing-more", files = more)).into(),
    }
}

pub fn not_added(error: &impl Display) -> SharedString {
    fl!("studio-not-added", reason = error.to_string()).into()
}

pub fn refusal(name: String, error: &Error) -> SharedString {
    use es_media::Error as Media;
    match error {
        Error::Folder(_) => fl!("studio-not-a-file", name = name),
        Error::NotAVideo(_) => fl!("studio-not-a-video", name = name),
        Error::SoundOnly(_) => fl!("studio-no-picture", name = name),
        Error::Silent(_) => fl!("studio-silent", name = name),
        Error::ShortSound(_) => {
            let seconds = MIN_CLIP.to_seconds();
            fl!("studio-sound-too-short", name = name, seconds = seconds)
        }
        Error::Sound { .. } => fl!("studio-not-a-sound", name = name),
        Error::Image { why, .. } => return not_an_image(name, *why),
        Error::File { source, .. } if source.kind() == ErrorKind::NotFound => {
            fl!("studio-file-missing", name = name)
        }
        Error::ToolMissing(tool) => fl!("studio-adding-needs", tool = (*tool)),
        Error::Gif(_) => fl!("studio-gif", name = name),
        Error::InProject(_) => fl!("studio-in-project", name = name),
        Error::Movie { source, .. } => match source {
            Media::NotFound(_) => fl!("studio-file-missing", name = name),
            Media::Tool(tool, _) => fl!("studio-adding-needs", tool = (*tool)),
            _ => fl!("studio-file-damaged", name = name),
        },
        Error::Shorter { needed, found } => fl!(
            "studio-misfit-shorter",
            name = name,
            found = format!("{:.1}", found.to_seconds()),
            needed = format!("{:.1}", needed.to_seconds())
        ),
        Error::OtherShape { width, height } => fl!(
            "studio-misfit-shape",
            name = name,
            width = width.to_string(),
            height = height.to_string()
        ),
        Error::FewerSoundTracks { needed, found } => fl!(
            "studio-misfit-tracks",
            name = name,
            found = (*found),
            needed = (*needed)
        ),
        Error::Locked(_) => fl!("studio-held-unknown"),
        error => fl!("studio-not-used", name = name, reason = error.to_string()),
    }
    .into()
}

fn not_an_image(name: String, why: PictureProblem) -> SharedString {
    match why {
        PictureProblem::File(ErrorKind::NotFound) => fl!("studio-file-missing", name = name),
        PictureProblem::NotAFile => fl!("studio-not-a-file", name = name),
        PictureProblem::Svg | PictureProblem::Gif | PictureProblem::OtherKind => {
            fl!("studio-not-an-image", name = name)
        }
        PictureProblem::Moving => fl!("studio-image-moves", name = name),
        PictureProblem::TooLarge => fl!("studio-image-too-large", name = name),
        PictureProblem::Damaged => fl!("studio-image-damaged", name = name),
        why @ PictureProblem::File(_) => {
            fl!("studio-not-used", name = name, reason = why.to_string())
        }
    }
    .into()
}

pub fn not_used(name: String, error: &impl Display) -> SharedString {
    fl!("studio-not-used", name = name, reason = error.to_string()).into()
}
