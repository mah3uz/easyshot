use crate::support::{Film, compositor, draw, layer, off, plan, rgb, whole};
use es_compose::{ColorRange, FrameFormat};
use es_model::background::{BackgroundColor, BackgroundStyle};

/// The 75% bars, black and white in BT.709 limited range as SMPTE RP 219 gives them, with their RGB.
const BARS: [([u8; 3], [u8; 3]); 9] = [
    ([180, 128, 128], [191, 191, 191]),
    ([168, 44, 136], [191, 191, 0]),
    ([145, 147, 44], [0, 191, 191]),
    ([133, 63, 52], [0, 191, 0]),
    ([63, 193, 204], [191, 0, 191]),
    ([51, 109, 212], [191, 0, 0]),
    ([28, 212, 120], [0, 0, 191]),
    ([16, 128, 128], [0, 0, 0]),
    ([235, 128, 128], [255, 255, 255]),
];

fn matrix([y, cb, cr]: [u8; 3], range: ColorRange) -> [u8; 3] {
    let (y, cb, cr) = (f64::from(y), f64::from(cb) - 128.0, f64::from(cr) - 128.0);
    let (y, c) = match range {
        ColorRange::Limited => ((y - 16.0) * 255.0 / 219.0, 255.0 / 224.0),
        ColorRange::Full => (y, 1.0),
    };
    let r = y + 1.5748 * c * cr;
    let b = y + 1.8556 * c * cb;
    let g = (y - 0.2126 * r - 0.0722 * b) / 0.7152;
    [r, g, b].map(|v| v.round().clamp(0.0, 255.0) as u8)
}

const PATCH: u32 = 8;
const GRID: u32 = 64;

fn patches(range: ColorRange, of: impl Fn(u32) -> [u8; 3]) -> Film {
    let index = |x: u32, y: u32| y / PATCH * GRID + x / PATCH;
    let side = GRID * PATCH;
    Film::new(
        (side, side),
        13,
        range,
        |x, y| of(index(x, y))[0],
        |x, y| {
            let [_, cb, cr] = of(index(x * 2, y * 2));
            [cb, cr]
        },
    )
}

fn centre(i: u32) -> (u32, u32) {
    (i % GRID * PATCH + PATCH / 2, i / GRID * PATCH + PATCH / 2)
}

#[test]
fn colour_bars_come_out_as_the_standard_says() {
    let Some(mut c) = compositor("colour_bars") else {
        return;
    };
    let film = patches(ColorRange::Limited, |i| BARS[i as usize % BARS.len()].0);
    let size = (film.width, film.height);
    let frame = draw(
        &mut c,
        &plan(size, vec![layer(1, whole(size))]),
        &[&film],
        FrameFormat::Bgra,
    );
    for (i, (_, want)) in (0..).zip(BARS) {
        let (x, y) = centre(i);
        assert!(off(rgb(&frame, x, y), want) <= 1, "bar {i}: {want:?}");
    }
}

#[test]
fn both_ranges_convert_within_one_of_the_exact_matrix() {
    let Some(mut c) = compositor("both_ranges") else {
        return;
    };
    for range in [ColorRange::Limited, ColorRange::Full] {
        let of = |i: u32| {
            [
                (i * 97 % 256) as u8,
                (i * 61 % 256) as u8,
                (i / 7 * 101 % 256) as u8,
            ]
        };
        let film = patches(range, of);
        let size = (film.width, film.height);
        let plan = plan(size, vec![layer(1, whole(size))]);
        let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        for i in 0..GRID * GRID {
            let (x, y) = centre(i);
            let (got, want) = (rgb(&frame, x, y), matrix(of(i), range));
            assert!(
                off(got, want) <= 1,
                "{range:?} {:?}: {got:?} {want:?}",
                of(i)
            );
        }
    }
}

#[test]
fn nv12_out_holds_the_standard_values() {
    let Some(mut c) = compositor("nv12_out") else {
        return;
    };
    for (want, [r, g, b]) in BARS {
        let part = |v: u8| f64::from(v) / 255.0;
        let mut plan = plan((130, 34), Vec::new());
        plan.background =
            BackgroundStyle::Solid(BackgroundColor::custom(part(r), part(g), part(b)));
        let frame = draw(&mut c, &plan, &[], FrameFormat::Nv12);
        let (luma, chroma) = frame.data.split_at(130 * 34);
        assert_eq!(chroma.len(), 130 * 17);
        assert!(luma.iter().all(|y| y.abs_diff(want[0]) <= 2), "{want:?}");
        for pair in chroma.as_chunks::<2>().0 {
            assert!(
                pair[0].abs_diff(want[1]) <= 2 && pair[1].abs_diff(want[2]) <= 2,
                "{want:?}: {pair:?}"
            );
        }
    }
}

#[test]
fn a_colour_edge_keeps_its_place_through_nv12_and_back() {
    let Some(mut c) = compositor("a_colour_edge") else {
        return;
    };
    let size = (64, 16);
    let left_sited = |x: u32| if x < 16 { [102, 240] } else { [240, 118] };
    let film = Film::new(
        size,
        0,
        ColorRange::Limited,
        |x, _| if x < 32 { 63 } else { 32 },
        |x, _| left_sited(x),
    );
    let plan = plan(size, vec![layer(1, whole(size))]);
    let bgra = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    let chroma_at = |v: f64| {
        let mix = |a: f64, b: f64| (a + (b - a) * v).round() as u8;
        [mix(102.0, 240.0), mix(240.0, 118.0)]
    };
    // Column 30 sits on a chroma sample; 31 is halfway to the next one, at column 32.
    for (x, luma, share) in [(30, 63, 0.0), (31, 63, 0.5), (32, 32, 1.0)] {
        let [cb, cr] = chroma_at(share);
        let want = matrix([luma, cb, cr], ColorRange::Limited);
        assert!(off(rgb(&bgra, x, 8), want) <= 2, "column {x}");
    }
}
