//! Small, offscreen project and model previews. No window or account access.
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

/// The project card shares this color, so the artwork has no visible slab.
pub const MATTE: u32 = 0xE8E9ED;

pub fn png(svg: &str) -> Result<Vec<u8>, String> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    });
    let mut options = usvg::Options {
        fontdb: fonts.clone(),
        font_family: "Helvetica Neue".into(),
        ..Default::default()
    };
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_str(svg, &options).map_err(|_| "Could not draw the preview.")?;
    let size = tree.size().to_int_size();
    if size.width() > 1536 || size.height() > 1536 {
        return Err("Preview is too large.".into());
    }
    let mut pixels =
        tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("No space for preview.")?;
    let [_, r, g, b] = MATTE.to_be_bytes();
    pixels.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixels.as_mut(),
    );
    pixels
        .encode_png()
        .map_err(|_| "Could not encode the preview.".into())
}
