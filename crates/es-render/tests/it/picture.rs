#![allow(clippy::unwrap_used)]

use es_render::picture::{MAX_SIDE, PictureFile, PictureProblem};
use image::codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder};
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];

/// Red on the left half, blue on the right half.
fn halves(width: u32, height: u32) -> RgbImage {
    let red = |x| if x < width / 2 { RED } else { BLUE };
    RgbImage::from_fn(width, height, |x, _| Rgb(red(x)))
}

/// An Exif block that holds nothing but the orientation.
fn turned(orientation: u8) -> Vec<u8> {
    let mut exif = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
    exif
}

fn encoded(mut encoder: impl ImageEncoder, image: &RgbImage, exif: Option<Vec<u8>>) {
    if let Some(exif) = exif {
        encoder.set_exif_metadata(exif).unwrap();
    }
    let (width, height) = image.dimensions();
    encoder
        .write_image(image, width, height, ExtendedColorType::Rgb8)
        .unwrap();
}

struct Folder(TempDir);

impl Folder {
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn picture(&self, kind: &str, image: &RgbImage, exif: Option<Vec<u8>>) -> PathBuf {
        let mut out = Vec::new();
        match kind {
            "png" => encoded(PngEncoder::new(&mut out), image, exif),
            "jpg" => encoded(JpegEncoder::new_with_quality(&mut out, 95), image, exif),
            _ => encoded(WebPEncoder::new_lossless(&mut out), image, exif),
        }
        self.file(&format!("{kind}.txt"), &out)
    }
}

fn folder() -> Folder {
    Folder(tempfile::tempdir().unwrap())
}

fn refused(path: &Path) -> PictureProblem {
    let read = PictureFile::open(path).and_then(PictureFile::read);
    read.err().unwrap()
}

#[test]
fn a_picture_is_told_by_its_content_and_turned_as_its_file_says() {
    let folder = folder();
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 40);
    for kind in ["png", "jpg", "webp"] {
        for (orientation, size, top_left, bottom_right) in [
            (1, (64, 32), RED, BLUE),
            (3, (64, 32), BLUE, RED),
            (6, (32, 64), RED, BLUE),
            (8, (32, 64), BLUE, RED),
        ] {
            let path = folder.picture(kind, &halves(64, 32), Some(turned(orientation)));
            let file = PictureFile::open(&path).unwrap();
            assert_eq!(file.size(), size, "{kind} {orientation}");
            let pixels = file.read().unwrap();
            assert_eq!((pixels.width(), pixels.height()), size);
            let at = |x, y| {
                let pixel = pixels.pixel(x, y).unwrap();
                [pixel.red(), pixel.green(), pixel.blue()]
            };
            let ends = (at(2, 2), at(size.0 - 3, size.1 - 3));
            let right = near(ends.0, top_left) && near(ends.1, bottom_right);
            assert!(right, "{kind} {orientation}: {ends:?}");
        }
    }
}

#[test]
fn a_very_wide_picture_is_made_smaller_and_not_refused() {
    let folder = folder();
    let wide = folder.picture("png", &halves(40_000, 50), Some(turned(6)));
    let file = PictureFile::open(&wide).unwrap();
    let size = file.size();
    assert_eq!(size, (10, MAX_SIDE));
    let pixels = file.read().unwrap();
    assert_eq!((pixels.width(), pixels.height()), size);
}

fn crc(bytes: &[u8]) -> u32 {
    let one = |crc: u32, _| (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
    !bytes
        .iter()
        .fold(!0, |crc, byte| (0..8).fold(crc ^ u32::from(*byte), one))
}

/// A PNG that says it is this large and has next to nothing in it.
fn hollow(side: u32) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = b"IHDR".to_vec();
    header.extend([side.to_be_bytes(), side.to_be_bytes()].concat());
    header.extend([8, 6, 0, 0, 0]);
    for chunk in [header, b"IDAT\x78\x9c".to_vec()] {
        png.extend((chunk.len() as u32 - 4).to_be_bytes());
        png.extend(&chunk);
        png.extend(crc(&chunk).to_be_bytes());
    }
    png
}

#[test]
fn a_picture_that_needs_too_much_memory_is_refused_before_it_is_decoded() {
    let folder = folder();
    let open = |side| PictureFile::open(&folder.file("hollow.png", &hollow(side)));
    assert!(open(16_384).is_ok());
    assert_eq!(open(16_385).err(), Some(PictureProblem::TooLarge));
    assert_eq!(open(u32::MAX >> 1).err(), Some(PictureProblem::TooLarge));

    let path = folder.picture("jpg", &halves(8, 8), None);
    let file = std::fs::File::options().append(true).open(&path).unwrap();
    file.set_len((1 << 30) + 1).unwrap();
    assert_eq!(refused(&path), PictureProblem::TooLarge);
}

#[test]
fn what_is_not_a_still_picture_says_why() {
    let folder = folder();
    let svg = "<?xml version=\"1.0\"?>\n<!-- a logo -->\n<svg xmlns=\"x\"/>";
    for (bytes, why) in [
        (svg.as_bytes(), PictureProblem::Svg),
        (b"GIF89a\x01\0\x01\0\0\0\0", PictureProblem::Gif),
        (b"<html></html>", PictureProblem::OtherKind),
        (b"", PictureProblem::OtherKind),
        (b"\x89PNG\r\n\x1a\nrubbish", PictureProblem::Damaged),
    ] {
        assert_eq!(refused(&folder.file("logo.png", bytes)), why);
    }
    let whole = std::fs::read(folder.picture("png", &halves(300, 300), None)).unwrap();
    let cut = folder.file("cut.png", &whole[..whole.len() * 2 / 3]);
    assert_eq!(refused(&cut), PictureProblem::Damaged);
    assert_eq!(refused(folder.0.path()), PictureProblem::NotAFile);
    assert_eq!(refused(Path::new("/dev/zero")), PictureProblem::NotAFile);
    let gone = folder.0.path().join("gone.png");
    assert_eq!(refused(&gone), PictureProblem::File(ErrorKind::NotFound));
}
