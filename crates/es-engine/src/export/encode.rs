use super::{Edit, Error, Result};
use crate::tool::file;
use es_media::Encoder;
use es_model::studio::{ExportFormat, ExportQuality};
use es_studio::SAMPLE_RATE;
use std::ffi::OsString;
use std::ops::Range;
use std::path::{Path, PathBuf};

const NVENC_LONGEST: u32 = 4096;
const TAG: &str = "setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709";
const TO_RGB: &str = "scale=in_color_matrix=bt709:in_range=tv,format=gbrp";
const TO_JPEG: &str =
    "scale=in_color_matrix=bt709:in_range=tv:out_color_matrix=bt601:out_range=pc,format=yuvj420p";

#[derive(Default)]
pub(super) struct Extras {
    pub sound: Option<PathBuf>,
    pub chapters: Option<PathBuf>,
    pub cover: Option<PathBuf>,
}

struct Args(Vec<OsString>);

impl Args {
    fn add(&mut self, args: &str) {
        self.0.extend(args.split(' ').map(OsString::from));
    }

    fn one(&mut self, arg: impl Into<OsString>) {
        self.0.push(arg.into());
    }

    fn frames(edit: &Edit) -> Args {
        let (width, height) = edit.size;
        let (num, den) = (edit.doc.fps.num(), edit.doc.fps.den());
        let mut args = Args(Vec::new());
        args.add("-color_range tv -colorspace bt709 -color_primaries bt709 -color_trc bt709");
        args.add("-f rawvideo -pix_fmt nv12");
        args.add(&format!(
            "-video_size {width}x{height} -framerate {num}/{den}"
        ));
        args.add("-i pipe:0");
        args
    }
}

pub(super) struct Codec {
    pub encoder: Encoder,
    name: &'static str,
    options: String,
}

pub(super) fn codecs(edit: &Edit, found: &[Encoder]) -> Result<Vec<Codec>> {
    let level = |[small, balanced, high]: [u32; 3]| match edit.doc.export.quality {
        ExportQuality::Small => small,
        ExportQuality::Balanced => balanced,
        ExportQuality::High => high,
    };
    let nvenc = Codec {
        encoder: Encoder::NvencH264,
        name: "h264_nvenc",
        options: format!(
            "-preset:v:0 p5 -tune:v:0 hq -rc:v:0 vbr -cq:v:0 {} -b:v:0 0",
            level([35, 31, 27])
        ),
    };
    let x264 = Codec {
        encoder: Encoder::X264,
        name: "libx264",
        options: format!("-preset:v:0 veryfast -crf:v:0 {}", level([23, 20, 18])),
    };
    let av1 = Codec {
        encoder: Encoder::SvtAv1,
        name: "libsvtav1",
        options: format!("-preset:v:0 8 -crf:v:0 {}", level([56, 44, 32])),
    };
    let vp9 = Codec {
        encoder: Encoder::Vp9,
        name: "libvpx-vp9",
        options: format!(
            "-crf:v:0 {} -b:v:0 0 -deadline:v:0 good -cpu-used:v:0 5 -row-mt:v:0 1 -tile-columns:v:0 2",
            level([44, 38, 33])
        ),
    };
    let mut codecs = match edit.format() {
        ExportFormat::Gif => return Ok(Vec::new()),
        ExportFormat::Mp4 if edit.size.0.max(edit.size.1) <= NVENC_LONGEST => vec![nvenc, x264],
        ExportFormat::Mp4 => vec![x264],
        ExportFormat::WebmAv1 => vec![av1],
        ExportFormat::WebmVp9 => vec![vp9],
    };
    let last = codecs.last().map_or("", |c| c.name);
    codecs.retain(|c| found.contains(&c.encoder));
    match codecs.is_empty() {
        true => Err(Error::NoEncoder(last)),
        false => Ok(codecs),
    }
}

pub(super) fn video(edit: &Edit, codec: &Codec, extras: &Extras, out: &Path) -> Vec<OsString> {
    let mp4 = edit.format() == ExportFormat::Mp4;
    let mut args = Args::frames(edit);
    let mut inputs = 1;
    let mut input = |args: &mut Args, format: &str, path: &Path| {
        args.add(&format!("-f {format} -i"));
        args.one(file(path));
        inputs += 1;
        inputs - 1
    };
    let sound = extras.sound.as_ref().map(|p| input(&mut args, "wav", p));
    let chapters = extras
        .chapters
        .as_ref()
        .map(|p| input(&mut args, "ffmetadata", p));
    let cover = extras.cover.as_ref().map(|p| input(&mut args, "mjpeg", p));

    args.add("-map 0:v:0");
    if let Some(n) = cover {
        args.add(&format!(
            "-map {n}:v:0 -c:v:1 copy -disposition:v:1 attached_pic"
        ));
    }
    args.add(&format!("-filter:v:0 {TAG} -fps_mode:v:0 passthrough"));
    args.add(&format!("-c:v:0 {} {}", codec.name, codec.options));
    args.add("-pix_fmt:v:0 yuv420p -color_range:v:0 tv -colorspace:v:0 bt709");
    args.add("-color_primaries:v:0 bt709 -color_trc:v:0 bt709");
    if let Some(n) = sound {
        let Range { start, end } = &edit.frames;
        let (start, end) = (sample(edit, *start), sample(edit, *end));
        args.add(&format!("-map {n}:a:0 -af"));
        args.one(format!(
            "atrim=start_sample={start}:end_sample={end},asetpts=N/SR/TB"
        ));
        args.add(match mp4 {
            true => "-c:a aac -b:a 192k",
            false => "-c:a libopus -b:a 160k",
        });
    }
    args.add(&format!("-map_chapters {}", chapters.unwrap_or(-1)));
    args.add(match mp4 {
        true => "-movflags +faststart -f mp4",
        false => "-f webm",
    });
    args.one(file(out));
    args.0
}

fn sample(edit: &Edit, frame: i64) -> i64 {
    let n = i128::from(frame) * i128::from(SAMPLE_RATE) * i128::from(edit.doc.fps.den());
    let d = i128::from(edit.doc.fps.num());
    (2 * n + d).div_euclid(2 * d) as i64
}

/// The palette needs every frame before the first one is written, so they wait in a file.
pub(super) fn gif_frames(edit: &Edit, frames: &Path, palette: &Path) -> Vec<OsString> {
    let mut args = Args::frames(edit);
    args.add("-filter_complex");
    args.one(format!(
        "[0:v:0]{TAG},{TO_RGB},split[all][seen];[seen]palettegen=stats_mode=diff[palette]"
    ));
    args.add("-map [all] -fps_mode passthrough -c:v ffv1 -f matroska");
    args.one(file(frames));
    args.add("-map [palette] -frames:v 1 -c:v png -f image2pipe");
    args.one(file(palette));
    args.0
}

pub(super) fn gif(frames: &Path, palette: &Path, out: &Path) -> Vec<OsString> {
    let mut args = Args(Vec::new());
    args.add("-f matroska -i");
    args.one(file(frames));
    args.add("-f png_pipe -i");
    args.one(file(palette));
    args.add("-filter_complex");
    args.one("[0:v:0][1:v:0]paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle");
    args.add("-fps_mode passthrough -f gif");
    args.one(file(out));
    args.0
}

pub(super) fn cover(edit: &Edit, out: &Path) -> Vec<OsString> {
    let mut args = Args::frames(edit);
    args.add(&format!(
        "-vf {TO_JPEG} -frames:v 1 -c:v mjpeg -q:v 2 -f mjpeg"
    ));
    args.one(file(out));
    args.0
}
