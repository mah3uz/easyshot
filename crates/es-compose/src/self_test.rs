use crate::compositor::Compositor;
use crate::error::ComposeError;
use crate::picture::{ColorRange, Nv12, Picture};
use crate::readback::FrameFormat;
use es_geom::Rect;
use es_model::background::{BackgroundColor, BackgroundStyle};
use es_model::studio::{FramePlan, ItemId, MotionBlur, SourceId, Ticks, UnitRect, VideoLayer};

const SIDE: u32 = 16;
const TOLERANCE: u8 = 2;
const RED: [u8; 3] = [63, 102, 240];
const BLUE: [u8; 3] = [32, 240, 118];

/// Red over blue on a green page, read back both ways. Some drivers mix the planes up without any error.
pub(crate) fn run(compositor: &mut Compositor) -> Result<(), ComposeError> {
    let side = SIDE as usize;
    let luma = [RED, BLUE].map(|c| [c[0]].repeat(side * side / 2)).concat();
    let chroma = [RED, BLUE]
        .map(|c| [c[1], c[2]].repeat(side * side / 8))
        .concat();
    let (source, at) = (SourceId::from_number(1), Ticks::ZERO);
    let picture = Picture {
        source,
        at,
        image: Nv12 {
            width: SIDE,
            height: SIDE,
            luma: &luma,
            luma_stride: SIDE,
            chroma: &chroma,
            chroma_stride: SIDE,
            range: ColorRange::Limited,
        },
    };
    let plan = FramePlan {
        width: SIDE * 2,
        height: SIDE,
        background: BackgroundStyle::Solid(BackgroundColor::custom(0.0, 1.0, 0.0)),
        screen: vec![VideoLayer {
            source,
            at,
            crop: UnitRect::FULL,
            place: Rect::new(0.0, 0.0, f64::from(SIDE), f64::from(SIDE)),
            corner_radius: 0.0,
            shadow: None,
            mirror: false,
            opacity: 1.0,
            blur: MotionBlur::default(),
        }],
        ..FramePlan::default()
    };
    let (red_row, blue_row, page_column) = (4, 12, 24);
    let wide = side * 2;

    let bgra = draw(compositor, &plan, &picture, FrameFormat::Bgra)?;
    let pixel = |x: usize, y: usize| &bgra[(y * wide + x) * 4..][..3];
    let nv12 = draw(compositor, &plan, &picture, FrameFormat::Nv12)?;
    let (y, c) = nv12.split_at(wide * side);
    let sample = |column: usize, row: usize| {
        let pair = &c[row / 2 * wide + column / 2 * 2..][..2];
        [y[row * wide + column], pair[0], pair[1]]
    };
    let right = close(pixel(4, red_row), &[0, 1, 255])
        && close(pixel(4, blue_row), &[255, 0, 1])
        && close(pixel(page_column, red_row), &[0, 255, 0])
        && close(&sample(4, red_row), &RED)
        && close(&sample(4, blue_row), &BLUE)
        && close(&sample(page_column, red_row), &[173, 42, 26]);
    if right {
        Ok(())
    } else {
        Err(ComposeError::WrongColours)
    }
}

fn draw(
    compositor: &mut Compositor,
    plan: &FramePlan,
    picture: &Picture<'_>,
    format: FrameFormat,
) -> Result<Vec<u8>, ComposeError> {
    compositor.submit(plan, std::slice::from_ref(picture), &[], format)?;
    let frame = compositor.finish()?;
    Ok(frame.map(|f| f.data).unwrap_or_default())
}

fn close(got: &[u8], want: &[u8]) -> bool {
    got.iter()
        .zip(want)
        .all(|(g, w)| g.abs_diff(*w) <= TOLERANCE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opengl_is_used_only_with_the_right_colours() {
        match Compositor::open_checked(wgpu::Backends::GL) {
            Ok(_) => eprintln!("OpenGL draws the right colours here"),
            Err(ComposeError::WrongColours) => eprintln!("OpenGL draws wrong colours here"),
            Err(e @ (ComposeError::NoAdapter(_) | ComposeError::NoDevice(_))) => {
                eprintln!("skipped: {e}");
            }
            Err(e) => panic!("{e}"),
        }
    }
}
