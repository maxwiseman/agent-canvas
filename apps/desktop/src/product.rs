use crate::state::Studio;
use canvas_core::{Ink, Layer, Point, Product};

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
        self.edit("Add product", |s| {
            let id = s.add(s.page, product.start(layer))?;
            if let Some(first) = s.doc.get(id).and_then(|root| root.surfaces().next()) {
                s.select(first.id, false);
            }
            Ok(())
        });
        self.choose(crate::state::Tool::Select);
        self.fit(product.multiple());
    }
}

pub fn is_garment(n: &Layer) -> bool {
    n.product.is_some_and(Product::garment)
}
