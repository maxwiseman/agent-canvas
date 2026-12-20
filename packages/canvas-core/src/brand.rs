//! Brand setup leaves editable source artwork, even if the guide generation
//! is interrupted. Clients decide where to save and when to run the first note.
use crate::{Document, Kind, Layer, Note, Rect, Swatch, parse_rgb};
use serde::Deserialize;
use std::sync::Arc;

pub const SETUP: &str = "Brand assets · Guide setup";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub name: String,
    pub data_uri: Arc<str>,
    #[serde(default)]
    pub pdf: Option<Arc<str>>,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub logo: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Color {
    pub name: String,
    pub hex: String,
}

fn short(value: &str, default: &str) -> String {
    let v = value.trim();
    let v = if v.is_empty() { default } else { v };
    v.chars().take(36).collect()
}

pub fn project(name: &str, assets: Vec<Asset>, brief: &str) -> Result<Document, String> {
    let mut layers = Vec::with_capacity(assets.len());
    for asset in assets {
        if asset.width == 0
            || asset.height == 0
            || u64::from(asset.width) * u64::from(asset.height) > 64_000_000
        {
            return Err("Choose an image of up to 64 megapixels.".into());
        }
        let image = Layer::new(
            Kind::Image {
                data_uri: asset.data_uri,
                pdf: asset.pdf,
            },
            Rect::new(0., 0., asset.width as f32, asset.height as f32),
        )
        .named(asset.name);
        layers.push((image, asset.logo));
    }
    from_layers(name, layers, brief)
}

pub fn from_layers(
    name: &str,
    assets: Vec<(Layer, bool)>,
    brief: &str,
) -> Result<Document, String> {
    fn assign(doc: &mut Document, layer: &mut Layer) {
        layer.id = doc.reserve_id();
        for child in &mut layer.children {
            assign(doc, child)
        }
    }
    let name = name.trim();
    if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return Err("Choose a short project name.".into());
    }
    if assets.is_empty() || assets.len() > 8 {
        return Err("Choose one to eight brand assets.".into());
    }
    if brief.chars().count() > 6000 {
        return Err("Keep the brand brief under 6,000 characters.".into());
    }
    let mut doc = Document::new(name);
    doc.pages[0].name = "Brand assets".into();
    let columns = if assets.len() <= 4 { 2 } else { 3 };
    for (i, (mut image, logo)) in assets.into_iter().enumerate() {
        let scale = 448. / image.bounds.w.max(image.bounds.h);
        let (w, h) = (
            (image.bounds.w * scale).max(1.),
            (image.bounds.h * scale).max(1.),
        );
        let bounds = Rect::new(
            (i % columns) as f32 * 512. + (448. - w) / 2.,
            (i / columns) as f32 * 512. + (448. - h) / 2.,
            w,
            h,
        );
        if logo && matches!(image.kind, Kind::Image { pdf: Some(_), .. }) {
            return Err("Use an image or vector as a logo. PDFs are reference documents.".into());
        }
        let label = short(&image.name, "Reference");
        image.name = label.clone();
        image.resize(bounds, true);
        assign(&mut doc, &mut image);
        if logo {
            image.bounds = Rect::new(0., 0., w, h);
            let family = short(name, "Logo");
            let mut variant = label.clone();
            let mut n = 2;
            while doc
                .logos
                .iter()
                .flat_map(|l| &l.variants)
                .any(|v| v.name.eq_ignore_ascii_case(&variant))
            {
                variant = format!("{label} {n}");
                n += 1;
            }
            let mut source =
                Layer::new(Kind::Component, bounds).named(format!("{family} / {variant}"));
            source.id = doc.reserve_id();
            let source_id = source.id;
            source.children.push(image);
            doc.pages[0].children.push(source);
            doc.register_logo(source_id, &family, &variant)?;
        } else {
            doc.pages[0].children.push(image);
        }
    }
    let mut page = Layer::page("Designs");
    page.id = doc.reserve_id();
    doc.pages.push(page);
    let id = doc.add_agent("Pip".into(), false, 8);
    let mut text = format!("Create a design guide for {name} from the imported brand assets.");
    if !brief.trim().is_empty() {
        text.push_str("\n\n");
        text.push_str(brief.trim());
    }
    let layer = Some(doc.pages[0].id);
    doc.agent_mut(id)?.notes.push(Note {
        text,
        layer,
        context: SETUP.into(),
        feedback: false,
        pin: None,
        answer: None,
        trace: vec![],
        pause: None,
    });
    doc.validate()?;
    Ok(doc)
}

pub fn add_colors(doc: &mut Document, colors: Vec<Color>) -> Result<(), String> {
    if colors.len() > 12 {
        return Err("Add up to twelve swatches at a time.".into());
    }
    for color in colors {
        let name = color.name.trim();
        let rgb = parse_rgb(&color.hex).ok_or("Use six hexadecimal digits for each color.")?;
        if name.is_empty() || name.len() > 128 {
            return Err("Give the swatch a short name.".into());
        }
        if doc
            .swatches
            .iter()
            .any(|s| s.rgb == rgb || s.name.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let id = doc.reserve_id();
        doc.swatches.push(Swatch {
            id,
            name: name.to_owned(),
            rgb,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_logo_variants_and_references_before_a_guide_exists() {
        let logo = Asset {
            name: "Mark".into(),
            data_uri: "data:image/png;base64,AAAA".into(),
            pdf: None,
            width: 640,
            height: 320,
            logo: true,
        };
        let mut art = logo.clone();
        art.logo = false;
        let mut doc = project(
            "Jade",
            vec![logo.clone(), logo, art],
            "Architectural, cool colors.",
        )
        .unwrap();
        let page = &doc.pages[0];
        assert_eq!(page.children.len(), 3);
        assert_eq!(page.children[0].bounds.w, page.children[0].bounds.h * 2.);
        assert_eq!(doc.logos[0].variants.len(), 2);
        assert_eq!(doc.logos[0].variants[1].name, "Mark 2");
        assert_eq!(doc.agents[0].notes[0].layer, Some(page.id));
        assert!(doc.design_md.is_empty());
        assert!(matches!(page.children[2].kind, Kind::Image { .. }));
        add_colors(
            &mut doc,
            vec![
                Color {
                    name: "Sky".into(),
                    hex: "#4488EE".into(),
                },
                Color {
                    name: "Sky Blue".into(),
                    hex: "#4488EE".into(),
                },
            ],
        )
        .unwrap();
        assert_eq!(doc.swatches.len(), 1);
        assert_eq!(Document::from_bytes(&doc.to_bytes().unwrap()).unwrap(), doc);
    }
}
