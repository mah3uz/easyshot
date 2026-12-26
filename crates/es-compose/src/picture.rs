use crate::error::ComposeError;
use es_model::studio::{SourceId, Ticks};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRange {
    Limited,
    Full,
}

#[derive(Debug, Clone, Copy)]
pub struct Nv12<'a> {
    pub width: u32,
    pub height: u32,
    pub luma: &'a [u8],
    pub luma_stride: u32,
    pub chroma: &'a [u8],
    pub chroma_stride: u32,
    pub range: ColorRange,
}

#[derive(Debug, Clone, Copy)]
pub struct Picture<'a> {
    pub source: SourceId,
    pub at: Ticks,
    pub image: Nv12<'a>,
}

impl Nv12<'_> {
    pub(crate) fn chroma_size(&self) -> (u32, u32) {
        (self.width.div_ceil(2), self.height.div_ceil(2))
    }

    pub(crate) fn check(&self, max_side: u32) -> Result<(), ComposeError> {
        if self.width == 0 || self.height == 0 {
            return Err(ComposeError::BadPicture("it is empty"));
        }
        if self.width > max_side || self.height > max_side {
            return Err(ComposeError::BadPicture("it is larger than the GPU allows"));
        }
        let (cw, ch) = self.chroma_size();
        let holds = |data: &[u8], stride: u32, row: u32, rows: u32| {
            stride >= row
                && data.len() as u64 >= u64::from(stride) * u64::from(rows - 1) + u64::from(row)
        };
        if !holds(self.luma, self.luma_stride, self.width, self.height) {
            return Err(ComposeError::BadPicture("the luma plane is too short"));
        }
        if !holds(self.chroma, self.chroma_stride, cw * 2, ch) {
            return Err(ComposeError::BadPicture("the chroma plane is too short"));
        }
        Ok(())
    }
}

const KR: f64 = 0.2126;
const KB: f64 = 0.0722;

pub(crate) fn to_rgb(range: ColorRange) -> [[f32; 4]; 3] {
    let kg = 1.0 - KR - KB;
    let (luma, chroma, black) = match range {
        ColorRange::Limited => (255.0 / 219.0, 255.0 / 224.0, 16.0 / 255.0),
        ColorRange::Full => (1.0, 1.0, 0.0),
    };
    let red = 2.0 * (1.0 - KR) * chroma;
    let blue = 2.0 * (1.0 - KB) * chroma;
    let row = |cb: f64, cr: f64| {
        let offset = -luma * black - (cb + cr) * 128.0 / 255.0;
        [luma as f32, cb as f32, cr as f32, offset as f32]
    };
    [
        row(0.0, red),
        row(-blue * KB / kg, -red * KR / kg),
        row(blue, 0.0),
    ]
}
