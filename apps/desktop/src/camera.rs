use crate::window::{EDGE, TITLEBAR};
use canvas_core::{Point, Rect};

#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub window: Point,
    pub left: f32,
    pub right: f32,
    pub stage: Rect,
}

impl Metrics {
    pub fn new(window: (f32, f32), left: bool, right: bool) -> Self {
        let (w, h) = window;
        let left = if !left {
            0.
        } else if w < 1100. {
            198.
        } else {
            228.
        };
        let right = if !right {
            0.
        } else if w < 1100. {
            228.
        } else {
            256.
        };
        let stage = Rect::new(
            EDGE + left,
            TITLEBAR + 1.,
            (w - EDGE * 2. - left - right).max(1.),
            (h - TITLEBAR - 1. - EDGE).max(1.),
        );
        Self {
            window: Point::new(w, h),
            left,
            right,
            stage,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub center: Point,
    pub zoom: f32,
}

impl Camera {
    pub fn fit(r: Option<Rect>, size: Point) -> Self {
        let Some(r) = r else {
            return Self {
                center: Point::ZERO,
                zoom: 1.,
            };
        };
        let inset = (size.x * 0.073).clamp(30., 78.);
        let zx = (size.x - inset * 2.).max(1.) / r.w;
        let zy = (size.y - 160.).max(1.) / r.h;
        let zoom = zx.min(zy).clamp(0.01, 2.);
        Self {
            zoom,
            center: r.center() + Point::new(0., 16. / zoom),
        }
    }
    pub fn origin(self, size: Point) -> Point {
        size * 0.5 - self.center * self.zoom
    }
    pub fn world(self, p: Point, size: Point) -> Point {
        (p - self.origin(size)) / self.zoom
    }
    pub fn screen(self, p: Point, size: Point) -> Point {
        self.origin(size) + p * self.zoom
    }
    pub fn rect(self, b: Rect, size: Point) -> Rect {
        b.scaled(self.zoom).translated(self.origin(size))
    }
    pub fn zoom_at(&mut self, point: Point, size: Point, factor: f32) {
        let before = self.world(point, size);
        self.zoom = (self.zoom * factor).clamp(0.01, 64.);
        self.center = self.center + before - self.world(point, size);
    }
}
