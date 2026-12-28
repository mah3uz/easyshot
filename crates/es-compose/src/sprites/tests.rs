use super::cache::Content;
use super::*;
use es_model::background::Alignment;
use es_model::shape::GeoProps;
use es_model::studio::{AnnotationId, FramePlan, ItemId};

fn gpu(test: &str) -> Option<Gpu> {
    let gpu = Gpu::open(wgpu::Backends::VULKAN).ok();
    if gpu.is_none() {
        eprintln!("skipped {test}: no Vulkan device");
    }
    gpu
}

fn arrow() -> AnnotationLayer {
    AnnotationLayer {
        id: AnnotationId::from_number(1),
        shape: AnnoShape::new(10.0, 10.0, ShapeKind::Arrow(Default::default())),
        page_origin: Point::ZERO,
        page_scale: 1.0,
        opacity: 1.0,
    }
}

#[test]
fn a_fade_a_move_and_a_small_zoom_reuse_the_painted_sprite() {
    let Some(gpu) = gpu("a_fade_a_move") else {
        return;
    };
    let mut sprites = Sprites::default();
    let mut texture = |layer: AnnotationLayer| {
        let placed = sprites.annotation(&gpu, &layer, None);
        placed.expect("placed").expect("something").texture
    };
    let first = arrow();
    let painted = texture(first.clone());
    for i in 1..30 {
        let mut next = first.clone();
        next.opacity = f64::from(i) / 30.0;
        next.page_origin = Point::new(f64::from(i) * 0.3, 4.0);
        next.page_scale = 1.0 - f64::from(i) * 0.002;
        assert_eq!(texture(next), painted, "frame {i}");
    }

    let mut edited = first.clone();
    edited.shape.rotation = 0.1;
    assert_ne!(texture(edited), painted, "an edit is painted");
    let mut larger = first;
    larger.page_scale = 2.0;
    let larger = texture(larger);
    assert!(
        larger.width() > painted.width() * 3 / 2,
        "twice the size is painted at that size"
    );
}

#[test]
fn a_title_fades_from_one_sprite() {
    let Some(gpu) = gpu("a_title_fades") else {
        return;
    };
    let mut sprites = Sprites::default();
    let title = |opacity| TitleLayer {
        text: TextProps {
            text: "Hello".into(),
            ..TextProps::default()
        },
        anchor: Anchor {
            point: Point::new(50.0, 50.0),
            at: Alignment::Center,
        },
        text_scale: 1.0,
        opacity,
    };
    let mut texture = |opacity| {
        let placed = sprites.title(&gpu, &title(opacity)).expect("placed");
        placed.map(|p| p.texture)
    };
    let painted = texture(0.1);
    assert!(painted.is_some());
    assert_eq!(texture(0.7), painted);
    assert_eq!(texture(0.0), None);
}

#[test]
fn the_cache_stays_under_its_limit_and_drops_what_was_used_longest_ago() {
    let Some(gpu) = gpu("the_cache_stays") else {
        return;
    };
    const SPRITE: u64 = 10 * 10 * 4;
    let mut cache = Cache::with_limit(3 * SPRITE);
    let mut painted = Vec::new();
    let mut show = |cache: &mut Cache, item: u32| {
        let content = Content::Keys(vec![item.to_string()]);
        let got = cache.get(&gpu, content, 1.0, || {
            painted.push(item);
            Ok(Some(Painted {
                pixels: Pixmap::new(10, 10).expect("a sprite"),
                origin: [0.0; 2],
                scale: 1.0,
            }))
        });
        assert!(got.expect("painted").is_some());
        assert!(cache.bytes() <= 3 * SPRITE);
    };
    for item in [1, 2, 3, 1, 4, 1, 3, 2] {
        show(&mut cache, item);
    }
    assert_eq!(painted, [1, 2, 3, 4, 2]);
}

#[test]
fn an_item_larger_than_a_sprite_may_be_keeps_its_place_and_size() {
    let huge = AnnoShape::new(
        -500.0,
        0.0,
        ShapeKind::Geo(GeoProps {
            w: 20_000.0,
            h: 1000.0,
            ..GeoProps::default()
        }),
    );
    let list = draw_list(&Text::default(), huge);
    let painted = paint(&list, 2.0).expect("painted").expect("something");
    let width = f64::from(painted.pixels.width());
    assert!(width <= paint::MAX_SIDE, "{width}");
    let left = painted.origin[0] / painted.scale;
    let right = (painted.origin[0] + width) / painted.scale;
    assert!((-560.0..=-504.0).contains(&left), "{left}");
    assert!((19_504.0..=19_560.0).contains(&right), "{right}");
}

#[test]
fn many_large_images_in_one_frame_stay_under_the_limit_and_are_painted_once() {
    let Some(gpu) = gpu("many_large_images") else {
        return;
    };
    const FRAME: (u32, u32) = (3840, 2160);
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("small.png");
    let small = Pixmap::new(16, 9).expect("a picture");
    std::fs::write(&path, small.encode_png().expect("encoded")).expect("written");
    let image = |i: u32| ImageLayer {
        id: es_model::studio::ImageId::from_number(i.into()),
        image: path.clone(),
        crop: UnitRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0 / f64::from(i),
        },
        place: Rect::new(0.0, 0.0, FRAME.0.into(), FRAME.1.into()),
        corner_radius: 0.0,
        opacity: 1.0,
    };
    let mut plan = FramePlan {
        width: FRAME.0,
        height: FRAME.1,
        images: (1..=5).map(image).collect(),
        ..FramePlan::default()
    };
    assert_eq!(image_scale(&plan), 1.0, "five of them fit as they are");
    plan.images = (1..=12).map(image).collect();
    let scale = image_scale(&plan);
    let mut sprites = Sprites::default();
    let mut textures = || -> Vec<_> {
        let placed = plan.images.iter().map(|layer| {
            let placed = sprites.image(&gpu, layer, scale, FRAME);
            placed.expect("placed").expect("seen")
        });
        placed.map(|p| (p.bounds(), p.texture)).collect()
    };
    let first = textures();
    let bytes = first.iter().map(|(_, t)| t.width() * t.height() * 4);
    assert!(bytes.sum::<u32>() <= 193 << 20);
    for (bounds, _) in &first {
        let off = (bounds.width() - 3840.0)
            .abs()
            .max((bounds.height() - 2160.0).abs());
        assert!(
            off <= 1.0,
            "a smaller sprite covers the same place: {bounds:?}"
        );
    }
    assert!(first == textures(), "none was pushed out by another");
}
