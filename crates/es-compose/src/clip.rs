use es_geom::Rect;
use es_model::studio::{UnitRect, VideoLayer};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Clip {
    pub rect: Rect,
    radius: f64,
}

impl Clip {
    /// While the picture is zoomed, what is off its card must not lie on the background.
    pub fn to_zoomed(screen: Option<&VideoLayer>) -> Option<Self> {
        screen.filter(|s| s.crop != UnitRect::FULL).map(Self::to)
    }

    /// None while two cards lie in different places, so that a mask never misses one of them.
    pub fn to_card(screen: &[VideoLayer]) -> Option<Self> {
        let clip = Self::to(screen.first()?);
        screen.iter().all(|s| Self::to(s) == clip).then_some(clip)
    }

    pub fn new(rect: Rect, radius: f64) -> Self {
        Self { rect, radius }
    }

    fn to(layer: &VideoLayer) -> Self {
        Self::new(layer.place, layer.corner_radius)
    }

    pub fn uniform(clip: Option<Self>) -> ([f64; 4], f64) {
        const EVERYWHERE: f64 = 1e6;
        let clip = clip.unwrap_or(Clip {
            rect: Rect::new(-EVERYWHERE, -EVERYWHERE, EVERYWHERE, EVERYWHERE),
            radius: 0.0,
        });
        let (center, half) = (clip.rect.center(), clip.rect.size() / 2.0);
        (
            [center.x, center.y, half.width, half.height],
            clip.radius.clamp(0.0, half.width.min(half.height).max(0.0)),
        )
    }
}
