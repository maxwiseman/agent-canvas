use rune::{Color, El, SystemMaterial, col};

pub const TITLEBAR: f32 = 47.;
pub const INSET: f32 = 7.;
pub const HAIRLINE: f32 = 1.;
pub const EDGE: f32 = INSET + HAIRLINE;

/// One AppKit material under the tabs and all three exposed edges. On opaque
/// windows and in snapshots the fallback paint takes the material's place.
pub fn shell(header: El, content: El, fallback: Color, edge_color: Color, fullscreen: bool) -> El {
    let radius = if fullscreen {
        0.
    } else if cfg!(target_os = "macos") {
        16.
    } else {
        14.
    };
    let bottom = if fullscreen { 8. } else { radius - INSET + 1.5 };
    let corners = [8., 8., bottom, bottom];
    let inner = corners.map(|r| r - HAIRLINE);
    col()
        .key("window")
        .w_full()
        .h_full()
        .instant_changes()
        .radius(radius)
        .continuous_corners()
        .system_material(SystemMaterial::Sidebar)
        .fill(fallback)
        .child(header)
        .child(
            col().grow(1.).min_h(0.).px(INSET).pb(INSET).child(
                col()
                    .key("content-frame")
                    .grow(1.)
                    .min_h(0.)
                    .fill(edge_color)
                    .corners(corners)
                    .continuous_corners()
                    .padding(HAIRLINE)
                    .child(
                        col()
                            .key("content")
                            .grow(1.)
                            .min_h(0.)
                            .w_full()
                            .continuous_corners()
                            .clip_corners(inner)
                            .child(content),
                    ),
            ),
        )
}
