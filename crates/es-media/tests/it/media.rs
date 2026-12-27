use es_media::Frame;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const HEIGHT: u32 = 360;
const CELL: u32 = HEIGHT / 27;

pub fn ffmpeg(args: &[&str], out: &Path) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y"])
        .args(args)
        .arg(out)
        .status()
        .expect("ffmpeg is needed for these tests");
    assert!(status.success(), "ffmpeg failed making {}", out.display());
}

pub fn burn() -> String {
    let c = CELL;
    let mut filter = format!(
        "drawbox=x=0:y=0:w={}:h={}:color=black:t=fill",
        11 * c,
        3 * c
    );
    for bit in 0..9 {
        filter += &format!(
            ",drawbox=x={}:y={c}:w={c}:h={c}:color=white:t=fill:enable='mod(floor(n/{})\\,2)'",
            c + bit * c,
            1 << bit
        );
    }
    filter
}

pub fn number(frame: &Frame) -> usize {
    let cell = CELL as usize;
    let row = &frame.y()[(cell + cell / 2) * frame.y_stride()..];
    (0..9).fold(0, |n, bit| {
        n | (usize::from(row[cell + bit * cell + cell / 2] > 128) << bit)
    })
}

pub const X264: &[&str] = &[
    "-c:v",
    "libx264",
    "-preset",
    "ultrafast",
    "-g",
    "30",
    "-bf",
    "2",
];

pub fn video(dir: &Path, name: &str, rate: &str, frames: u32, codec: &[&str]) -> PathBuf {
    clip(dir, name, rate, frames, codec, None)
}

pub fn clip(
    dir: &Path,
    name: &str,
    rate: &str,
    frames: u32,
    codec: &[&str],
    select: Option<&str>,
) -> PathBuf {
    let out = dir.join(name);
    let source = format!("testsrc2=s=640x{HEIGHT}:r={rate}");
    let count = frames.to_string();
    let filter = match select {
        Some(select) => format!("{},select='{select}'", burn()),
        None => burn(),
    };
    let mut args = vec!["-f", "lavfi", "-i", &source, "-vf", &filter];
    args.extend(["-frames:v", &count, "-fps_mode", "passthrough"]);
    args.extend(codec);
    if !codec.contains(&"-pix_fmt") {
        args.extend(["-pix_fmt", "yuv420p"]);
    }
    ffmpeg(&args, &out);
    out
}

/// Four seconds of numbered frames at 30 a second with a tone from 2 s to 3 s, stream-copied
/// from 0.7 s: the mp4 keeps the frames before the cut behind an edit list.
pub fn trimmed(dir: &Path, more: &[&str]) -> PathBuf {
    let source = dir.join("source.mp4");
    let picture = format!("testsrc2=s=640x{HEIGHT}:r=30:d=4");
    let burn = burn();
    let mut args = vec!["-f", "lavfi", "-i", &picture, "-f", "lavfi", "-i", TONE];
    args.extend(["-vf", &burn, "-pix_fmt", "yuv420p", "-c:a", "aac"]);
    args.extend(X264);
    ffmpeg(&args, &source);
    let out = dir.join("trimmed.mp4");
    let mut args = vec!["-ss", "0.7", "-i", source.to_str().unwrap(), "-c", "copy"];
    args.extend(more);
    ffmpeg(&args, &out);
    out
}

pub const TONE: &str = "aevalsrc='if(between(t,2,3),0.25*sin(2*PI*1000*t),0)':s=48000:d=4";
