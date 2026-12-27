use super::cache::Content;
use super::*;
use es_model::background::Alignment;
use es_model::shape::GeoProps;
use es_model::studio::{AnnotationId, ItemId};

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
        let content = Content::Logo(item.to_string().into());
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
    assert!(width <= MAX_SIDE, "{width}");
    let left = painted.origin[0] / painted.scale;
    let right = (painted.origin[0] + width) / painted.scale;
    assert!((-560.0..=-504.0).contains(&left), "{left}");
    assert!((19_504.0..=19_560.0).contains(&right), "{right}");
}
