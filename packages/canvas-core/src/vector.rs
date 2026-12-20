//! Geometry is stored in layer-relative units. A resize never rewrites path data.
use crate::{Point, Rect};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub at: Point,
    pub incoming: Point,
    pub outgoing: Point,
}

impl Vertex {
    pub fn corner(at: Point) -> Self {
        Self {
            at,
            incoming: at,
            outgoing: at,
        }
    }
    pub fn smooth(at: Point, arm: Point) -> Self {
        Self {
            at,
            incoming: at - arm,
            outgoing: at + arm,
        }
    }
    pub fn map(self, f: impl Fn(Point) -> Point) -> Self {
        Self {
            at: f(self.at),
            incoming: f(self.incoming),
            outgoing: f(self.outgoing),
        }
    }
    pub fn straight_to(self, next: Self) -> bool {
        self.at == self.outgoing && next.at == next.incoming
    }
    pub fn split(&mut self, next: &mut Self, t: f32) -> Self {
        let lerp = |p: Point, q: Point| p + (q - p) * t;
        if self.straight_to(*next) {
            return Self::corner(lerp(self.at, next.at));
        }
        let mid = lerp(self.outgoing, next.incoming);
        self.outgoing = lerp(self.at, self.outgoing);
        next.incoming = lerp(next.incoming, next.at);
        let incoming = lerp(self.outgoing, mid);
        let outgoing = lerp(mid, next.incoming);
        Self {
            at: lerp(incoming, outgoing),
            incoming,
            outgoing,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contour {
    pub vertices: Vec<Vertex>,
    pub closed: bool,
}

impl Contour {
    pub fn polygon(points: impl IntoIterator<Item = Point>, closed: bool) -> Self {
        Self {
            vertices: points.into_iter().map(Vertex::corner).collect(),
            closed,
        }
    }
    pub fn regular(sides: usize, star: bool, inner: f32) -> Self {
        let n = if star { 2 * sides } else { sides };
        Self::polygon(
            (0..n).map(|i| {
                let angle = i as f32 * TAU / n as f32 - FRAC_PI_2;
                let radius = if star && i % 2 == 1 { inner } else { 1. };
                Point::new(0.5, 0.5) + Point::new(angle.cos(), angle.sin()) * (radius * 0.5)
            }),
            true,
        )
    }
    pub fn ellipse() -> Self {
        let vertices = (0..4)
            .map(|i| {
                let (s, c) = (i as f32 * FRAC_PI_2).sin_cos();
                Vertex::smooth(
                    Point::new(0.5 + c * 0.5, 0.5 + s * 0.5),
                    Point::new(-s, c) * 0.2761424,
                )
            })
            .collect();
        Self {
            vertices,
            closed: true,
        }
    }
    pub fn map(&mut self, f: impl Fn(Point) -> Point) {
        for v in &mut self.vertices {
            *v = v.map(&f);
        }
    }
    pub fn segments(&self) -> impl Iterator<Item = (Vertex, Vertex)> + '_ {
        self.vertices
            .iter()
            .copied()
            .zip(self.vertices.iter().copied().cycle().skip(1))
            .take(if self.closed {
                self.vertices.len()
            } else {
                self.vertices.len().saturating_sub(1)
            })
    }
    pub fn flatten(&self, rect: Rect, steps: usize) -> Vec<Point> {
        let mut points = Vec::new();
        if let Some(v) = self.vertices.first() {
            points.push(v.at.placed_in(rect));
        }
        for (a, b) in self.segments() {
            if !a.straight_to(b) {
                for i in 1..steps {
                    let t = i as f32 / steps as f32;
                    let u = 1. - t;
                    points.push(
                        (a.at * (u * u * u)
                            + a.outgoing * (3. * u * u * t)
                            + b.incoming * (3. * u * t * t)
                            + b.at * (t * t * t))
                            .placed_in(rect),
                    );
                }
            }
            points.push(b.at.placed_in(rect));
        }
        points
    }
    pub fn hit(&self, rect: Rect, p: Point, tolerance: f32) -> (bool, bool) {
        let mut inside = false;
        let mut edge = false;
        let points = self.flatten(rect, 16);
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if p.distance_to_segment(a, b) <= tolerance {
                edge = true;
            }
            if self.closed
                && (a.y > p.y) != (b.y > p.y)
                && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
            {
                inside = !inside;
            }
        }
        (inside, edge)
    }
}

/// Convert paths expressed in drawing coordinates into a bounding box and normalized paths.
pub fn fit_contours(contours: &mut [Contour]) -> Rect {
    let r = Rect::enclosing(
        contours
            .iter()
            .flat_map(|c| c.flatten(Rect::new(0., 0., 1., 1.), 24)),
    )
    .unwrap_or_default()
    .with_min_size();
    for c in contours {
        c.map(|p| p.normalized_in(r));
    }
    r
}
