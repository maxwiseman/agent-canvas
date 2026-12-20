//! Render the original macOS app icon at each requested pixel density.
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Supply an iconset directory.")?,
    );
    std::fs::create_dir_all(&dir)?;
    let tree = usvg::Tree::from_str(include_str!("../macos/Icon.svg"), &usvg::Options::default())?;
    for size in [16, 32, 128, 256, 512] {
        for (factor, suffix) in [(1, ""), (2, "@2x")] {
            let width = size * factor;
            let mut pixmap = Pixmap::new(width, width).unwrap();
            let scale = width as f32 / 1024.;
            resvg::render(
                &tree,
                Transform::from_scale(scale, scale),
                &mut pixmap.as_mut(),
            );
            let name = format!("icon_{size}x{size}{suffix}.png");
            let mut rgba = Vec::with_capacity(width as usize * width as usize * 4);
            for pixel in pixmap.pixels() {
                let c = pixel.demultiply();
                rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
            }
            image::save_buffer(dir.join(name), &rgba, width, width, image::ColorType::Rgba8)?;
        }
    }
    Ok(())
}
