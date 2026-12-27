use crate::{Error, Result};
use es_model::studio::{FrameRate, Ticks};
use serde::Deserialize;
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRange {
    Limited,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTrack {
    pub codec: String,
    pub channels: u32,
    pub sample_rate: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub container: String,
    pub duration: Ticks,
    /// As stored: `rotation` is not applied.
    pub width: u32,
    pub height: u32,
    pub fps: FrameRate,
    pub variable_rate: bool,
    /// Degrees clockwise to turn a frame for display: 0, 90, 180 or 270.
    pub rotation: u16,
    pub audio: Vec<AudioTrack>,
    pub range: ColorRange,
}

#[derive(Deserialize)]
struct Report {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Format,
}

#[derive(Deserialize)]
struct Format {
    format_name: String,
}

#[derive(Deserialize)]
struct Stream {
    index: u32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    r_frame_rate: Option<String>,
    avg_frame_rate: Option<String>,
    color_range: Option<String>,
    channels: Option<u32>,
    sample_rate: Option<String>,
    #[serde(default)]
    disposition: Disposition,
    #[serde(default)]
    tags: Tags,
    #[serde(default)]
    side_data_list: Vec<SideData>,
}

#[derive(Deserialize, Default)]
struct Disposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Deserialize, Default)]
struct Tags {
    rotate: Option<String>,
}

#[derive(Deserialize)]
struct SideData {
    rotation: Option<f64>,
}

pub(crate) struct Streams {
    pub container: String,
    pub codec: String,
    index: u32,
    video: Stream,
    audio: Vec<AudioTrack>,
}

fn ffprobe(path: &Path, args: &[&str]) -> Result<String> {
    if !path.is_file() {
        return Err(Error::NotFound(path.to_owned()));
    }
    let mut input = OsString::from("file:");
    input.push(path);
    let out = Command::new("ffprobe")
        .args(["-v", "error"])
        .args(args)
        .arg("-i")
        .arg(input)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::Tool("ffprobe", e.to_string()))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(Error::Damaged(why));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub(crate) fn streams(path: &Path) -> Result<Streams> {
    let entries = "format=format_name:stream=index,codec_type,codec_name,width,height,\
        r_frame_rate,avg_frame_rate,color_range,channels,sample_rate:\
        stream_disposition=attached_pic:stream_tags=rotate:stream_side_data=rotation";
    let json = ffprobe(path, &["-show_entries", entries, "-of", "json"])?;
    let report: Report = serde_json::from_str(&json).map_err(|e| Error::Damaged(e.to_string()))?;
    let (mut video, mut audio) = (None, Vec::new());
    for s in report.streams {
        match s.codec_type.as_deref() {
            Some("video") if s.disposition.attached_pic == 0 && video.is_none() => video = Some(s),
            Some("audio") => audio.push(AudioTrack {
                codec: s.codec_name.unwrap_or_default(),
                channels: s.channels.unwrap_or(0),
                sample_rate: s.sample_rate.and_then(|r| r.parse().ok()).unwrap_or(0),
            }),
            _ => {}
        }
    }
    let video = video.ok_or(Error::NoVideo)?;
    Ok(Streams {
        container: report.format.format_name,
        codec: video.codec_name.clone().unwrap_or_default(),
        index: video.index,
        video,
        audio,
    })
}

pub(crate) fn starts(path: &Path) -> Result<(f64, f64)> {
    let entries = "format=start_time:stream=start_time";
    let args = ["-select_streams", "V:0", "-show_entries", entries, "-of"];
    let found = ffprobe(path, &[&args[..], &["compact"]].concat())?;
    let of = |section: &str| {
        found
            .lines()
            .find_map(|l| l.strip_prefix(section)?.strip_prefix("|start_time="))
            .and_then(|t| t.parse::<f64>().ok())
    };
    let file = of("format").unwrap_or(0.0);
    Ok((of("stream").unwrap_or(file), file))
}

fn rate(text: Option<&str>) -> Option<FrameRate> {
    let (num, den) = text?.split_once('/')?;
    FrameRate::new(num.parse().ok()?, den.parse().ok()?).ok()
}

pub fn probe(path: &Path) -> Result<Info> {
    let found = streams(path)?;
    let index = found.index.to_string();
    let packets = ffprobe(
        path,
        &[
            "-select_streams",
            &index,
            "-show_entries",
            "packet=pts_time,dts_time,duration_time,flags",
            "-of",
            "compact=p=0",
        ],
    )?;
    let (mut times, mut last) = (Vec::new(), (f64::MIN, None));
    for line in packets.lines() {
        let field = |name: &str| {
            line.split('|')
                .find_map(|f| f.strip_prefix(name)?.strip_prefix('=')?.parse::<f64>().ok())
        };
        // An edit list hides these: they are decoded and never shown.
        if line
            .split('|')
            .any(|f| f.starts_with("flags=") && f.contains('D'))
        {
            continue;
        }
        let Some(t) = field("pts_time").or_else(|| field("dts_time")) else {
            continue;
        };
        if t > last.0 {
            last = (t, field("duration_time"));
        }
        times.push(t);
    }
    if times.is_empty() {
        return Err(Error::Damaged("no video frames".to_owned()));
    }
    times.sort_by(f64::total_cmp);
    let mut gaps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(f64::total_cmp);
    let usual = gaps.get(gaps.len() / 2).copied();
    // Matroska rounds times to 1 ms, so a steady rate has gaps that differ by that much.
    let variable_rate = usual.is_some_and(|u| gaps.iter().any(|g| (g - u).abs() > 0.0015));

    let v = found.video;
    let fps = rate(v.r_frame_rate.as_deref())
        .or_else(|| rate(v.avg_frame_rate.as_deref()))
        .or_else(|| {
            let micros = (usual? * 1e6).round() as u32;
            FrameRate::new(1_000_000, micros).ok()
        })
        .ok_or_else(|| Error::Damaged("no frame rate".to_owned()))?;
    let end = last.0 + last.1.or(usual).unwrap_or(1.0 / fps.as_f64());
    let turned = v
        .side_data_list
        .iter()
        .find_map(|d| d.rotation)
        .map(|r| -r)
        .or_else(|| v.tags.rotate.as_deref()?.parse().ok())
        .unwrap_or(0.0);
    let (Some(width), Some(height)) = (v.width, v.height) else {
        return Err(Error::Damaged("no frame size".to_owned()));
    };
    Ok(Info {
        container: found.container,
        duration: Ticks(((end - times[0]) * Ticks::PER_SECOND as f64).round() as i64),
        width,
        height,
        fps,
        variable_rate,
        rotation: ((turned / 90.0).round() as i64).rem_euclid(4) as u16 * 90,
        audio: found.audio,
        range: match v.color_range.as_deref() {
            Some("pc") => ColorRange::Full,
            _ => ColorRange::Limited,
        },
    })
}
