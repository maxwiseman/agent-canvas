use serde::{Deserialize, Serialize};
use std::ops::{Add, Div, Mul, Sub};

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const ZERO: Self = Self::new(0., 0.);
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn len(self) -> f32 {
        self.x.hypot(self.y)
    }
    pub fn round(self) -> Self {
        Self::new(self.x.round(), self.y.round())
    }
    pub fn scaled(self, sx: f32, sy: f32) -> Self {
        Self::new(self.x * sx, self.y * sy)
    }
    pub fn rotate(self, radians: f32) -> Self {
        let (s, c) = radians.sin_cos();
        Self::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }
    pub fn at(self, origin: Self, angle: f32) -> Self {
        (self - origin).rotate(angle.to_radians()) + origin
    }
    pub fn array(self) -> [f32; 2] {
        [self.x, self.y]
    }
    pub fn normalized_in(self, r: Rect) -> Self {
        (self - r.origin()).scaled(1. / r.w, 1. / r.h)
    }
    pub fn placed_in(self, r: Rect) -> Self {
        self.scaled(r.w, r.h) + r.origin()
    }
    pub fn distance_to_segment(self, a: Self, b: Self) -> f32 {
        let v = b - a;
        let d = self - a;
        let t = (d.x * v.x + d.y * v.y) / (v.x * v.x + v.y * v.y).max(1e-9);
        (d - v * t.clamp(0., 1.)).len()
    }
}
impl Add for Point {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}
impl Mul<f32> for Point {
    type Output = Self;
    fn mul(self, factor: f32) -> Self {
        self.scaled(factor, factor)
    }
}
impl Div<f32> for Point {
    type Output = Self;
    fn div(self, factor: f32) -> Self {
        Self::new(self.x / factor, self.y / factor)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn between(a: Point, b: Point) -> Self {
        Self::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        )
    }
    pub fn centered(c: Point, size: Point) -> Self {
        Self::new(c.x - size.x * 0.5, c.y - size.y * 0.5, size.x, size.y)
    }
    pub fn origin(self) -> Point {
        Point::new(self.x, self.y)
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn end(self) -> Point {
        self.origin() + self.size()
    }
    pub fn size(self) -> Point {
        Point::new(self.w, self.h)
    }
    pub fn center(self) -> Point {
        self.origin() + self.size() * 0.5
    }
    pub fn translated(self, by: Point) -> Self {
        Self {
            x: self.x + by.x,
            y: self.y + by.y,
            ..self
        }
    }
    pub fn scaled(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k, self.w * k, self.h * k)
    }
    pub fn outset(self, n: f32) -> Self {
        Self::new(self.x - n, self.y - n, self.w + 2. * n, self.h + 2. * n)
    }
    pub fn intersects(self, r: Self) -> bool {
        self.right() >= r.x && self.x <= r.right() && self.bottom() >= r.y && self.y <= r.bottom()
    }
    pub fn contains(self, p: Point) -> bool {
        self.x <= p.x && p.x <= self.right() && self.y <= p.y && p.y <= self.bottom()
    }
    pub fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }
    pub fn rotated(self, degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        let size = Point::new(
            self.w * c.abs() + self.h * s.abs(),
            self.h * c.abs() + self.w * s.abs(),
        );
        Self::centered(self.center(), size)
    }
    pub fn anchors(self, horizontal: bool) -> [f32; 3] {
        if horizontal {
            [self.x, self.center().x, self.right()]
        } else {
            [self.y, self.center().y, self.bottom()]
        }
    }
    pub fn map(self, from: Self, to: Self) -> Self {
        let origin = self.origin().normalized_in(from).placed_in(to);
        Self::new(
            origin.x,
            origin.y,
            self.w * to.w / from.w,
            self.h * to.h / from.h,
        )
    }
    pub fn with_min_size(self) -> Self {
        Self {
            w: self.w.max(1.),
            h: self.h.max(1.),
            ..self
        }
    }
    pub fn is_valid(self) -> bool {
        self.x.abs() <= 1e7
            && self.y.abs() <= 1e7
            && self.w > 0.
            && self.h > 0.
            && self.w <= 1e6
            && self.h <= 1e6
    }
    pub fn enclosing(points: impl IntoIterator<Item = Point>) -> Option<Self> {
        points
            .into_iter()
            .map(|p| Self::new(p.x, p.y, 0., 0.))
            .reduce(Self::union)
    }
}
