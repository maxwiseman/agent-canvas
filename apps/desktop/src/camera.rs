pub use crate::surface::Camera;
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
