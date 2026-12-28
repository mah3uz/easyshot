use es_compose::{
    ComposeError, Compositor, FrameFormat, Nv12, OutputFrame, Picture, PictureProblem,
};
use es_media::Frame;
use es_model::studio::{FramePlan, SourceId};
use std::path::PathBuf;

const TILE: usize = 32;

pub struct Upright {
    width: u32,
    height: u32,
    range: es_compose::ColorRange,
    planes: Planes,
}

enum Planes {
    Decoded(Frame),
    Turned { luma: Vec<u8>, chroma: Vec<u8> },
}

impl Upright {
    pub fn new(frame: Frame, rotation: u16) -> Upright {
        let range = match frame.range {
            es_media::ColorRange::Limited => es_compose::ColorRange::Limited,
            es_media::ColorRange::Full => es_compose::ColorRange::Full,
        };
        let (w, h) = (frame.width(), frame.height());
        if rotation == 0 {
            return Upright {
                width: w,
                height: h,
                range,
                planes: Planes::Decoded(frame),
            };
        }
        let half = (w.div_ceil(2), h.div_ceil(2));
        let planes = Planes::Turned {
            luma: turn::<1>(frame.y(), frame.y_stride(), (w, h), rotation),
            chroma: turn::<2>(frame.uv(), frame.uv_stride(), half, rotation),
        };
        let (width, height) = if rotation == 180 { (w, h) } else { (h, w) };
        Upright {
            width,
            height,
            range,
            planes,
        }
    }

    pub fn black() -> Upright {
        Upright {
            width: 2,
            height: 2,
            range: es_compose::ColorRange::Full,
            planes: Planes::Turned {
                luma: vec![0; 4],
                chroma: vec![128; 2],
            },
        }
    }

    fn image(&self) -> Nv12<'_> {
        let (luma, luma_stride, chroma, chroma_stride) = match &self.planes {
            Planes::Decoded(f) => (f.y(), f.y_stride() as u32, f.uv(), f.uv_stride() as u32),
            Planes::Turned { luma, chroma } => (
                luma.as_slice(),
                self.width,
                chroma.as_slice(),
                self.width.div_ceil(2) * 2,
            ),
        };
        Nv12 {
            width: self.width,
            height: self.height,
            luma,
            luma_stride,
            chroma,
            chroma_stride,
            range: self.range,
        }
    }
}

/// Goes through the picture in tiles: a quarter turn reads down the columns, which misses the cache at every pixel.
fn turn<const N: usize>(
    plane: &[u8],
    stride: usize,
    (w, h): (u32, u32),
    clockwise: u16,
) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || plane.len() < (h - 1) * stride + w * N {
        return Vec::new();
    }
    let (out_w, out_h) = if clockwise == 180 { (w, h) } else { (h, w) };
    let mut out = vec![0; out_w * out_h * N];
    for top in (0..out_h).step_by(TILE) {
        for left in (0..out_w).step_by(TILE) {
            for y in top..(top + TILE).min(out_h) {
                for x in left..(left + TILE).min(out_w) {
                    let (from_x, from_y) = match clockwise {
                        90 => (y, h - 1 - x),
                        270 => (w - 1 - y, x),
                        _ => (w - 1 - x, h - 1 - y),
                    };
                    let from = from_y * stride + from_x * N;
                    let to = (y * out_w + x) * N;
                    out[to..to + N].copy_from_slice(&plane[from..from + N]);
                }
            }
        }
    }
    out
}

pub(crate) fn layers<'a>(
    plan: &FramePlan,
    pictures: &[(SourceId, &'a Upright)],
) -> Vec<Picture<'a>> {
    plan.screen
        .iter()
        .chain(&plan.camera)
        .filter_map(|layer| {
            let (source, picture) = pictures.iter().find(|p| p.0 == layer.source)?;
            Some(Picture {
                source: *source,
                at: layer.at,
                image: picture.image(),
            })
        })
        .collect()
}

#[derive(Default)]
pub struct Composer {
    device: Device<Compositor>,
    leaves_out: bool,
}

impl Composer {
    pub fn leaving_out_pictures() -> Composer {
        Composer {
            leaves_out: true,
            ..Composer::default()
        }
    }

    pub fn left_out(&self) -> Option<&(PathBuf, PictureProblem)> {
        self.device.open.as_ref()?.left_out().first()
    }

    pub fn draw(
        &mut self,
        plan: &FramePlan,
        pictures: &[(SourceId, &Upright)],
        format: FrameFormat,
    ) -> Result<OutputFrame, ComposeError> {
        let layers = layers(plan, pictures);
        let leaves_out = self.leaves_out;
        let open = || match Compositor::new() {
            Ok(compositor) if leaves_out => Ok(compositor.leaving_out_pictures()),
            opened => opened,
        };
        self.device.with(open, |compositor| {
            compositor.submit(plan, &layers, &[], format)?;
            compositor
                .finish()?
                .ok_or_else(|| ComposeError::Gpu("no frame came back".to_owned()))
        })
    }

    pub fn retry(&mut self) {
        self.device.gave_up = None;
    }
}

struct Device<C> {
    open: Option<C>,
    gave_up: Option<String>,
}

impl<C> Default for Device<C> {
    fn default() -> Self {
        Device {
            open: None,
            gave_up: None,
        }
    }
}

impl<C> Device<C> {
    fn with<T>(
        &mut self,
        make: impl Fn() -> Result<C, ComposeError>,
        work: impl Fn(&mut C) -> Result<T, ComposeError>,
    ) -> Result<T, ComposeError> {
        if let Some(why) = &self.gave_up {
            return Err(ComposeError::DeviceLost(why.clone()));
        }
        match self.once(&make, &work) {
            Err(ComposeError::DeviceLost(why)) => {
                tracing::warn!(why, "the GPU was lost, opening it again");
                self.open = None;
                let again = self.once(&make, &work);
                if let Err(ComposeError::DeviceLost(_)) = &again {
                    self.open = None;
                }
                again
            }
            result => result,
        }
        .inspect_err(|e| {
            if self.open.is_none() {
                self.gave_up = Some(e.to_string());
            }
        })
    }

    fn once<T>(
        &mut self,
        make: &impl Fn() -> Result<C, ComposeError>,
        work: &impl Fn(&mut C) -> Result<T, ComposeError>,
    ) -> Result<T, ComposeError> {
        let device = match &mut self.open {
            Some(device) => device,
            closed => closed.insert(make()?),
        };
        work(device)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_quarter_turn_moves_each_corner_clockwise_and_four_make_a_whole() {
        let (w, h) = (70u32, 38u32);
        let plane: Vec<u8> = (0..w * h * 2).map(|i| (i % 251) as u8).collect();
        let once = turn::<2>(&plane, w as usize * 2, (w, h), 90);
        let at = |p: &[u8], width: u32, x: u32, y: u32| {
            p[((y * width + x) * 2) as usize..][..2].to_vec()
        };
        assert_eq!(
            at(&once, h, h - 1, 0),
            at(&plane, w, 0, 0),
            "top left goes top right"
        );
        assert_eq!(
            at(&once, h, 0, 0),
            at(&plane, w, 0, h - 1),
            "bottom left goes top left"
        );
        let twice = turn::<2>(&once, h as usize * 2, (h, w), 90);
        assert_eq!(twice, turn::<2>(&plane, w as usize * 2, (w, h), 180));
        assert_eq!(turn::<2>(&twice, w as usize * 2, (w, h), 180), plane);
        assert_eq!(turn::<2>(&once, h as usize * 2, (h, w), 270), plane);
    }

    #[test]
    fn a_lost_gpu_is_opened_once_more_then_reported_until_asked_to_retry() {
        let (opened, works) = (Cell::new(0), Cell::new(false));
        let make = || {
            opened.set(opened.get() + 1);
            Ok(opened.get())
        };
        let lost = || Err::<i32, _>(ComposeError::DeviceLost("gone".to_owned()));
        let mut device = Device::<i32>::default();

        let first = device.with(make, |d| if *d == 1 { lost() } else { Ok(*d) });
        assert_eq!(first.unwrap(), 2, "drawn by the second device");

        let draw = |d: &mut i32| if works.get() { Ok(*d) } else { lost() };
        for _ in 0..5 {
            assert!(matches!(
                device.with(make, draw),
                Err(ComposeError::DeviceLost(_))
            ));
        }
        assert_eq!(opened.get(), 3, "one new device for one loss");

        works.set(true);
        device.gave_up = None;
        assert_eq!(device.with(make, draw).unwrap(), 4);
    }
}
