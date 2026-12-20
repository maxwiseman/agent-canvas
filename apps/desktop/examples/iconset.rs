//! Compile the app mark at each platform's required pixel densities.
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
    let source = include_str!("../macos/Icon.svg");
    if std::env::args_os().nth(2).as_deref() == Some(std::ffi::OsStr::new("--ios")) {
        // iOS applies its own mask. Render a full-bleed opaque background.
        let svg = source.replace(
            "  </defs>",
            "  </defs><rect width=\"1024\" height=\"1024\" fill=\"url(#plate)\"/>",
        );
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())?;
        let mut pixels = Pixmap::new(1024, 1024).unwrap();
        resvg::render(&tree, Transform::identity(), &mut pixels.as_mut());
        let rgb: Vec<u8> = pixels
            .pixels()
            .iter()
            .flat_map(|p| [p.red(), p.green(), p.blue()])
            .collect();
        image::save_buffer(
            dir.join("AppIcon.png"),
            &rgb,
            1024,
            1024,
            image::ColorType::Rgb8,
        )?;
        return Ok(());
    }
    let tree = usvg::Tree::from_str(source, &usvg::Options::default())?;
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
