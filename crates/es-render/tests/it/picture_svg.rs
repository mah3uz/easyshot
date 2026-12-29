#![allow(clippy::unwrap_used)]

use crate::picture::{folder, refused};
use es_render::picture::{MAX_SIDE, PictureFile, PictureProblem};
use image::RgbaImage;
use std::path::Path;
use tiny_skia::{Pixmap, PremultipliedColorU8};

const DRAWN: u32 = 4096;
const START: &str =
    "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'";

fn svg(attributes: &str, body: &str) -> String {
    format!("{START} {attributes}>{body}</svg>")
}

fn drawn(text: &str) -> ((u32, u32), Pixmap) {
    let file = PictureFile::open(&folder().file("logo.png", text.as_bytes())).unwrap();
    (file.size(), file.read().unwrap())
}

/// At a place in parts of the picture.
fn at(pixels: &Pixmap, x: f64, y: f64) -> [u8; 4] {
    let along = |part: f64, length: u32| (part * f64::from(length)) as u32;
    let pixel = pixels.pixel(along(x, pixels.width()), along(y, pixels.height()));
    of(pixel.unwrap())
}

fn of(p: PremultipliedColorU8) -> [u8; 4] {
    [p.red(), p.green(), p.blue(), p.alpha()]
}

fn why(text: &str) -> PictureProblem {
    refused(&folder().file("logo.svg", text.as_bytes()))
}

#[test]
fn a_drawing_has_the_pixels_of_a_png_made_of_it() {
    let body = "<defs><linearGradient id='g'><stop stop-color='#f80'/>\
        <stop offset='1' stop-color='#08f' stop-opacity='0'/></linearGradient></defs>\
        <rect width='64' height='16' fill='url(#g)'/>\
        <circle cx='32' cy='24' r='7' fill='#fa3' opacity='.5'/>";
    let (size, pixels) = drawn(&svg("width='64' height='32'", body));
    assert_eq!(size, (64, 32));
    assert_eq!((pixels.width(), pixels.height()), (DRAWN, DRAWN / 2));
    let half = at(&pixels, 0.5, 0.75);
    let near = half.iter().zip([128, 85, 26, 128]);
    assert!(near.clone().all(|(a, b)| a.abs_diff(b) <= 1), "{half:?}");
    assert_eq!(at(&pixels, 0.05, 0.9), [0; 4]);

    let straight = pixels.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    let png = RgbaImage::from_raw(pixels.width(), pixels.height(), straight.collect());
    let folder = folder();
    let path = folder.file("logo.png", b"");
    png.unwrap().save(&path).unwrap();
    let png = PictureFile::open(&path).unwrap().read().unwrap();
    let pairs = png.data().iter().zip(pixels.data());
    let off = pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(off <= 1, "off by {off}");
}

#[test]
fn a_drawing_first_shows_in_its_own_size_and_shape() {
    let red = "<rect width='100%' height='100%' fill='red'/>";
    let box_of = |view: &str| svg(&format!("viewBox='{view}'"), red);
    for (text, size) in [
        (svg("width='300' height='200'", red), (300, 200)),
        (svg("width='1in' height='48'", red), (96, 48)),
        (box_of("0 0 120 80"), (120, 80)),
        (box_of("0 0 24.5 10.2"), (1568, 653)),
        (box_of("0 0 100000 50"), (MAX_SIDE, 4)),
        (svg("", "<rect x='20' width='60' height='50'/>"), (80, 50)),
        (svg("", ""), (100, 100)),
    ] {
        let (found, pixels) = drawn(&text);
        assert_eq!(found, size, "{text}");
        assert_eq!(pixels.width().max(pixels.height()), DRAWN, "{text}");
        let shape = |(w, h): (u32, u32)| f64::from(w) / f64::from(h);
        let off = shape((pixels.width(), pixels.height())) / shape(size) - 1.0;
        assert!(off.abs() < 0.002, "{text}: {off}");
    }
    let with_a_mark = format!(
        "\u{feff}<?xml version='1.0'?>\n<!-- a logo -->\n{}",
        svg("", "")
    );
    assert_eq!(drawn(&with_a_mark).0, (100, 100));
    let prefixed = "<s:svg xmlns:s='http://www.w3.org/2000/svg' width='9' height='9'/>";
    assert_eq!(drawn(prefixed).0, (9, 9));
}

/// Drawings made by hand give a shape and its gradient one name.
#[test]
fn a_name_used_twice_leads_to_the_one_that_can_paint() {
    let body = "<rect id='a' width='9' height='9' fill='url(#a)'/>\
        <linearGradient id='a'><stop stop-color='lime'/></linearGradient>";
    let (_, pixels) = drawn(&svg("width='9' height='9'", body));
    assert_eq!(at(&pixels, 0.5, 0.5), [0, 255, 0, 255]);
}

#[test]
fn text_is_drawn_with_the_fonts_of_the_system() {
    let words = |family: &str| {
        let text = format!("<text y='30' font-size='30' font-family='{family}'>Hello</text>");
        let (_, pixels) = drawn(&svg("width='100' height='40'", &text));
        pixels.pixels().iter().filter(|p| p.alpha() > 200).count()
    };
    for family in ["sans-serif", "No Such Font"] {
        assert!(words(family) > 10_000, "{family}");
    }
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let all = (0..3).fold(0, |all, i| {
            all << 8 | u32::from(*three.get(i).unwrap_or(&0))
        });
        for i in 0..=three.len() {
            out.push(DIGITS[(all >> (18 - 6 * i) & 63) as usize].into());
        }
        out.push_str(&"="[..usize::from(three.len() < 3)].repeat(3 - three.len()));
    }
    out
}

fn image(href: &str) -> String {
    svg(
        "width='64' height='64'",
        &format!("<image width='64' height='64' href='{href}'/>"),
    )
}

#[test]
fn only_pictures_inside_the_file_are_drawn() {
    let folder = folder();
    let secret = folder.file("secret.png", b"");
    RgbaImage::from_pixel(8, 8, image::Rgba([0, 255, 0, 255]))
        .save(&secret)
        .unwrap();
    let green = "<rect width='9' height='9' fill='lime'/>";
    let other = folder.file("other.svg", svg("width='9' height='9'", green).as_bytes());

    let png = std::fs::read(&secret).unwrap();
    let nested = std::fs::read(&other).unwrap();
    for (kind, bytes) in [("png", &png), ("svg+xml", &nested)] {
        let inside = image(&format!("data:image/{kind};base64,{}", base64(bytes)));
        assert_eq!(at(&drawn(&inside).1, 0.5, 0.5), [0, 255, 0, 255], "{kind}");
    }
    let nested = image(secret.to_str().unwrap());
    let nested = image(&format!(
        "data:image/svg+xml;base64,{}",
        base64(nested.as_bytes())
    ));
    let link = |path: &Path| format!("file://{}", path.display());
    let entity = format!(
        "<!DOCTYPE svg [<!ENTITY x SYSTEM '{}'>]>{}",
        secret.display(),
        svg("width='9' height='9'", "<desc>&x;</desc>")
    );
    for text in [
        image(secret.to_str().unwrap()),
        image("secret.png"),
        image("other.svg"),
        image(other.to_str().unwrap()),
        image(&link(&secret)),
        image("https://example.com/a.png"),
        nested,
        entity,
    ] {
        let path = folder.file("logo.svg", text.as_bytes());
        let read = PictureFile::open(&path).and_then(PictureFile::read);
        let is_empty = |p: Pixmap| p.data().iter().all(|b| *b == 0);
        assert!(read.map_or(true, is_empty), "{text}");
    }
}

#[test]
fn a_drawing_that_asks_for_too_much_is_refused() {
    let sized = |body: &str| svg("width='100' height='100'", body);
    let deep = |tags: usize| sized(&("<g>".repeat(tags) + &"</g>".repeat(tags)));
    let laughs: String = (0..10)
        .map(|i| format!("<!ENTITY a{} '{}'>", i + 1, format!("&a{i};").repeat(10)))
        .collect();
    let laughs = format!("<!DOCTYPE svg [{laughs}]>{}", sized("<text>&a10;</text>"));
    for (name, text) in [
        ("deep", deep(100_000)),
        ("laughs", laughs),
        ("elements", sized(&"<g/>".repeat(300_000))),
        ("too long a file", sized(&" ".repeat(33 << 20))),
    ] {
        let found = why(&text);
        let is_refused = matches!(found, PictureProblem::TooLarge | PictureProblem::Damaged);
        assert!(is_refused, "{name}: {found:?}");
    }
}

#[test]
fn what_is_not_a_whole_drawing_says_why() {
    let mut cut = svg("width='9' height='9'", "<g/><g/>");
    cut.truncate(cut.len() - 8);
    let flat = svg("width='0' height='-3'", "");
    for (text, problem) in [
        (
            "<html><body><svg/></body></html>",
            PictureProblem::OtherKind,
        ),
        ("<svg", PictureProblem::Damaged),
        ("<svg><<<>>></svg>", PictureProblem::Damaged),
        ("words about <svg>", PictureProblem::OtherKind),
        (&cut, PictureProblem::Damaged),
        (&flat, PictureProblem::Damaged),
    ] {
        assert_eq!(why(text), problem, "{text}");
    }
    let mut latin = svg("width='9' height='9'", "").into_bytes();
    latin.extend([0xE9, 0xFF]);
    assert_eq!(
        refused(&folder().file("logo.svg", &latin)),
        PictureProblem::Damaged
    );
    let packed = [0x1F, 0x8B, 8, 0, 0, 0];
    assert_eq!(
        refused(&folder().file("logo.svgz", &packed)),
        PictureProblem::OtherKind
    );
}
