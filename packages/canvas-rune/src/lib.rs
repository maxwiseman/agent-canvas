//! Canvas artwork and bitmap exports share this renderer. Selection marks, the
//! dot grid and frame captions live in the viewport and never enter the artwork.
use canvas_core::Product;
use canvas_core::{Align, Contour, Document, Id, Kind, Layer, Point, Rect, Typography};
use rune::ElementShader;
use rune::{
    Color, El, Family, FillRule, LineCap, Path, Pixels, Shape, ShapeGradient, TextStyle, canvas,
    el, text,
};
use std::collections::HashMap;
use std::sync::OnceLock;

pub type Images = HashMap<Id, Pixels>;

pub fn font(t: &Typography, z: f32) -> TextStyle {
    let family = match t.family.as_str() {
        "Inter" => Family::Named("Inter"),
        "System" => Family::Sans,
        _ => rune::text::installed_families()
            .iter()
            .find(|f| f.name() == t.family)
            .map_or(Family::Sans, |f| Family::Named(f.name())),
    };
    let size = (t.size * z).clamp(0.1, 8192.);
    let mut style = TextStyle::new(size, t.weight as f32)
        .family(family)
        .optical_size(t.size)
        .lh(size * t.line_height)
        .tracking(t.tracking * z);
    style.italic = t.italic;
    style
}

pub fn alignment(a: Align) -> rune::Align {
    match a {
        Align::Start => rune::Align::Start,
        Align::Center => rune::Align::Center,
        Align::End => rune::Align::End,
    }
}

pub fn path(contours: &[Contour], rect: Rect) -> Path {
    let mut path = Path::new();
    let pt = |p: Point| p.placed_in(rect).array();
    for c in contours {
        if let Some(first) = c.vertices.first() {
            path = path.move_to(pt(first.at));
        }
        for (a, b) in c.segments() {
            if a.straight_to(b) {
                path = path.line_to(pt(b.at));
            } else {
                path = path.cubic_to(pt(a.outgoing), pt(b.incoming), pt(b.at));
            }
        }
        if c.closed {
            path = path.close();
        }
    }
    path
}

fn vector(doc: &Document, n: &Layer, b: Rect, z: f32) -> El {
    let p = match &n.kind {
        Kind::Vector { paths } => path(paths, b),
        _ => path(&n.contours(), b),
    };
    let mut shape = Shape::new();
    if let Some(fill) = n.fill {
        let color = rgb(doc.rgb(fill));
        if let Some(g) = n.gradient {
            let stops = [(0., color), (1., rgb(doc.rgb(g.end)))];
            let center = [b.w * 0.5, b.h * 0.5];
            let gradient = if g.radial {
                ShapeGradient::radial(center, center, stops)
            } else {
                ShapeGradient::linear_angle(g.angle.to_radians(), stops)
            };
            shape = shape.fill_path_gradient_with(&p, FillRule::EvenOdd, gradient);
        } else {
            shape = shape.fill_path_with(&p, FillRule::EvenOdd, color);
        }
    }
    if let Some(s) = n.stroke {
        shape = shape.stroke_path(&p, s.width * z, LineCap::Round, rgb(doc.rgb(s.ink)));
    }
    canvas(shape)
}

pub struct Painter<'a> {
    pub doc: &'a Document,
    pub images: &'a Images,
    pub zoom: f32,
    pub editing: Option<Id>,
    pub artboard_shadows: bool,
    pub flat: bool,
    pub folds: bool,
}

impl Painter<'_> {
    pub fn layer(&self, n: &Layer, origin: Point, root: bool) -> El {
        if matches!(n.kind, Kind::Instance { .. })
            && let Some(resolved) = self.doc.resolved_instance(n)
        {
            return self.layer(&resolved, origin, root);
        }
        let z = self.zoom;
        let r = n.bounds.scaled(z).translated(origin);
        let b = Rect::new(0., 0., r.w, r.h);
        let radius = n.corner() * z;
        let garment = n.product.filter(|p| p.garment());
        let mut node = match &n.kind {
            _ if garment.is_some() => el(),
            Kind::Text(t) => {
                let color = n.fill.map_or(Color::TRANSPARENT, |i| rgb(self.doc.rgb(i)));
                let body = text(t.text.clone())
                    .font(font(t, z))
                    .color(color)
                    .align(alignment(t.align))
                    .wrap()
                    .w(r.w);
                el().clip_rounded(0.).child(body)
            }
            Kind::Image { .. } => {
                if let Some(pixels) = self.images.get(&n.id) {
                    el().pixels(pixels).radius(radius)
                } else {
                    el()
                }
            }
            Kind::Ellipse | Kind::Vector { .. } | Kind::Polygon { .. } | Kind::Line { .. } => {
                vector(self.doc, n, b, z)
            }
            _ if n.gradient.is_some() => vector(self.doc, n, b, z),
            _ => {
                let mut node = el().radius(radius);
                if let Some(fill) = n.fill {
                    node = node.fill(rgb(self.doc.rgb(fill)));
                }
                if let Some(stroke) = n.stroke {
                    node = node.border(stroke.width * z, rgb(self.doc.rgb(stroke.ink)));
                }
                node
            }
        }
        .key(format!("layer-{}", n.id))
        .absolute(r.x, r.y)
        .size(r.w, r.h)
        .label(n.name.clone())
        .instant_changes();
        if n.clip {
            node = node.clip_rounded(radius);
        }
        if n.opacity < 1. {
            node = node.layer_opacity(n.opacity);
        }
        if n.rotation != 0. {
            node = node.rotate(n.rotation.to_radians());
        }
        if let Some(shadow) = n.shadow {
            node = node.box_shadow(rune::Shadow {
                x: shadow.offset.x * z,
                y: shadow.offset.y * z,
                blur: shadow.blur * z,
                color: rgb(self.doc.rgb(shadow.ink)).alpha(shadow.opacity),
                ..Default::default()
            });
        } else if self.artboard_shadows
            && garment.is_none()
            && root
            && n.kind.frame()
            && n.fill.is_some()
        {
            node = node.shadow(2., 7., Color::BLACK.alpha(0.115)).shadow(
                0.,
                1.,
                Color::BLACK.alpha(0.13),
            );
        }
        for c in &n.children {
            if !c.hidden && Some(c.id) != self.editing {
                node = node.child(self.layer(c, Point::ZERO, false));
            }
        }
        if let Some(product) = garment
            && !self.flat
        {
            return preview(
                node,
                product,
                n.fill.map_or(0xFFFFFF, |ink| self.doc.rgb(ink)),
                self.folds,
            );
        }
        node
    }
}

pub fn rgb(v: u32) -> Color {
    fn linear(x: u32) -> f32 {
        let c = (x & 255) as f32 / 255.;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    Color {
        r: linear(v >> 16),
        g: linear(v >> 8),
        b: linear(v),
        a: 1.,
    }
}

fn fabric(hoodie: bool) -> &'static OnceLock<Pixels> {
    static TEE: OnceLock<Pixels> = OnceLock::new();
    static HOODIE: OnceLock<Pixels> = OnceLock::new();
    if hoodie { &HOODIE } else { &TEE }
}

fn preview(art: El, product: Product, color: u32, folds: bool) -> El {
    let hoodie = product == Product::Hoodie;
    let asset = fabric(hoodie);
    #[cfg(not(target_arch = "wasm32"))]
    let texture = asset.get_or_init(|| {
        let png = if hoodie {
            include_bytes!("../../../apps/web/public/materials/hoodie.png").as_slice()
        } else {
            include_bytes!("../../../apps/web/public/materials/tee.png").as_slice()
        };
        let image = image::load_from_memory(png)
            .expect("bundled garment texture")
            .into_rgba8();
        Pixels::from_rgba(image.width(), image.height(), image.into_raw())
    });
    #[cfg(target_arch = "wasm32")]
    let Some(texture) = asset.get() else {
        return art;
    };
    let color = rgb(color).premul_srgb(1.);
    let shader = ElementShader::new(include_str!("fabric.wgsl"))
        .texture(texture)
        .uniform_vec4([color[0], color[1], color[2], if folds { 1. } else { 0. }]);
    art.shader(shader)
}

#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
mod embedded;

#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
mod surface;
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
use crate as paint;
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
use embedded::{fields, state};

#[cfg(target_os = "ios")]
pub use embedded::ios;
