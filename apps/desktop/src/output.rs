//! A separate offscreen view keeps handles, editor overlays and mock lighting out
//! of print files. Raster export uses the same layers and fonts as the editor.
use crate::{
    files::Format,
    paint::{Images, Painter},
};
use canvas_core::{Document, Point, export::Artwork};
use image::{
    ExtendedColorType as PixelType, ImageEncoder,
    codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder},
};
use rune::{App, AppSpec, Cx, El, el, tooling::HeadlessStepperConfig};
use std::io::Write;

pub struct Output {
    pub doc: Document,
    pub artwork: Artwork,
    pub images: Images,
    pub scale: f32,
    pub flat: bool,
    pub folds: bool,
}

fn render(s: &Output, _: &mut Cx<Output>) -> El {
    let painter = Painter {
        doc: &s.doc,
        images: &s.images,
        zoom: s.scale,
        editing: None,
        artboard_shadows: false,
        flat: s.flat,
        folds: s.folds,
    };
    let mut root = el().w_full().h_full().instant_changes();
    for n in &s.artwork.layers {
        root = root.child(painter.layer(n, Point::ZERO, true));
    }
    root
}

impl Output {
    pub fn encode(self, format: Format) -> Result<Vec<u8>, String> {
        if !self.scale.is_finite() || self.scale <= 0. {
            return Err("Choose a positive output scale.".into());
        }
        if format == Format::Svg {
            return Ok(self.artwork.svg(&self.doc, self.scale).into_bytes());
        }
        if format == Format::Pdf
            && let [root] = self.artwork.layers.as_slice()
            && root.collection.is_some()
        {
            let mut pages = vec![];
            for frame in root.playback() {
                let mut f = frame.clone();
                f.bounds.x = 0.;
                f.bounds.y = 0.;
                let size = f.bounds.size();
                let page = Output {
                    doc: self.doc.clone(),
                    images: self.images.clone(),
                    artwork: Artwork {
                        name: f.name.clone(),
                        size,
                        layers: vec![f],
                    },
                    scale: self.scale,
                    flat: self.flat,
                    folds: self.folds,
                };
                let jpg = page.encode(Format::Jpeg)?;
                let (w, h) = image::ImageReader::with_format(
                    std::io::Cursor::new(&jpg),
                    image::ImageFormat::Jpeg,
                )
                .into_dimensions()
                .map_err(|e| e.to_string())?;
                pages.push((jpg, w, h, size));
            }
            if pages.is_empty() {
                return Err("Include at least one page.".into());
            }
            return Ok(print_pdf(pages));
        }
        let size = self.artwork.size;
        let pixels = size * self.scale;
        let (w, h) = (pixels.x.ceil(), pixels.y.ceil());
        if !(1.0..=8192.).contains(&w) || !(1.0..=8192.).contains(&h) || w * h > 32_000_000. {
            return Err("Export up to 32 megapixels and 8192 px per side. Select one product or reduce the scale.".into());
        }
        let mut spec = AppSpec::new("Artwork", (w, h), || unreachable!(), render);
        spec.families = crate::FAMILIES;
        let app = App::new(spec).init(move || self);
        let mut renderer = app.headless_stepper(
            HeadlessStepperConfig::default()
                .size(w, h)
                .transparent(true),
        )?;
        renderer.step_frames(2)?;
        let frame = renderer.read_rgba_buffer()?;
        drop(renderer);
        let (w, h) = frame.size();
        let mut output = vec![];
        match format {
            Format::Svg => unreachable!(),
            Format::Png => {
                PngEncoder::new(&mut output).write_image(&frame.bytes, w, h, PixelType::Rgba8)
            }
            Format::Webp => WebPEncoder::new_lossless(&mut output).write_image(
                &frame.bytes,
                w,
                h,
                PixelType::Rgba8,
            ),
            Format::Jpeg | Format::Pdf => {
                // JPEG and the PDF print surface both composite against white.
                let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
                for pixel in frame.bytes.as_chunks::<4>().0 {
                    let a = pixel[3] as u32;
                    for &channel in &pixel[..3] {
                        rgb.push(((channel as u32 * a + 255 * (255 - a) + 127) / 255) as u8);
                    }
                }
                JpegEncoder::new_with_quality(&mut output, 96).encode(&rgb, w, h, PixelType::Rgb8)
            }
        }
        .map_err(|e| e.to_string())?;
        if format == Format::Pdf {
            return Ok(print_pdf(vec![(output, w, h, size)]));
        }
        Ok(output)
    }
}

/// One image per page, with 96 design units to the inch. Increasing the export
/// scale raises print resolution while preserving the physical page dimensions.
fn print_pdf(pages: Vec<(Vec<u8>, u32, u32, Point)>) -> Vec<u8> {
    let mut bytes = b"%PDF-1.4\n%\xC2\xA5\xC2\xB1\n".to_vec();
    let mut offsets = vec![];
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect::<Vec<_>>()
        .join(" ");
    for body in [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len()),
    ] {
        offsets.push(bytes.len());
        writeln!(bytes, "{} 0 obj\n{body}\nendobj", offsets.len()).unwrap();
    }
    for (jpeg, w, h, size) in pages {
        let (pw, ph) = (size.x * 0.75, size.y * 0.75);
        let image = offsets.len() + 3;
        let stream = image - 1;
        let content = format!("q {pw} 0 0 {ph} 0 0 cm /Render Do Q\n");
        for body in [
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /XObject << /Render {image} 0 R >> >> /Contents {stream} 0 R >>"
            ),
            format!(
                "<< /Length {} >>\nstream\n{content}endstream",
                content.len()
            ),
        ] {
            offsets.push(bytes.len());
            writeln!(bytes, "{} 0 obj\n{body}\nendobj", offsets.len()).unwrap();
        }
        offsets.push(bytes.len());
        writeln!(bytes,"{image} 0 obj\n<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream",jpeg.len()).unwrap();
        bytes.extend_from_slice(&jpeg);
        bytes.extend_from_slice(b"\nendstream\nendobj\n");
    }
    let count = offsets.len() + 1;
    let xref = bytes.len();
    writeln!(bytes, "xref\n0 {count}\n0000000000 65535 f ").unwrap();
    for offset in offsets {
        writeln!(bytes, "{offset:010} 00000 n ").unwrap();
    }
    writeln!(
        bytes,
        "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )
    .unwrap();
    bytes
}
/// 'agent-canvas --render (demo|input.canvas) out.png [--page id] [--layer id] [--flat] [--scale 2]'.
/// The command shares the selection renderer and the document validator with the app.
pub fn run(args: &[String]) -> Result<(), String> {
    use crate::{Studio, files};
    use std::path::Path;
    let [input, dest, flags @ ..] = args else {
        return Err("Use --render <demo|project.canvas> <output.png> [--page ID] [--layer ID] [--flat] [--scale N]".into());
    };
    let path = Path::new(dest);
    let ext = path.extension().and_then(|v| v.to_str()).unwrap_or("");
    let format = Format::ALL
        .into_iter()
        .find(|f| f.extension().eq_ignore_ascii_case(ext) || f.name().eq_ignore_ascii_case(ext))
        .ok_or("Choose a PNG, JPEG, WebP, SVG or PDF file.")?;
    if path.exists() {
        return Err("Choose an unused output filename.".into());
    }
    let mut s = if input == "demo" {
        Studio::default()
    } else {
        Studio::new(Document::from_bytes(&files::read_file(Path::new(input))?)?)
    };
    s.refresh_images();
    if let Some(e) = s.error.take() {
        return Err(e);
    }
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--flat" => s.flat = true,
            "--scale" => {
                s.export_scale = flags
                    .next()
                    .ok_or("Missing scale.")?
                    .parse()
                    .map_err(|_| "Invalid scale.")?
            }
            "--page" | "--layer" => {
                let id = flags
                    .next()
                    .ok_or("Missing layer or page id.")?
                    .parse()
                    .map_err(|_| "Expected a numeric id.")?;
                let page = s.doc().page_of(id).ok_or("Unknown id.")?.id;
                if flag == "--page" && page != id {
                    return Err("Expected a page.".into());
                }
                if s.scene().page != page || page == id {
                    s.switch_page(page);
                }
                if page != id {
                    s.editor.scene.select(id, true);
                }
            }
            _ => return Err(format!("Unknown flag {flag}.")),
        }
    }
    let bytes = s.output()?.encode(format)?;
    files::write_file(path, &bytes)
}
