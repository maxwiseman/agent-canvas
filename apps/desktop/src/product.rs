use crate::{state::Studio, theme::rgb};
use canvas_core::{Ink, Layer, Point, Product};
use rune::{El, ElementShader, Pixels};
use std::sync::OnceLock;

fn garment(product: Product) -> &'static Pixels {
    static TEE: OnceLock<Pixels> = OnceLock::new();
    static HOODIE: OnceLock<Pixels> = OnceLock::new();
    let (asset, png) = if product == Product::Hoodie {
        (
            &HOODIE,
            include_bytes!("../../web/public/materials/hoodie.png").as_slice(),
        )
    } else {
        (
            &TEE,
            include_bytes!("../../web/public/materials/tee.png").as_slice(),
        )
    };
    asset.get_or_init(|| {
        let image = image::load_from_memory(png)
            .expect("bundled garment texture")
            .into_rgba8();
        Pixels::from_rgba(image.width(), image.height(), image.into_raw())
    })
}

pub fn preview(art: El, product: Product, color: u32, folds: bool) -> El {
    let texture = garment(product);
    let color = rgb(color).premul_srgb(1.);
    let shader = ElementShader::new(include_str!("fabric.wgsl"))
        .texture(texture)
        .uniform_vec4([color[0], color[1], color[2], if folds { 1. } else { 0. }]);
    art.shader(shader)
}

impl Studio {
    pub fn add_product(&mut self, product: Product) {
        let (w, h) = product.dimensions();
        let origin = if let Some(b) = self.page().content_bounds() {
            Point::new(b.right() + 96., b.y)
        } else {
            self.camera(self.stage.size()).center - Point::new(w as f32, h as f32) * 0.5
        };
        let mut layer = product.frame(origin.round());
        if let Some(s) = self
            .doc()
            .swatches
            .iter()
            .max_by_key(|s| s.rgb.count_ones())
            && product.garment()
        {
            layer.fill = Some(Ink::Swatch(s.id));
        }
        self.edit("Add product", |s| s.add(s.page, layer).map(|_| ()));
        self.choose(crate::state::Tool::Select);
        self.fit(false);
    }
}

pub fn is_garment(n: &Layer) -> bool {
    n.product.is_some_and(Product::garment)
}
