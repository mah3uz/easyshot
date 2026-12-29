use super::state::{CropHandle, CropState};
use es_geom::{Point, Rect};
use kurbo::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropTarget {
    Move,
    Handle(CropHandle),
}

#[derive(Clone, Copy, Debug)]
pub struct CropDrag {
    target: CropTarget,
    last: Point,
    grab: Vec2,
}

impl CropHandle {
    pub fn on(self, rect: Rect) -> Point {
        let u = self.unit_point();
        Point::new(rect.x0 + u.x * rect.width(), rect.y0 + u.y * rect.height())
    }
}

impl CropDrag {
    pub fn new(state: &CropState, target: CropTarget, at: Point) -> Self {
        let grab = match target {
            CropTarget::Move => Vec2::ZERO,
            CropTarget::Handle(h) => h.on(state.rect()) - at,
        };
        Self {
            target,
            last: at,
            grab,
        }
    }

    pub fn target(&self) -> CropTarget {
        self.target
    }

    /// `from_center` resizes symmetrically about the centre.
    pub fn drag_to(&mut self, state: &mut CropState, at: Point, from_center: bool) {
        match self.target {
            CropTarget::Move => state.move_by(at - self.last),
            CropTarget::Handle(h) => state.resize(h, at + self.grab, from_center),
        }
        self.last = at;
    }
}
