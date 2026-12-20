use crate::{
    fields::{self, ColorTarget, Field},
    icons as i,
    state::Studio,
    theme::*,
};
use canvas_core::{Ink, Scene};
use rune::{Color, El, Phase, ScrollSpec, TextStyle, Tx, col, el, row};
use std::f32::consts::FRAC_PI_2;

pub fn show(s: &Studio, t: Theme, width: f32, height: f32) -> Option<El> {
    if let Some(error) = &s.error {
        let dialog = card(t, "problem", 376., false)
            .child(title(t, "Something went wrong"))
            .child(t.caption(error).wrap().w_full())
            .child(
                actions()
                    .child(spacer())
                    .child(t.action("okay", "OK", true).on_press(Studio::dismiss)),
            );
        return Some(overlay(dialog));
    }
    if let Some(request) = s.confirm {
        let dialog = card(t, "save-changes", 424., false)
            .child(title(t, "Save your changes?"))
            .child(
                t.caption(format!(
                    "Changes to “{}” will be lost if you continue without saving.",
                    s.doc().name
                ))
                .wrap()
                .w_full(),
            )
            .child(
                actions()
                    .child(
                        t.action("discard", "Don’t Save", false)
                            .on_press(move |s: &mut Studio, tx: &mut Tx| s.fulfill(request, tx)),
                    )
                    .child(spacer())
                    .child(
                        t.action("cancel", "Cancel", false)
                            .on_press(Studio::dismiss),
                    )
                    .child(
                        t.action("save", "Save", true)
                            .on_press(|s: &mut Studio, tx: &mut Tx| s.save(false, tx)),
                    ),
            );
        return Some(overlay(dialog));
    }
    if s.cloud.visible {
        return Some(s.cloud_dialog(t, height));
    }
    if let Some(d) = &s.logo {
        return Some(crate::logos::editor(s, t, d));
    }
    if let Some(d) = &s.exception {
        return Some(crate::checks::exception(t, d));
    }
    if let Some(d) = &s.rule {
        return Some(crate::checks::editor(s, t, d));
    }
    if s.show_guide && s.editing(Field::DesignGuide) {
        let dialog = card(t, "design-guide", 552., true)
            .child(title(t, "Design guide"))
            .child(
                t.caption("Project instructions shared by your designers and trainers.")
                    .wrap(),
            )
            .child(
                col()
                    .w_full()
                    .h((height - 236.).clamp(180., 362.))
                    .padding(10.)
                    .radius(9.)
                    .fill(t.field)
                    .border(1., t.line)
                    .child(
                        col().grow(1.).w_full().scroll(ScrollSpec::default()).child(
                            fields::input(s, TextStyle::new(13., 445.).lh(20.), t.text)
                                .w_full()
                                .min_h(180.)
                                .placeholder("# Brand direction", t.faint)
                                .no_focus_ring(),
                        ),
                    ),
            )
            .child(
                actions()
                    .child(t.caption("DESIGN.md"))
                    .child(spacer())
                    .child(
                        t.action("cancel-guide", "Cancel", false)
                            .on_press(Studio::dismiss),
                    )
                    .child(t.action("save-guide", "Apply", true).on_press(
                        |s: &mut Studio, tx: &mut Tx| {
                            s.show_guide = false;
                            s.finish_field(true);
                            tx.blur();
                        },
                    )),
            );
        return Some(overlay(dialog));
    }
    if s.show_shortcuts {
        let mut table = col().w_full().gap(12.);
        for (name, shortcut) in [
            ("Move, frame, rectangle, ellipse", "V   F   R   O"),
            ("Line, arrow, section", "L   ⇧L   ⇧S"),
            ("Pen, pencil, text", "P   ⇧P   T"),
            ("Finish path, cancel", "Return   Esc"),
            ("Pan, pick color, comment", "Space + drag   I   C"),
            ("Zoom to fit, selection, actual size", "⇧1   ⇧2   ⌘0"),
            ("Toggle both panels", "⌘\\"),
            ("Find layer, rename", "⌘F   ⌘R"),
            ("Duplicate, duplicate by dragging", "⌘D   ⌥ + drag"),
            ("Group, ungroup", "⌘G   ⇧⌘G"),
            ("Auto layout, create component", "⇧A   ⌥⌘K"),
            ("Place image, export", "⇧⌘K   ⇧⌘E"),
            ("New agent, canvas tab", "⌘T   ⌘1"),
        ] {
            table = table.child(
                row()
                    .w_full()
                    .center_y()
                    .child(t.caption(name))
                    .child(spacer())
                    .child(label(shortcut, 12., 560., t.text)),
            );
        }
        return Some(overlay(
            card(t, "shortcuts", 412., true)
                .child(title(t, "Keyboard shortcuts"))
                .child(t.rule())
                .child(table)
                .child(
                    actions().child(spacer()).child(
                        t.action("close-shortcuts", "Done", true)
                            .on_press(Studio::dismiss),
                    ),
                ),
        ));
    }
    s.picker.map(|target| picker(s, t, target, width, height))
}

pub fn card(t: Theme, key: &str, w: f32, dismiss: bool) -> El {
    col()
        .key(key.to_owned())
        .w(w)
        .padding(20.)
        .gap(14.)
        .fill(t.panel)
        .border(1., t.edge)
        .radius(16.)
        .continuous_corners()
        .shadow(10., 40., Color::BLACK.alpha(0.22))
        .role("dialog")
        .modal(dismiss, Studio::dismiss)
}
pub fn actions() -> El {
    row().w_full().gap(8.).center_y().pt(4.)
}
pub fn overlay(dialog: El) -> El {
    el().key("backdrop")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .fill(Color::BLACK.alpha(0.2))
        .center()
        .child(dialog)
}
pub fn title(t: Theme, s: &str) -> El {
    label(s, 17., 620., t.text)
}

fn hsv(rgb: u32, fallback: f32) -> (f32, f32, f32) {
    let [r, g, b] = [16, 8, 0].map(|shift| ((rgb >> shift) & 255) as f32 / 255.);
    let v = r.max(g).max(b);
    let d = v - r.min(g).min(b);
    if d < 1e-6 {
        return (fallback, 0., v);
    }
    let h = if v == r {
        (g - b) / d
    } else if v == g {
        2. + (b - r) / d
    } else {
        4. + (r - g) / d
    };
    (h.rem_euclid(6.) * 60., d / v, v)
}
fn color(h: f32, s: f32, v: f32) -> u32 {
    let h = h.rem_euclid(360.) / 60.;
    let c = v * s;
    let x = c * (1. - (h.rem_euclid(2.) - 1.).abs());
    let [r, g, b] = match h as u8 {
        0 => [c, x, 0.],
        1 => [x, c, 0.],
        2 => [0., c, x],
        3 => [0., x, c],
        4 => [x, 0., c],
        _ => [c, 0., x],
    }
    .map(|channel| ((channel + v - c) * 255.).round() as u8);
    u32::from_be_bytes([0, r, g, b])
}
fn apply(scene: &mut Scene, target: ColorTarget, rgb: u32) {
    let ink = Ink::Rgb(rgb);
    match target {
        ColorTarget::Swatch(id) => {
            if let Some(c) = scene.doc.swatches.iter_mut().find(|c| c.id == id) {
                c.rgb = rgb;
            }
        }
        _ => scene.modify(|n| match target {
            ColorTarget::Fill if n.kind.can_fill() => n.fill = Some(ink),
            ColorTarget::Stroke => {
                if let Some(st) = &mut n.stroke {
                    st.ink = ink;
                }
            }
            ColorTarget::Gradient => {
                if let Some(g) = &mut n.gradient {
                    g.end = ink;
                }
            }
            ColorTarget::Shadow => {
                if let Some(e) = &mut n.shadow {
                    e.ink = ink;
                }
            }
            _ => {}
        }),
    }
}
fn plane(t: Theme, target: ColorTarget, is_hue: bool, w: f32, h: f32, x: f32, y: f32) -> El {
    el().key(if is_hue { "hue" } else { "saturation" })
        .size(w, h)
        .radius(7.)
        .continuous_corners()
        .border(1., t.hover)
        .on_drag(move |s: &mut Studio, d, tx| {
            if d.phase == Phase::Down {
                s.finish_field(true);
                s.freeze();
                s.editor.begin("Change color");
            }
            if d.cancelled() {
                s.editor.cancel();
                return;
            }
            let (mut hue, mut saturation, mut value) = hsv(target.color(s), s.hue);
            if is_hue {
                hue = (d.x / w).clamp(0., 0.9999) * 360.;
            } else {
                saturation = (d.x / w).clamp(0., 1.);
                value = 1. - (d.y / h).clamp(0., 1.);
            }
            s.hue = hue;
            let rgb = color(hue, saturation, value);
            if target == ColorTarget::New {
                s.new_color = rgb;
            } else {
                apply(&mut s.editor.scene, target, rgb);
            }
            if d.phase == Phase::Up {
                if let Err(e) = s.editor.commit() {
                    s.error = Some(e);
                }
                s.cloud_changed();
            }
            tx.instant();
        })
        .child(
            el().key("indicator")
                .size(13., 13.)
                .absolute(x - 6.5, y - 6.5)
                .radius(6.5)
                .border(2., Color::WHITE)
                .shadow(0., 2., Color::BLACK.alpha(0.55)),
        )
}
fn picker(s: &Studio, t: Theme, target: ColorTarget, width: f32, height: f32) -> El {
    const W: f32 = 220.;
    const H: f32 = 146.;
    let current = target.color(s);
    let (h, sat, v) = hsv(current, s.hue);
    let left = matches!(target, ColorTarget::Swatch(_)) && s.assets && s.layers;
    let x = if left {
        s.stage.x + 10.
    } else {
        s.stage.right() - W - 40.
    }
    .clamp(14., width - W - 50.);
    let mut card = card(t, "picker", W + 28., true)
        .padding(14.)
        .gap(12.)
        .absolute(x, ((height - 368.) * 0.5).max(58.))
        .child(
            heading(
                t,
                match target {
                    ColorTarget::Swatch(_) => "Brand color",
                    ColorTarget::Stroke => "Stroke",
                    ColorTarget::Shadow => "Shadow",
                    ColorTarget::Gradient => "Gradient stop",
                    _ => "Fill",
                },
            )
            .child(
                t.button("close-color", "Close color picker", &i::CLOSE)
                    .size(22., 22.)
                    .on_press(Studio::dismiss),
            ),
        )
        .child(
            el().size(W, H)
                .radius(7.)
                .linear_gradient(FRAC_PI_2, [(0., Color::WHITE), (1., rgb(color(h, 1., 1.)))])
                .child(
                    plane(t, target, false, W, H, sat * W, (1. - v) * H)
                        .gradient(Color::BLACK.alpha(0.), Color::BLACK),
                ),
        )
        .child(
            plane(t, target, true, W, 14., W * h / 360., 7.).linear_gradient(
                FRAC_PI_2,
                [0, 1, 2, 3, 4, 5, 6].map(|i| (i as f32 / 6., rgb(color(i as f32 * 60., 1., 1.)))),
            ),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(
                    el().size(30., 30.)
                        .radius(7.)
                        .fill(rgb(current))
                        .border(1., t.line),
                )
                .child(
                    row()
                        .grow(1.)
                        .min_w(0.)
                        .center_y()
                        .gap(5.)
                        .h(30.)
                        .px(8.)
                        .fill(t.field)
                        .radius(7.)
                        .child(t.caption("#"))
                        .child(fields::field(s, t, "current-hex", Field::Color(target))),
                )
                .child(
                    t.button("pick-color", "Sample a fill", &i::DROPPER)
                        .on_press(move |s: &mut Studio| {
                            s.finish_field(true);
                            s.picker = None;
                            s.eyedrop = Some(target);
                        }),
                ),
        );
    if !matches!(target, ColorTarget::Swatch(_)) {
        let mut colors = col().w_full().gap(6.);
        for (j, chunk) in s.doc().swatches.chunks(7).enumerate() {
            let mut row = row().key(format!("colors-{j}")).gap(6.);
            for sw in chunk {
                let id = sw.id;
                row = row.child(
                    el().key(format!("use-{id}"))
                        .size(26., 26.)
                        .radius(6.)
                        .border(1., t.line)
                        .fill(rgb(sw.rgb))
                        .role("button")
                        .label(&sw.name)
                        .help(&sw.name)
                        .on_press(move |s: &mut Studio| {
                            s.set_color(target, Ink::Swatch(id));
                            s.picker = None;
                        }),
                );
            }
            colors = colors.child(row);
        }
        card = card.child(t.rule()).child(
            heading(t, "Brand colors").child(
                t.button("save-color", "Save as brand color", &i::PLUS)
                    .size(22., 22.)
                    .on_press(move |s: &mut Studio| {
                        let rgb = target.color(s);
                        s.edit("Save color", |scene| {
                            scene
                                .doc
                                .add_color(format!("Color {}", scene.doc.swatches.len() + 1), rgb);
                            Ok(())
                        });
                    }),
            ),
        );
        if !s.doc().swatches.is_empty() {
            card = card.child(
                col()
                    .w_full()
                    .max_h(64.)
                    .scroll(ScrollSpec::default())
                    .child(colors),
            );
        }
    }
    el().absolute(0., 0.).w_full().h_full().child(card)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picker_preserves_hex() {
        for v in [
            0, 0xffffff, 0xff0000, 0x7f7f7f, 0xdd3399, 0x2222ff, 0x0ff101,
        ] {
            let (h, s, vv) = hsv(v, 120.);
            assert_eq!(v, color(h, s, vv));
        }
    }
}
