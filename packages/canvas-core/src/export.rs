//! Export a page or selection in paint order, independent of zoom and screen chrome.
//! Clothing SVGs contain flat print artwork. Cloth belongs to the preview renderer.
use crate::{Align, Document, Kind, Layer, Point, Rect, Scene};
use std::fmt::Write;

#[derive(Clone, Debug)]
pub struct Artwork {
    pub name: String,
    pub layers: Vec<Layer>,
    pub size: Point,
}

impl Scene {
    pub fn artwork(&self) -> Result<Artwork, String> {
        fn collect(layer: &Layer, origin: Point, selected: &[u64], out: &mut Vec<Layer>) {
            for n in layer.children.iter().filter(|n| !n.hidden) {
                if selected.is_empty() || selected.contains(&n.id) {
                    let mut copy = n.clone();
                    copy.bounds = n.bounds.translated(origin);
                    out.push(copy);
                } else {
                    collect(n, origin + n.bounds.origin(), selected, out);
                }
            }
        }
        let mut layers = vec![];
        collect(self.page(), Point::ZERO, &self.selection, &mut layers);
        let bounds = layers
            .iter()
            .map(|n| {
                let stroke = n.stroke.map_or(0., |s| s.width * 0.5);
                if n.kind.frame() && n.clip {
                    n.bounds
                } else {
                    n.visual_bounds().outset(stroke)
                }
            })
            .reduce(Rect::union)
            .ok_or("Select a visible layer or a page with artwork.")?;
        let name = if layers.len() == 1 {
            layers[0].name.clone()
        } else {
            self.page().name.clone()
        };
        for layer in &mut layers {
            layer.bounds = layer.bounds.translated(Point::ZERO - bounds.origin());
        }
        Ok(Artwork {
            name,
            layers,
            size: bounds.size(),
        })
    }
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

impl Artwork {
    pub fn svg(&self, doc: &Document, scale: f32) -> String {
        let (w, h) = (self.size.x, self.size.y);
        let mut svg = Svg {
            doc,
            out: format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {w} {h}"><title>{}</title>"#,
                w * scale,
                h * scale,
                escape(&self.name)
            ),
            serial: 0,
        };
        for layer in &self.layers {
            svg.draw(layer);
        }
        svg.out.push_str("</svg>\n");
        svg.out
    }
}

struct Svg<'a> {
    doc: &'a Document,
    out: String,
    serial: u64,
}

impl Svg<'_> {
    fn draw(&mut self, n: &Layer) {
        if n.hidden {
            return;
        }
        if let Some(resolved) = self.doc.resolved_instance(n) {
            self.draw(&resolved);
            return;
        }
        self.serial += 1;
        let id = self.serial;
        let out = &mut self.out;
        let Rect { x, y, w, h } = n.bounds;
        let r = n.corner();
        let (cx, cy) = (w / 2., h / 2.);
        let cloth = n.product.is_some_and(|p| p.garment());
        let rgb = |ink| format!("#{:06X}", self.doc.rgb(ink));
        write!(out,r#"<g transform="translate({x} {y}) rotate({} {cx} {cy})" opacity="{}"><title>{}</title>"#,n.rotation,n.opacity,escape(&n.name)).unwrap();
        if let Some(shadow) = n.shadow {
            write!(out,r#"<defs><filter id="s{id}" x="-100%" y="-100%" width="300%" height="300%"><feDropShadow dx="{}" dy="{}" stdDeviation="{}" flood-color="{}" flood-opacity="{}"/></filter></defs><g filter="url(#s{id})">"#,shadow.offset.x,shadow.offset.y,shadow.blur*0.5,rgb(shadow.ink),shadow.opacity).unwrap();
        }
        if n.clip || matches!(n.kind, Kind::Text(_) | Kind::Image { .. }) {
            write!(out,r#"<defs><clipPath id="c{id}"><rect width="{w}" height="{h}" rx="{r}"/></clipPath></defs><g clip-path="url(#c{id})">"#).unwrap();
        }
        if !cloth {
            let mut fill = n.fill.map_or_else(|| "none".into(), rgb);
            if let Some(g) = n.gradient {
                let tag = if g.radial {
                    "radialGradient"
                } else {
                    "linearGradient"
                };
                let attrs = if g.radial {
                    String::new()
                } else {
                    let (s, c) = g.angle.to_radians().sin_cos();
                    let distance = (c.abs() * w + s.abs() * h) * 0.5;
                    format!(
                        r#"gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}""#,
                        cx - distance * c,
                        cy - distance * s,
                        cx + distance * c,
                        cy + distance * s
                    )
                };
                write!(out,r#"<defs><{tag} id="g{id}" {attrs}><stop stop-color="{fill}"/><stop offset="1" stop-color="{}"/></{tag}></defs>"#,rgb(g.end)).unwrap();
                fill = format!("url(#g{id})");
            }
            let mut attrs = format!(r#"fill="{fill}""#);
            if let Some(st) = n.stroke {
                write!(
                    attrs,
                    r#" stroke="{}" stroke-width="{}" stroke-linecap="round""#,
                    rgb(st.ink),
                    st.width
                )
                .unwrap();
            }
            match &n.kind {
                Kind::Image { data_uri, .. } => write!(
                    out,
                    r#"<image width="{w}" height="{h}" href="{}" preserveAspectRatio="none"/>"#,
                    escape(data_uri)
                )
                .unwrap(),
                Kind::Text(t) => {
                    let (x, align) = match t.align {
                        Align::Start => (0., "start"),
                        Align::Center => (cx, "middle"),
                        Align::End => (w, "end"),
                    };
                    let style = if t.italic { "italic" } else { "normal" };
                    write!(out,r#"<text {attrs} text-anchor="{align}" font-family="{}" font-size="{}" font-weight="{}" font-style="{style}" letter-spacing="{}" xml:space="preserve">"#,escape(&t.family),t.size,t.weight,t.tracking).unwrap();
                    for (i, line) in t.text.split('\n').enumerate() {
                        let y = t.size * ((i as f32 + 0.5) * t.line_height + 0.32);
                        write!(out, r#"<tspan x="{x}" y="{y}">{}</tspan>"#, escape(line)).unwrap();
                    }
                    out.push_str("</text>");
                }
                Kind::Ellipse => write!(
                    out,
                    r#"<ellipse cx="{cx}" cy="{cy}" rx="{cx}" ry="{cy}" {attrs}/>"#
                )
                .unwrap(),
                _ if n.kind.is_path() => {
                    write!(out, r#"<path {attrs} fill-rule="evenodd" d=""#).unwrap();
                    let pt = |p: Point| format!("{} {}", p.x * w, p.y * h);
                    for c in n.contours() {
                        write!(out, "M{}", pt(c.vertices[0].at)).unwrap();
                        for (a, b) in c.segments() {
                            if a.straight_to(b) {
                                write!(out, "L{}", pt(b.at)).unwrap();
                            } else {
                                write!(out, "C{} {} {}", pt(a.outgoing), pt(b.incoming), pt(b.at))
                                    .unwrap();
                            }
                        }
                        if c.closed {
                            out.push('Z');
                        }
                    }
                    out.push_str("\"/>");
                }
                _ => write!(out, r#"<rect width="{w}" height="{h}" rx="{r}" {attrs}/>"#).unwrap(),
            }
        }
        for child in &n.children {
            self.draw(child);
        }
        if n.clip || matches!(n.kind, Kind::Text(_) | Kind::Image { .. }) {
            self.out.push_str("</g>");
        }
        if n.shadow.is_some() {
            self.out.push_str("</g>");
        }
        self.out.push_str("</g>\n");
    }
}
/// Render a page or an isolated subtree, independent of the user's selection.
/// A crop is measured in design pixels from the top left of the full preview.
pub fn preview_svg(
    doc: &Document,
    root: crate::Id,
    edge: u32,
    crop: Option<Rect>,
) -> Result<String, String> {
    if !(32..=1536).contains(&edge) {
        return Err("Preview size must be 32 to 1536 pixels.".into());
    }
    let node = doc.get(root).ok_or("Unknown preview layer.")?;
    let mut art = if matches!(node.kind, Kind::Page) {
        Scene {
            doc: doc.clone(),
            page: root,
            selection: vec![],
        }
        .artwork()?
    } else {
        let mut layer = node.clone();
        layer.hidden = false;
        let bounds = layer
            .visual_bounds()
            .outset(layer.stroke.map_or(0., |s| s.width / 2.));
        layer.bounds = layer.bounds.translated(Point::ZERO - bounds.origin());
        Artwork {
            name: layer.name.clone(),
            layers: vec![layer],
            size: bounds.size(),
        }
    };
    if let Some(rect) = crop {
        if !(0.01..=1e7).contains(&rect.w)
            || !(0.01..=1e7).contains(&rect.h)
            || !rect.origin().len().is_finite()
            || rect.origin().len() > 1e7
        {
            return Err("Use a finite positive preview region.".into());
        }
        for layer in &mut art.layers {
            layer.bounds = layer.bounds.translated(Point::ZERO - rect.origin());
        }
        art.size = rect.size();
    }
    let scale = edge as f32 / art.size.x.max(art.size.y);
    if !scale.is_finite() || scale <= 0. {
        return Err("This selection has no visible area.".into());
    }
    Ok(art.svg(doc, scale))
}
