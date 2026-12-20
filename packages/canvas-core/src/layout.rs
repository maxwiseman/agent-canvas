use crate::{Align, Kind, Layer, Point, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pin {
    #[default]
    Start,
    Center,
    End,
    Stretch,
    Scale,
}

impl Pin {
    fn apply(self, pos: f32, size: f32, old: f32, new: f32) -> (f32, f32) {
        let delta = new - old;
        match self {
            Self::Start => (pos, size),
            Self::Center => (pos + delta * 0.5, size),
            Self::End => (pos + delta, size),
            Self::Stretch => (pos, (size + delta).max(1.)),
            Self::Scale => (pos * new / old, (size * new / old).max(1.)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flow {
    #[default]
    Row,
    Column,
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub flow: Flow,
    pub gap: f32,
    pub padding: f32,
    pub align: Align,
    pub columns: u8,
    pub hug: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            flow: Flow::Row,
            gap: 12.,
            padding: 16.,
            align: Align::Start,
            columns: 2,
            hug: true,
        }
    }
}

impl Layout {
    pub(crate) fn valid(self) -> bool {
        (0.0..=10000.).contains(&self.gap)
            && (0.0..=10000.).contains(&self.padding)
            && (1..=64).contains(&self.columns)
    }
}

/// Sizes intrinsic tracks first, then positions items within them. Hidden children
/// retain their coordinates so toggling visibility is reversible.
fn tracks(node: &mut Layer, layout: Layout) {
    let count = node.children.iter().filter(|n| !n.hidden).count();
    if count == 0 {
        return;
    }
    let cols = match layout.flow {
        Flow::Row => count,
        Flow::Column => 1,
        Flow::Grid => (layout.columns as usize).clamp(1, count),
    };
    let rows = count.div_ceil(cols);
    let mut widths = vec![0.0_f32; cols];
    let mut heights = vec![0.0_f32; rows];
    for (i, n) in node.children.iter().filter(|n| !n.hidden).enumerate() {
        widths[i % cols] = widths[i % cols].max(n.bounds.w);
        heights[i / cols] = heights[i / cols].max(n.bounds.h);
    }
    let place = |sizes: &mut [f32], extent: &mut f32, stretch: bool| {
        let length =
            sizes.iter().sum::<f32>() + layout.gap * (sizes.len() - 1) as f32 + layout.padding * 2.;
        if layout.hug {
            *extent = length.max(1.);
        } else if stretch {
            let extra = (*extent - length).max(0.) / sizes.len() as f32;
            for s in sizes.iter_mut() {
                *s += extra;
            }
        }
        let mut x = layout.padding;
        sizes
            .iter()
            .map(|s| {
                let at = x;
                x += s + layout.gap;
                at
            })
            .collect::<Vec<_>>()
    };
    let xs = place(&mut widths, &mut node.bounds.w, layout.flow != Flow::Row);
    let ys = place(
        &mut heights,
        &mut node.bounds.h,
        layout.flow != Flow::Column,
    );
    let f = match layout.align {
        Align::Start => 0.,
        Align::Center => 0.5,
        Align::End => 1.,
    };
    for (i, n) in node.children.iter_mut().filter(|n| !n.hidden).enumerate() {
        let (x, y) = (i % cols, i / cols);
        n.bounds.x = xs[x] + (widths[x] - n.bounds.w) * f;
        n.bounds.y = ys[y] + (heights[y] - n.bounds.h) * f;
    }
}

impl Layer {
    pub fn reflow(&mut self) {
        for n in &mut self.children {
            n.reflow();
        }
        if let Some(layout) = self.layout {
            tracks(self, layout);
        } else if matches!(self.kind, Kind::Group) {
            // A group follows its members. Rebase without moving them in page space.
            if let Some(r) = self
                .children
                .iter()
                .map(|n| n.bounds.rotated(n.rotation))
                .reduce(Rect::union)
            {
                self.bounds = r.translated(self.bounds.origin());
                for n in &mut self.children {
                    n.bounds = n.bounds.translated(Point::ZERO - r.origin());
                }
            }
        }
    }

    pub fn resize(&mut self, new: Rect, scale_contents: bool) {
        let old = self.bounds;
        self.bounds = new.with_min_size();
        if old.size() == self.bounds.size() {
            return;
        }
        let scale = scale_contents || matches!(self.kind, Kind::Group);
        let sx = self.bounds.w / old.w;
        let sy = self.bounds.h / old.h;
        let k = sx.min(sy);
        if let Some(layout) = &mut self.layout {
            if scale {
                layout.gap *= k;
                layout.padding *= k;
            } else {
                layout.hug = false;
            }
        }
        if scale {
            self.radius *= k;
            if let Some(stroke) = &mut self.stroke {
                stroke.width = (stroke.width * k).max(0.01);
            }
            if let Some(shadow) = &mut self.shadow {
                shadow.offset = shadow.offset * k;
                shadow.blur = (shadow.blur * k).min(1000.);
            }
            if let Kind::Text(t) = &mut self.kind {
                t.size = (t.size * k).clamp(1., 4096.);
                t.tracking *= k;
            }
        }
        for child in &mut self.children {
            let b = child.bounds;
            let (x, w) = if scale {
                (b.x * sx, b.w * sx)
            } else {
                child.horizontal.apply(b.x, b.w, old.w, self.bounds.w)
            };
            let (y, h) = if scale {
                (b.y * sy, b.h * sy)
            } else {
                child.vertical.apply(b.y, b.h, old.h, self.bounds.h)
            };
            child.resize(Rect::new(x, y, w, h), scale);
        }
    }
}
