//! Convert plain SVG artwork into editable paths. Preserve effects, gradients and
//! masks together as a raster when our path model cannot represent them.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use canvas_core::{Contour, Ink, Kind, Layer, Point, Rect, Stroke, Vertex, fit_contours};
use image::{ExtendedColorType::Rgba8, ImageEncoder, codecs::png::PngEncoder};
use resvg::{
    tiny_skia::{self, PathSegment},
    usvg,
};

pub fn bitmap(data: &[u8], mime: &str, w: u32, h: u32) -> Layer {
    let uri = format!("data:image/{mime};base64,{}", STANDARD.encode(data));
    Layer::new(
        Kind::Image {
            data_uri: uri.into(),
            pdf: None,
        },
        Rect::new(0., 0., w as f32, h as f32),
    )
}

fn ink(p: &usvg::Paint) -> Option<Ink> {
    let usvg::Paint::Color(c) = p else {
        return None;
    };
    Some(Ink::Rgb(u32::from_be_bytes([0, c.red, c.green, c.blue])))
}

fn vector(p: &usvg::Path) -> Option<Layer> {
    let transform = p.abs_transform();
    let pt = |mut q: tiny_skia::Point| {
        transform.map_point(&mut q);
        Point::new(q.x, q.y)
    };
    let (sx, sy) = transform.get_scale();
    let mut opacity = None;
    let fill = if let Some(f) = p.fill() {
        opacity = Some(f.opacity().get());
        Some(ink(f.paint())?)
    } else {
        None
    };
    let stroke = if let Some(st) = p.stroke() {
        if st.dasharray().is_some()
            || (sx - sy).abs() > 0.01
            || opacity.is_some_and(|a| a != st.opacity().get())
        {
            return None;
        }
        opacity = Some(st.opacity().get());
        Some(Stroke {
            ink: ink(st.paint())?,
            width: st.width().get() * sx,
        })
    } else {
        None
    };
    let mut paths = Vec::<Contour>::new();
    for seg in p.data().segments() {
        match seg {
            PathSegment::MoveTo(a) => paths.push(Contour::polygon([pt(a)], false)),
            PathSegment::LineTo(a) => paths.last_mut()?.vertices.push(Vertex::corner(pt(a))),
            PathSegment::QuadTo(q, b) => {
                let vertices = &mut paths.last_mut()?.vertices;
                let a = vertices.last_mut()?;
                let (mid, end) = (pt(q), pt(b));
                a.outgoing = a.at + (mid - a.at) * (2. / 3.);
                vertices.push(Vertex {
                    incoming: end + (mid - end) * (2. / 3.),
                    ..Vertex::corner(end)
                });
            }
            PathSegment::CubicTo(a, b, c) => {
                let vertices = &mut paths.last_mut()?.vertices;
                vertices.last_mut()?.outgoing = pt(a);
                vertices.push(Vertex {
                    incoming: pt(b),
                    ..Vertex::corner(pt(c))
                });
            }
            PathSegment::Close => {
                let path = paths.last_mut()?;
                path.closed = true;
                let v = &mut path.vertices;
                if v.len() > 2 && v.first()?.at == v.last()?.at {
                    v[0].incoming = v.pop()?.incoming;
                }
            }
        }
    }
    paths.retain(|path| path.vertices.len() > 1);
    if paths.is_empty() {
        return None;
    }
    let bounds = fit_contours(&mut paths);
    let mut layer = Layer::new(
        Kind::Vector {
            paths: paths.into(),
        },
        bounds,
    );
    if !p.id().trim().is_empty() {
        layer.name = p.id().to_string();
    }
    layer.fill = fill;
    layer.stroke = stroke;
    layer.opacity = opacity.unwrap_or(1.);
    Some(layer)
}

fn collect(group: &usvg::Group, layers: &mut Vec<Layer>) -> Option<()> {
    if group.clip_path().is_some()
        || group.mask().is_some()
        || !group.filters().is_empty()
        || group.opacity().get() < 1.
        || group.blend_mode() != usvg::BlendMode::Normal
    {
        return None;
    }
    for n in group.children() {
        match n {
            usvg::Node::Group(g) => collect(g, layers)?,
            usvg::Node::Path(p) if p.is_visible() => layers.push(vector(p)?),
            usvg::Node::Path(_) => {}
            usvg::Node::Text(t) => collect(t.flattened(), layers)?,
            usvg::Node::Image(_) => return None,
        }
    }
    Some(())
}

pub fn svg(data: &[u8]) -> Result<Layer, String> {
    let source = std::str::from_utf8(data).map_err(|_| "Use an uncompressed UTF-8 SVG.")?;
    let mut opt = usvg::Options::default();
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    if source.contains("<text") {
        opt.fontdb_mut().load_system_fonts();
        opt.fontdb_mut().set_sans_serif_family("Helvetica Neue");
    }
    let tree = usvg::Tree::from_str(source, &opt).map_err(|e| e.to_string())?;
    let mut layers = vec![];
    let size = tree.size();
    let bounds = Rect::new(0., 0., size.width(), size.height());
    if tree.root().children().is_empty() {
        return Err("This SVG has no visible artwork.".into());
    }
    if collect(tree.root(), &mut layers).is_some() && !layers.is_empty() {
        if layers.len() == 1 {
            return Ok(layers.remove(0));
        }
        let mut group = Layer::new(Kind::Group, bounds);
        group.children = layers;
        return Ok(group);
    }
    let scale = (4096. / bounds.w.max(bounds.h)).min(2.);
    let w = (bounds.w * scale).ceil() as u32;
    let h = (bounds.h * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("Invalid SVG dimensions.")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for pixel in pixmap.pixels() {
        let c = pixel.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    let mut data = vec![];
    PngEncoder::new(&mut data)
        .write_image(&rgba, w, h, Rgba8)
        .map_err(|e| e.to_string())?;
    let mut image = bitmap(&data, "png", w, h);
    image.bounds = bounds;
    Ok(image)
}
