use super::Detail;
use super::facts::{length, warnings};
use es_model::ShapeKind;
use es_model::studio::*;
use es_project::Project;
use es_studio::length_in_video;
use serde::Serialize;
use std::path::Path;

const LISTED: usize = 6;
const LONGEST: usize = 40;

pub(super) fn outline(dir: &Path, project: &Project, detail: Detail) -> String {
    let doc = project.editor.document();
    let full = detail == Detail::Full;
    let mut out = Vec::new();
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let source: i64 = doc.sources.iter().map(|s| s.duration.0).sum();
    let size = doc
        .sources
        .first()
        .map_or_else(String::new, |s| format!(" | {}x{}", s.width, s.height));
    out.push(format!(
        "Recording {} rev {} | {} s of source -> {} s of video{size} @{} fps",
        data(&name),
        doc.rev,
        secs(Ticks(source)),
        secs(length(doc)),
        (doc.fps.as_f64() * 1000.0).round() / 1000.0,
    ));
    out.push("Times below are seconds in the source.".to_owned());

    let mut list = |title: &str, items: Vec<String>| {
        let count = items.len();
        if count == 0 {
            out.push(format!("{title}: none"));
        } else if full {
            out.push(format!("{title} ({count}):"));
            out.extend(items.into_iter().map(|item| format!("  {item}")));
        } else {
            let shown = items[..count.min(LISTED)].join(" | ");
            let more = match count.saturating_sub(LISTED) {
                0 => String::new(),
                n => format!(" | and {n} more"),
            };
            out.push(format!("{title} ({count}): {shown}{more}"));
        }
    };

    let sources = doc.sources.iter().map(|s| {
        let file = data(&s.path.to_string_lossy());
        format!("{} {file} 0-{}", s.id, secs(s.duration))
    });
    list("Sources", sources.collect());
    let tracks = doc.audio.tracks.iter().map(|t| {
        let role = t.role.as_ref().map_or_else(|| "unknown".to_owned(), word);
        let volume = volume(t.volume, t.mute);
        format!("{} track {} {role} {volume}", t.source, t.audio_index)
    });
    list("Sound", tracks.collect());
    let clips = doc.clips.iter().map(|c| {
        let mut text = format!("{} {}", c.id, span(c.span));
        let percent = c.speed_percent.percent();
        if percent != 100 {
            text += &format!(" x{}", f64::from(percent) / 100.0);
            if c.sped_audio == SpedAudio::Mute {
                text += " muted";
            }
        }
        if c.hide_cursor {
            text += " cursor hidden";
        }
        text
    });
    list("Clips", clips.collect());
    let clip_sounds = doc.clips.iter().flat_map(|c| {
        c.sounds.iter().map(|s| {
            let state = match s.removed {
                true => "removed".to_owned(),
                false => volume(s.volume, s.mute),
            };
            format!("{} track {} {state}", c.id, s.audio_index)
        })
    });
    let clip_sounds: Vec<String> = clip_sounds.collect();
    if !clip_sounds.is_empty() {
        list("Changed clip sound", clip_sounds);
    }
    if !doc.audio.pieces.is_empty() {
        let pieces = doc.audio.pieces.iter().map(|p| {
            let (from, to) = (secs(p.at), secs(p.at + length_in_video(doc, p)));
            let name = media_name(doc, p.media);
            let mut text = format!("{} {name} {from}-{to} {}", p.id, volume(p.volume, p.mute));
            if p.repeat != Repeat::No {
                text += " repeats";
            }
            if p.is_ducked() {
                text += " quieter under speech";
            }
            text
        });
        list("Sound pieces, in seconds of the video", pieces.collect());
    }
    if !doc.images.is_empty() {
        let images = doc.images.iter().map(|i| {
            let name = data(&i.path.to_string_lossy());
            let (from, to) = (secs(i.at), secs(i.at + i.length));
            let place = match i.place {
                ImagePlace::Free { x, y, width } => format!("at {x},{y} width {width}"),
                ImagePlace::Fit => "fit".to_owned(),
                ImagePlace::Fill => "fill".to_owned(),
            };
            let size = format!("{}x{}", i.width, i.height);
            let mut text = format!("{} {name} {size} {from}-{to} {place}", i.id);
            if i.opacity < 1.0 {
                text += &format!(" opacity {}", i.opacity);
            }
            text
        });
        let title = "Images, in seconds of the video, a later one over an earlier one";
        list(title, images.collect());
    }
    let zooms = doc.zoom.cues.iter().map(|z| {
        let focus = match z.focus {
            ZoomFocus::Pointer => "pointer".to_owned(),
            ZoomFocus::Smart => "smart".to_owned(),
            ZoomFocus::Pinned { x, y } => format!("at {x},{y}"),
        };
        let locked = if z.locked { " locked" } else { "" };
        format!(
            "{} {} x{} {focus} {} {}{locked}",
            z.id,
            span(z.span),
            z.scale,
            word(&z.origin),
            word(&z.ease),
        )
    });
    let zoom_title = if doc.zoom.enabled {
        "Zoom"
    } else {
        "Zoom (turned off)"
    };
    list(zoom_title, zooms.collect());
    let scenes = doc.scenes.iter().map(|s| {
        format!(
            "{} {} {} {}",
            s.id,
            span(s.span),
            word(&s.layout),
            word(&s.transition)
        )
    });
    list("Scenes", scenes.collect());
    let masks = doc.masks.iter().map(|m| {
        let kind = match m.effect {
            MaskEffect::Blur { .. } => "blur",
            MaskEffect::Pixelate { .. } => "pixelate",
            MaskEffect::Highlight { .. } => "highlight",
        };
        format!("{} {} {kind} {}", m.id, span(m.span), rect(m.rect))
    });
    list("Masks", masks.collect());
    let annotations = doc.annotations.iter().map(|a| {
        let shape = match &a.shape.kind {
            ShapeKind::Geo(_) => "shape".to_owned(),
            ShapeKind::Draw(_) => "drawing".to_owned(),
            ShapeKind::Arrow(_) => "arrow".to_owned(),
            ShapeKind::Text(t) => format!("text {}", data(&t.text)),
            ShapeKind::Redaction(_) => "redaction".to_owned(),
            ShapeKind::Highlight(_) => "highlight".to_owned(),
            ShapeKind::Highlighter(_) => "highlighter".to_owned(),
            ShapeKind::Numbered(_) => "number".to_owned(),
        };
        format!("{} {} {shape}", a.id, span(a.span))
    });
    list("Annotations", annotations.collect());
    let titles = doc
        .title_cards
        .iter()
        .map(|t| format!("{} {} {}", t.id, span(t.span), data(&t.text.text)));
    list("Titles", titles.collect());
    let markers = doc.markers.iter().map(|m| {
        format!(
            "{} {} {} {}",
            m.id,
            m.time.source,
            secs(m.time.at),
            data(&m.name)
        )
    });
    list("Markers", markers.collect());
    if full {
        let words = doc.captions.word_list.iter().map(|w| data(w));
        list("Caption words", words.collect());
    }

    settings(doc, &mut out);
    let warnings = warnings(project);
    if !warnings.is_empty() {
        let shown = warnings.iter().take(LISTED).map(|w| data(w));
        out.push(format!(
            "Warnings ({}): {}",
            warnings.len(),
            shown.collect::<Vec<_>>().join(" | ")
        ));
    }
    out.join("\n")
}

fn volume(volume: f64, mute: bool) -> String {
    let mute = if mute { " muted" } else { "" };
    format!("{}%{mute}", (volume * 100.0).round())
}

fn media_name(doc: &EditDocument, media: SoundMedia) -> String {
    match media {
        SoundMedia::File { file } => {
            let path = doc.audio.file(file).map(|f| f.path.to_string_lossy());
            data(&path.unwrap_or_default())
        }
        SoundMedia::Track {
            source,
            audio_index,
        } => format!("{source} track {audio_index}"),
    }
}

fn settings(doc: &EditDocument, out: &mut Vec<String>) {
    let style = &doc.style;
    let background = match &style.background {
        es_model::BackgroundStyle::None => "none".to_owned(),
        es_model::BackgroundStyle::Solid(_) => "solid".to_owned(),
        es_model::BackgroundStyle::Gradient(g) => format!("gradient {}", data(&g.title)),
        es_model::BackgroundStyle::Wallpaper { path } => {
            format!("wallpaper {}", data(&path.to_string_lossy()))
        }
    };
    let watermark = style
        .watermark
        .as_ref()
        .map_or_else(|| "none".to_owned(), |w| data(&w.image.to_string_lossy()));
    out.push(format!(
        "Style: background {background} | padding {} | corner {:.3} | shadow {} | aspect {} | \
         fit {} | watermark {watermark}",
        style.padding,
        style.corner_radius,
        style.shadow,
        word(&style.aspect),
        word(&style.fit),
    ));
    out.push(format!(
        "Cursor: {} x{} {}, ripple {} | Keys: {}",
        shown(style.cursor.show),
        style.cursor.scale,
        word(&style.cursor.smoothing),
        on(style.cursor.ripple.enabled),
        shown(style.keys.show),
    ));
    out.push(format!(
        "Camera: {} {} {} size {}",
        word(&doc.camera.default_layout),
        word(&doc.camera.shape),
        word(&doc.camera.corner),
        doc.camera.size,
    ));
    let audio = &doc.audio;
    let music = audio.music.as_ref().map_or_else(String::new, |m| {
        let name = data(&m.path.to_string_lossy());
        format!(
            " | music {name} at {}, not one of the sound pieces",
            m.volume
        )
    });
    out.push(format!(
        "Audio: denoise {} | mono {} | loudness {}{music}",
        on(audio.denoise),
        on(audio.mono),
        on(audio.loudness.enabled),
    ));
    let language = doc.captions.language.as_deref().map(data);
    out.push(format!(
        "Captions: {} | language {}",
        on(doc.captions.enabled),
        language.unwrap_or_else(|| "from the speech".to_owned()),
    ));
    let moment = |t: SourceTime| format!("{} {}", t.source, secs(t.at));
    out.push(format!(
        "Crop: {} | Export range: {} | Cover: {}",
        doc.crop.map_or_else(|| "none".to_owned(), rect),
        doc.range.map_or_else(
            || "whole video".to_owned(),
            |r| format!("{} to {}", moment(r.start), moment(r.end)),
        ),
        doc.cover_frame.map_or_else(|| "none".to_owned(), moment),
    ));
    let export = &doc.export;
    out.push(format!(
        "Export: {} {} {} fps {} | chapters {}",
        word(&export.format),
        word(&export.size),
        export.fps.as_f64(),
        word(&export.quality),
        on(export.chapters),
    ));
}

/// Text from the document is data for the reader: one line, no control characters, never long.
fn data(text: &str) -> String {
    let hidden =
        |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let mut chars = text.chars().map(|c| match c {
        '"' => '\'',
        c if hidden(c) => ' ',
        c => c,
    });
    let mut short: String = chars.by_ref().take(LONGEST).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    format!("\"{short}\"")
}

fn word<T: Serialize>(value: &T) -> String {
    let value = serde_json::to_value(value).unwrap_or_default();
    value.as_str().unwrap_or_default().to_owned()
}

fn secs(t: Ticks) -> String {
    t.to_seconds().to_string()
}

fn span(s: SourceSpan) -> String {
    format!("{} {}-{}", s.source, secs(s.start), secs(s.end))
}

fn rect(r: UnitRect) -> String {
    format!("[{}, {}, {}, {}]", r.x, r.y, r.w, r.h)
}

fn on(yes: bool) -> &'static str {
    if yes { "on" } else { "off" }
}

fn shown(yes: bool) -> &'static str {
    if yes { "shown" } else { "hidden" }
}
