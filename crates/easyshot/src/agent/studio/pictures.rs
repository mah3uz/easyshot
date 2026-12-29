use super::film::{Film, drawing_failure, source_missing};
use super::host::Host;
use super::{Failure, Output, Size, absolute, failed, invalid, transcript};
use crate::agent::annotate::render;
use crate::agent::annotate_ops;
use es_engine::still::{self, Still};
use es_model::StylePreset;
use es_model::studio::Ticks;
use es_protocol::agent::Redaction;
use es_studio::frame_size;
use image::imageops::FilterType;
use image::{Rgba, RgbaImage, imageops};
use serde_json::json;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const SHEET_WIDTH: u32 = 1600;
const GAP: u32 = 8;

struct Camera {
    still: Still,
}

impl Camera {
    fn new(host: &Host, film: &Film, dir: &Path, size: Size) -> Result<Camera, Failure> {
        let doc = film.doc();
        let mut records = es_project::records(dir, doc);
        // A secret broken over two lines of a caption is not found in the picture.
        if let Some(said) = records.transcript.take_if(|_| doc.captions.enabled) {
            records.transcript = Some(transcript::redacted(host, said)?.0);
        }
        let size = frame_size(doc, size.export().short_side());
        Ok(Camera {
            still: Still::new(doc, &records, dir, size),
        })
    }

    fn picture(&mut self, host: &Host, frame: i64) -> Result<RgbaImage, Failure> {
        let drawn = self.still.draw(frame, &host.stop).map_err(failure)?;
        RgbaImage::from_raw(drawn.width, drawn.height, drawn.rgba)
            .ok_or_else(|| failed("the picture has the wrong size"))
    }
}

fn failure(error: still::Error) -> Failure {
    let message = error.to_string();
    match error {
        still::Error::Missing(path) => source_missing(&path),
        still::Error::Drawing(why) => drawing_failure(message, &why),
        still::Error::Cancelled => super::host::cancelled(),
        _ => failed(message),
    }
}

struct Scrubber<'a> {
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    host: &'a Host,
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    languages: Vec<String>,
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    on: bool,
    regions: usize,
    skipped: Option<&'static str>,
}

impl<'a> Scrubber<'a> {
    fn new(host: &'a Host) -> Result<Scrubber<'a>, Failure> {
        let config = host.settings();
        let on = config.agent.redact_secrets;
        #[cfg(not(feature = "gui"))]
        if on {
            return Err(Failure {
                code: es_protocol::agent::ErrorCode::Unsupported,
                message: "secrets cannot be hidden in a frame by this build".to_owned(),
                hint: Some(crate::hints::redact_unavailable()),
            });
        }
        Ok(Scrubber {
            host,
            languages: config.ocr.languages,
            on,
            regions: 0,
            skipped: (!on).then_some("off"),
        })
    }

    fn scrub(&mut self, image: RgbaImage) -> Result<RgbaImage, Failure> {
        #[cfg(feature = "gui")]
        if self.on && self.skipped.is_none() {
            use es_app::agent_redact::redact_secrets;
            use es_app::errors::Error;
            match redact_secrets(&image, &self.languages, &*self.host.recognize) {
                Ok(found) => {
                    self.regions += found.regions;
                    return Ok(found.image);
                }
                Err(Error::TesseractMissing) => self.skipped = Some("tesseract_missing"),
                Err(Error::Cancelled) => return Err(super::host::cancelled()),
                Err(other) => {
                    self.host.check()?;
                    return Err(failed(format!(
                        "could not look for secrets to hide: {other}"
                    )));
                }
            }
        }
        Ok(image)
    }

    fn told(&self) -> Redaction {
        match self.skipped {
            Some(why) => Redaction::skipped(why),
            None => Redaction::applied(u32::try_from(self.regions).unwrap_or(u32::MAX)),
        }
    }
}

pub(super) fn new_file(out: &Path, extension: &str) -> Result<PathBuf, Failure> {
    let out = absolute(out)?;
    let shown = out.display();
    if !out
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    {
        return Err(invalid(format!(
            "{shown}: the file must end in .{extension}"
        )));
    }
    if !out.parent().is_some_and(Path::is_dir) {
        return Err(invalid(format!("the folder of {shown} does not exist")));
    }
    if out.symlink_metadata().is_ok() {
        return Err(invalid(format!("{shown} already exists")));
    }
    Ok(out)
}

pub(super) fn save(out: &Path, png: &[u8]) -> Result<(), Failure> {
    es_store::atomic::write_new(out, png).map_err(|e| failed(e.to_string()))
}

fn answered(
    out: &Path,
    size: (u32, u32),
    redaction: &Redaction,
    mut fields: serde_json::Value,
) -> Output {
    let mut text = out.display().to_string();
    if let Some(why) = redaction.reason.as_deref() {
        text.push_str(&format!("\nsecrets were not hidden: {why}"));
    }
    fields["path"] = json!(out);
    fields["width"] = json!(size.0);
    fields["height"] = json!(size.1);
    fields["redaction"] = json!(redaction);
    Output {
        text: Some(text),
        ..Output::ok(fields)
    }
}

fn past_end(at: Ticks, length: Ticks) -> Failure {
    invalid(format!(
        "{}s is past the end: the video is {}s long",
        at.to_seconds(),
        length.to_seconds()
    ))
}

pub(super) fn frame(
    host: &Host,
    dir: &Path,
    at: Ticks,
    out: &Path,
    size: Size,
) -> Result<Output, Failure> {
    host.stop_on_signals()?;
    let out = new_file(out, "png")?;
    let film = Film::open(host, dir)?;
    if at >= film.length() {
        return Err(past_end(at, film.length()));
    }
    let mut scrubber = Scrubber::new(host)?;
    let frame = film.frames.start + film.doc().fps.frame_at(at);
    let image = Camera::new(host, &film, dir, size)?.picture(host, frame)?;
    let image = scrubber.scrub(image)?;
    host.check()?;
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| failed(e.to_string()))?;
    save(&out, png.get_ref())?;
    Ok(answered(
        &out,
        image.dimensions(),
        &scrubber.told(),
        json!({"at": at.to_seconds()}),
    ))
}

fn stamp(at: Ticks) -> String {
    let hundredths = (at.to_seconds() * 100.0).floor() as i64;
    format!(
        "{}:{:02}.{:02}",
        hundredths / 6000,
        hundredths / 100 % 60,
        hundredths % 100
    )
}

pub(super) fn sheet(
    host: &Host,
    dir: &Path,
    count: u32,
    from: Option<Ticks>,
    to: Option<Ticks>,
    out: &Path,
) -> Result<Output, Failure> {
    host.stop_on_signals()?;
    let out = new_file(out, "png")?;
    let film = Film::open(host, dir)?;
    let (fps, length) = (film.doc().fps, film.length());
    let (from, to) = (from.unwrap_or(Ticks::ZERO), to.unwrap_or(length));
    if let Some(late) = [from, to].into_iter().find(|t| *t > length) {
        return Err(past_end(late, length));
    }
    if from >= to {
        return Err(invalid("--from must be before --to"));
    }
    let first = fps.frame_at(from);
    let last = (fps.frame_at(to - Ticks(1))).max(first);
    let mut scrubber = Scrubber::new(host)?;
    let mut camera = Camera::new(host, &film, dir, Size::P720)?;

    let cols = (1..=count).find(|n| n * n >= count).unwrap_or(1);
    let rows = count.div_ceil(cols);
    let mut sheet = RgbaImage::new(1, 1);
    let (mut labels, mut times) = (Vec::new(), Vec::new());
    for n in 0..count {
        host.check()?;
        let shown = first + (last - first) * i64::from(n) / i64::from(count - 1);
        let picture = scrubber.scrub(camera.picture(host, film.frames.start + shown)?)?;
        let (w, h) = picture.dimensions();
        let tile = ((SHEET_WIDTH - (cols + 1) * GAP) / cols).min(w);
        let tall = (u64::from(h) * u64::from(tile) / u64::from(w)).max(1) as u32;
        if n == 0 {
            sheet = RgbaImage::from_pixel(
                cols * (tile + GAP) + GAP,
                rows * (tall + GAP) + GAP,
                Rgba([24, 24, 24, 255]),
            );
        }
        let x = GAP + n % cols * (tile + GAP);
        let y = GAP + n / cols * (tall + GAP);
        let small = imageops::resize(&picture, tile, tall, FilterType::Triangle);
        imageops::replace(&mut sheet, &small, x.into(), y.into());
        let at = fps.frame_start(shown);
        times.push(at.to_seconds());
        labels.push(json!({
            "op": "text", "x": x + 8, "y": y + 8, "text": stamp(at), "size": 18,
            "color": "#ffffff", "background": "#000000"
        }));
    }
    let ops = json!({"version": annotate_ops::VERSION, "ops": labels}).to_string();
    let (model, _) =
        annotate_ops::build(&ops, sheet.dimensions(), &StylePreset::default()).map_err(failed)?;
    let (png, width, height) = render(&sheet, model)?;
    host.check()?;
    save(&out, &png)?;
    Ok(answered(
        &out,
        (width, height),
        &scrubber.told(),
        json!({"times": times}),
    ))
}
