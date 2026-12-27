use es_compose::{
    ColorRange, ComposeError, Compositor, CursorPicture, FrameFormat, Nv12, OutputFrame, Picture,
};
use es_geom::Rect;
use es_model::studio::{FramePlan, ItemId, MotionBlur, SourceId, Ticks, UnitRect, VideoLayer};

/// `None` only where the machine has no GPU to use, so a broken compositor still fails the test.
pub fn compositor(test: &str) -> Option<Compositor> {
    match Compositor::new() {
        Ok(compositor) => Some(compositor),
        Err(ComposeError::NoGpu { vulkan, opengl })
            if missing(&vulkan)
                && (missing(&opengl) || matches!(*opengl, ComposeError::WrongColours)) =>
        {
            eprintln!("skipped {test}: {vulkan}; {opengl}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

fn missing(e: &ComposeError) -> bool {
    matches!(e, ComposeError::NoAdapter(_) | ComposeError::NoDevice(_))
}

#[derive(Clone)]
pub struct Film {
    pub width: u32,
    pub height: u32,
    pub luma: Vec<u8>,
    pub chroma: Vec<u8>,
    pub padding: u32,
    pub range: ColorRange,
}

const RUBBISH: u8 = 0xA5;

impl Film {
    pub fn new(
        (width, height): (u32, u32),
        padding: u32,
        range: ColorRange,
        luma: impl Fn(u32, u32) -> u8,
        chroma: impl Fn(u32, u32) -> [u8; 2],
    ) -> Self {
        let rubbish = || std::iter::repeat_n(RUBBISH, padding as usize);
        let luma = (0..height)
            .flat_map(|y| {
                let luma = &luma;
                (0..width).map(move |x| luma(x, y)).chain(rubbish())
            })
            .collect();
        let chroma = (0..height.div_ceil(2))
            .flat_map(|y| {
                let chroma = &chroma;
                (0..width.div_ceil(2))
                    .flat_map(move |x| chroma(x, y))
                    .chain(rubbish())
            })
            .collect();
        Self {
            width,
            height,
            luma,
            chroma,
            padding,
            range,
        }
    }

    pub fn grey(size: (u32, u32), luma: impl Fn(u32, u32) -> u8) -> Self {
        Self::new(size, 0, ColorRange::Full, luma, |_, _| [128, 128])
    }

    pub fn picture(&self, source: u64, at: Ticks) -> Picture<'_> {
        Picture {
            source: SourceId::from_number(source),
            at,
            image: Nv12 {
                width: self.width,
                height: self.height,
                luma: &self.luma,
                luma_stride: self.width + self.padding,
                chroma: &self.chroma,
                chroma_stride: self.width.div_ceil(2) * 2 + self.padding,
                range: self.range,
            },
        }
    }
}

pub fn layer(source: u64, place: Rect) -> VideoLayer {
    VideoLayer {
        source: SourceId::from_number(source),
        at: Ticks::ZERO,
        crop: UnitRect::FULL,
        place,
        corner_radius: 0.0,
        shadow: None,
        mirror: false,
        opacity: 1.0,
        blur: MotionBlur::default(),
    }
}

pub fn plan((width, height): (u32, u32), screen: Vec<VideoLayer>) -> FramePlan {
    FramePlan {
        width,
        height,
        screen,
        ..FramePlan::default()
    }
}

pub fn whole(size: (u32, u32)) -> Rect {
    Rect::new(0.0, 0.0, f64::from(size.0), f64::from(size.1))
}

pub fn draw(
    compositor: &mut Compositor,
    plan: &FramePlan,
    films: &[&Film],
    format: FrameFormat,
) -> OutputFrame {
    draw_with(compositor, plan, films, &[], format)
}

pub fn draw_with(
    compositor: &mut Compositor,
    plan: &FramePlan,
    films: &[&Film],
    cursors: &[CursorPicture<'_>],
    format: FrameFormat,
) -> OutputFrame {
    let pictures: Vec<_> = (1..)
        .zip(films)
        .map(|(source, film)| film.picture(source, Ticks::ZERO))
        .collect();
    compositor
        .submit(plan, &pictures, cursors, format)
        .expect("submitted");
    compositor.finish().expect("finished").expect("a frame")
}

pub fn rgb(frame: &OutputFrame, x: u32, y: u32) -> [u8; 3] {
    let at = (y * frame.width + x) as usize * 4;
    let p = &frame.data[at..at + 4];
    assert_eq!(p[3], 255, "an output frame is opaque");
    [p[2], p[1], p[0]]
}

pub fn off(a: [u8; 3], b: [u8; 3]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}
