use es_model::studio::{SourceId, Ticks};
use es_render::picture::PictureProblem;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum ComposeError {
    #[error("no usable GPU (Vulkan: {vulkan}; OpenGL: {opengl})")]
    NoGpu {
        vulkan: Box<ComposeError>,
        opengl: Box<ComposeError>,
    },
    #[error("no adapter: {0}")]
    NoAdapter(String),
    #[error("no device: {0}")]
    NoDevice(String),
    #[error("the driver draws wrong colours")]
    WrongColours,
    #[error("the GPU device was lost: {0}")]
    DeviceLost(String),
    #[error("the GPU refused the work: {0}")]
    Gpu(String),
    #[error("the GPU did not finish a frame in time")]
    Timeout,
    #[error("{0} frames are already being drawn")]
    RingFull(usize),
    #[error("a frame of {width}x{height} cannot be drawn")]
    BadSize { width: u32, height: u32 },
    #[error("the picture is not valid NV12: {0}")]
    BadPicture(&'static str),
    #[error("no picture was given for {source_id} at {at:?}")]
    MissingPicture { source_id: SourceId, at: Ticks },
    #[error("a layer holds a number that is not finite")]
    NotFinite,
    #[error("the picture {} cannot be used: {why}", path.display())]
    Picture { path: PathBuf, why: PictureProblem },
    #[error("the compositor cannot draw {0} yet")]
    Unsupported(&'static str),
}
