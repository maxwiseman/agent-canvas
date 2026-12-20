use crate::{Kind, Layer, Point, Rect};
use serde::{Deserialize, Serialize};

/// A surface describes the deliverable independently of the layers on it.
/// Apparel is a square UV canvas. A client can preview it on cloth or export
/// just the unwarped, transparent print artwork.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Product {
    Poster,
    Social,
    Story,
    Brochure,
    Website,
    Mobile,
    TShirt,
    Hoodie,
    Pass,
    Deck,
    Carousel,
    Pdf,
}

impl Product {
    pub const ALL: [Self; 11] = [
        Self::Deck,
        Self::Carousel,
        Self::Poster,
        Self::Social,
        Self::Story,
        Self::Website,
        Self::Mobile,
        Self::TShirt,
        Self::Hoodie,
        Self::Brochure,
        Self::Pass,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Deck => "Slide deck",
            Self::Carousel => "Carousel",
            Self::Pdf => "PDF",
            Self::Poster => "Poster",
            Self::Social => "Social post",
            Self::Story => "Story",
            Self::Brochure => "Brochure",
            Self::Website => "Website",
            Self::Mobile => "Mobile",
            Self::TShirt => "T-shirt",
            Self::Hoodie => "Hoodie",
            Self::Pass => "Pass",
        }
    }
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Deck => (1920, 1080),
            Self::Carousel => (1080, 1080),
            Self::Pdf => (816, 1056),
            Self::Poster => (1200, 1800),
            Self::Social => (1080, 1080),
            Self::Story => (1080, 1920),
            Self::Brochure => (1650, 1275),
            Self::Website => (1440, 1024),
            Self::Mobile => (393, 852),
            Self::TShirt | Self::Hoodie => (1200, 1200),
            Self::Pass => (900, 450),
        }
    }
    pub fn garment(self) -> bool {
        matches!(self, Self::TShirt | Self::Hoodie)
    }
    pub fn frame(self, origin: Point) -> Layer {
        let (w, h) = self.dimensions();
        let mut layer = Layer::new(
            Kind::Frame,
            Rect::new(origin.x, origin.y, w as f32, h as f32),
        )
        .named(self.name());
        layer.product = Some(self);
        layer
    }
}
