use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Encoder {
    X264,
    NvencH264,
    VaapiH264(PathBuf),
    SvtAv1,
    Vp9,
}

pub fn working_encoders() -> Vec<Encoder> {
    let mut nodes: Vec<PathBuf> = std::fs::read_dir("/dev/dri")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("renderD"))
        })
        .collect();
    nodes.sort();
    working_encoders_of(Path::new("ffmpeg"), &nodes)
}

pub fn working_encoders_of(ffmpeg: &Path, render_nodes: &[PathBuf]) -> Vec<Encoder> {
    let encodes = |device: Option<&PathBuf>, codec: &str| {
        let mut command = Command::new(ffmpeg);
        command.args(["-v", "error", "-nostdin"]);
        if let Some(device) = device {
            command.arg("-vaapi_device").arg(device);
        }
        command.args([
            "-f",
            "lavfi",
            "-i",
            "color=s=640x360:r=30",
            "-frames:v",
            "5",
        ]);
        let format = if device.is_some() {
            "format=nv12,hwupload"
        } else {
            "format=yuv420p"
        };
        command
            .args(["-vf", format, "-c:v", codec, "-f", "null", "-"])
            .env("SVT_LOG", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let vaapi = render_nodes
        .iter()
        .find(|node| encodes(Some(node), "h264_vaapi"))
        .map(|node| Encoder::VaapiH264(node.clone()));
    [
        encodes(None, "libx264").then_some(Encoder::X264),
        encodes(None, "h264_nvenc").then_some(Encoder::NvencH264),
        vaapi,
        encodes(None, "libsvtav1").then_some(Encoder::SvtAv1),
        encodes(None, "libvpx-vp9").then_some(Encoder::Vp9),
    ]
    .into_iter()
    .flatten()
    .collect()
}
