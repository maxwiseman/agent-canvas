use crate::{
    camera::Metrics,
    commands::Command,
    fields::{self, ColorTarget, Field},
    icons as i,
    state::Studio,
    theme::*,
};
use canvas_core::{Kind, Layer, Placement};
use rune::{Color, El, Icon, Phase, ScrollSpec, TextStyle, Tx, col, el, icon, row, text_input};
const HEIGHT: f32 = 27.;
const LAYER_ROW: RoundedRow = RoundedRow::new(HEIGHT, 8.);
const LAYER_ACTION: f32 = 21.;

pub fn glyph(kind: &Kind) -> &'static Icon {
    match kind {
        Kind::Page => &i::PAGE,
        Kind::Frame => &i::FRAME,
        Kind::Section => &i::SECTION,
        Kind::Component => &i::COMPONENT,
        Kind::Instance { .. } => &i::INSTANCE,
        Kind::Group => &i::GROUP,
        Kind::Rectangle => &i::RECT,
        Kind::Ellipse => &i::CIRCLE,
        Kind::Polygon { inner: Some(_), .. } => &i::STAR,
        Kind::Polygon { .. } => &i::POLYGON,
        Kind::Line { arrow: true, .. } => &i::ARROW,
        Kind::Line { .. } => &i::LINE,
        Kind::Vector { .. } => &i::VECTOR,
        Kind::Text(_) => &i::TEXT,
        Kind::Image { .. } => &i::IMAGE,
    }
}

pub fn panel(s: &Studio, t: Theme, m: Metrics) -> El {
    let panel = col()
        .key("layers-panel")
        .w(m.left)
        .h_full()
        .fill(t.panel)
        .child(col().w_full().px(12.).pt(12.).pb(9.).child(segments(
            t,
            "layers-mode",
            &["Layers", "Assets"],
            usize::from(s.assets),
            |s, i, tx| {
                s.assets = i == 1;
                s.find = None;
                tx.blur();
            },
        )));
    if s.assets {
        return panel.child(assets(s, t));
    }
    let mut panel = panel.child(pages(s, t, m));
    let mut tree = scroll("layer-list").px(7.).pb(10.);
    let mut items = vec![];
    flatten(s, s.page(), 0, &mut items);
    if let Some(search) = &s.find {
        let query = search.text.to_lowercase();
        items.retain(|(n, _)| {
            n.name.to_lowercase().contains(&query)
                || n.kind.name().to_lowercase().contains(&query)
                || matches!(&n.kind,Kind::Text(t) if t.text.to_lowercase().contains(&query))
        });
        panel = panel.child(
            row()
                .key("find")
                .w_full()
                .h(39.)
                .px(12.)
                .gap(6.)
                .center_y()
                .child(icon(&i::SEARCH, 15.).color(t.dim))
                .child(
                    text_input(search, TextStyle::new(12., 470.))
                        .key("search")
                        .label("Find layer")
                        .grow(1.)
                        .min_w(0.)
                        .h(26.)
                        .color(t.text)
                        .placeholder("Find layers", t.faint)
                        .single_line()
                        .align_y(rune::Align::Center)
                        .on_edit_opt(|s: &mut Studio| s.find.as_mut()),
                )
                .child(
                    t.button("search-close", "Close search", &i::CLOSE)
                        .size(20., 20.)
                        .on_press(|s: &mut Studio| s.find = None),
                ),
        );
    } else {
        panel = panel.child(
            row()
                .key("tree-header")
                .h(39.)
                .w_full()
                .pl(15.)
                .pr(8.)
                .center_y()
                .child(t.title("Layers"))
                .child(spacer())
                .child(
                    t.button("find-layer", "Find layer   ⌘F", &i::SEARCH)
                        .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Find, tx)),
                )
                .child(
                    t.button("collapse-all", "Collapse all", &i::COLLAPSE)
                        .on_press(|s: &mut Studio| {
                            let mut ids = vec![];
                            s.page().visit(&mut |n| {
                                if !n.children.is_empty() && n.id != s.scene().page {
                                    ids.push(n.id);
                                }
                            });
                            if ids.iter().all(|id| s.collapsed.contains(id)) {
                                s.collapsed.clear();
                            } else {
                                s.collapsed.extend(ids);
                            }
                        }),
                ),
        );
    }
    if items.is_empty() {
        tree = tree.child(
            col().w_full().px(10.).py(6.).child(
                t.caption(if s.find.is_some() {
                    "No matching layers"
                } else {
                    "Draw on the canvas or add a product to get started."
                })
                .wrap(),
            ),
        );
    }
    for (layer, depth) in items {
        tree = tree.child(layer_row(s, t, layer, depth));
    }
    panel.child(tree)
}

fn pages(s: &Studio, t: Theme, m: Metrics) -> El {
    let mut list = col()
        .key("page-list")
        .w_full()
        .px(7.)
        .h((s.doc().pages.len() as f32 * 29.).min((m.stage.h * 0.22 / 29.).floor() * 29.))
        .scroll(ScrollSpec::default());
    for page in &s.doc().pages {
        let id = page.id;
        let active = s.scene().page == id;
        let mut node = row()
            .key(format!("page-{id}"))
            .role("tab")
            .label(page.name.clone())
            .checked(active)
            .w_full()
            .h(29.)
            .px(9.)
            .gap(9.)
            .center_y()
            .radius(7.)
            .continuous_corners()
            .fill(if active { t.field } else { Color::TRANSPARENT })
            .hover(t.hover)
            .on_press(move |s: &mut Studio| {
                if s.scene().page != id {
                    s.switch_page(id)
                }
            })
            .on_double_press(move |s: &mut Studio, tx: &mut Tx| {
                s.switch_page(id);
                s.start_field(Field::Name(id), tx);
            })
            .on_secondary_press(move |s: &mut Studio, p, tx: &mut Tx| {
                if s.scene().page != id {
                    s.switch_page(id);
                }
                s.page_menu(p, tx);
            })
            .child(icon(&i::PAGE, 14.).color(if active { t.text } else { t.faint }));
        if s.editing(Field::Name(id)) {
            node = node.child(fields::field(s, t, "page-name", Field::Name(id)));
        } else {
            node = node
                .child(
                    label(&page.name, 12., if active { 570. } else { 450. }, t.text)
                        .shrink()
                        .truncate()
                        .min_w(0.),
                )
                .child(spacer());
            if active {
                node = node.child(icon(&i::CHECK, 14.).color(t.dim));
            }
        }
        list = list.child(node);
    }
    col()
        .key("pages")
        .w_full()
        .child(
            row()
                .w_full()
                .pl(15.)
                .pr(8.)
                .h(33.)
                .center_y()
                .child(t.title("Pages"))
                .child(spacer())
                .child(t.button("add-page", "Add page", &i::PLUS).on_press(
                    |s: &mut Studio, tx: &mut Tx| {
                        s.run(Command::NewPage, tx);
                        tx.scroll_into_view(format!("page-{}", s.scene().page));
                    },
                )),
        )
        .child(list)
        .child(el().h(10.))
        .child(t.rule())
}

fn flatten<'a>(s: &Studio, root: &'a Layer, depth: usize, list: &mut Vec<(&'a Layer, usize)>) {
    for n in root.children.iter().rev() {
        list.push((n, depth));
        if s.find.is_some() || !s.collapsed.contains(&n.id) {
            flatten(s, n, depth + 1, list);
        }
    }
}
fn layer_row(s: &Studio, t: Theme, n: &Layer, depth: usize) -> El {
    let id = n.id;
    let active = s.scene().selection.contains(&id);
    let hovered = s.hover_row == Some(id);
    let component = matches!(n.kind, Kind::Component | Kind::Instance { .. });
    let fg = if n.hidden {
        t.faint
    } else if component {
        t.component
    } else if active || n.kind.container() {
        t.text
    } else {
        t.dim
    };
    let opened = !s.collapsed.contains(&id);
    let f = Field::Name(id);
    let mut node = LAYER_ROW
        .row()
        .key(format!("item-{id}"))
        .w_full()
        .pr(LAYER_ROW.inset(LAYER_ACTION))
        .pl(if s.find.is_some() {
            0.
        } else {
            (depth.min(6) * 14) as f32
        })
        .role("treeitem")
        .label(&n.name)
        .checked(active)
        .fill(if active {
            t.highlight
        } else {
            Color::TRANSPARENT
        })
        .hover(t.hover)
        .on_hover_change(move |s: &mut Studio, on, tx| {
            if on {
                s.hover_row = Some(id);
            } else if s.hover_row == Some(id) {
                s.hover_row = None;
            }
            tx.instant();
        })
        .on_secondary_press(move |s: &mut Studio, p, tx: &mut Tx| {
            if !s.scene().selection.contains(&id) {
                s.select(id, false);
            }
            s.context_menu(p, tx);
        });
    if n.children.is_empty() || s.find.is_some() {
        node = node.child(el().w(16.));
    } else {
        node = node.child(
            el().key(format!("disclose-{id}"))
                .size(16., 23.)
                .center()
                .role("button")
                .label(if opened { "Collapse" } else { "Expand" })
                .on_press(move |s: &mut Studio| {
                    if !s.collapsed.remove(&id) {
                        s.collapsed.insert(id);
                    }
                })
                .child(icon(if opened { &i::DOWN } else { &i::RIGHT }, 12.).color(t.faint)),
        );
    }
    let mut body = row()
        .key(format!("select-{id}"))
        .h_full()
        .w(0.)
        .min_w(0.)
        .grow(1.)
        .gap(8.)
        .center_y()
        .child(icon(glyph(&n.kind), 14.).color(if component {
            t.component
        } else if active {
            t.text
        } else {
            t.faint
        }));
    if s.editing(f) {
        body = body.child(fields::field(s, t, "rename", f));
    } else {
        body = body
            .on_drag(move |s: &mut Studio, d, tx| {
                match d.phase {
                    Phase::Down => {
                        s.finish_field(true);
                        let mods = d.press_mods();
                        s.select(id, mods.shift || mods.cmd);
                        if d.clicks >= 2 {
                            s.start_field(f, tx);
                        } else if s.find.is_some() {
                            s.fit(true);
                        }
                    }
                    Phase::Move | Phase::Up
                        if s.find.is_none() && s.page().editable(id) && d.clicks < 2 =>
                    {
                        s.layer_drop = None;
                        if !d.cancelled() && d.dy.abs() > 6. {
                            let mut items = vec![];
                            flatten(s, s.page(), 0, &mut items);
                            if let Some(index) = items.iter().position(|(n, _)| n.id == id) {
                                let pos = index as f32 + d.dy / HEIGHT;
                                let j = pos.round().clamp(0., (items.len() - 1) as f32) as usize;
                                let target = items[j].0;
                                let relative = pos - j as f32;
                                let position = if target.kind.container() && relative.abs() < 0.23 {
                                    Placement::Inside
                                } else if relative < 0. {
                                    Placement::Above
                                } else {
                                    Placement::Below
                                };
                                if target.id != id
                                    && s.page().get(id).is_some_and(|n| n.get(target.id).is_none())
                                {
                                    s.layer_drop = Some((target.id, position));
                                }
                            }
                        }
                        if d.phase == Phase::Up
                            && let Some((target, how)) = s.layer_drop.take()
                        {
                            s.edit("Move layer", |s| s.move_relative(id, target, how));
                            s.reveal();
                        }
                    }
                    _ => {}
                }
                tx.instant();
            })
            .child(
                label(
                    &n.name,
                    12.,
                    if n.kind.container() || active {
                        560.
                    } else {
                        430.
                    },
                    fg,
                )
                .min_w(0.)
                .shrink()
                .truncate(),
            );
    }
    node = node.child(body);
    for (show, hide, tooltip, glyph) in [
        (
            hovered || n.locked,
            false,
            if n.locked { "Unlock" } else { "Lock" },
            if n.locked { &i::LOCK } else { &i::UNLOCK },
        ),
        (
            // A visible lock must never move under the pointer when the eye appears.
            hovered || n.hidden || n.locked,
            true,
            if n.hidden { "Show" } else { "Hide" },
            if n.hidden { &i::HIDDEN } else { &i::VISIBLE },
        ),
    ] {
        if show && !s.editing(f) {
            node = node.child(
                LAYER_ROW
                    .square(el(), LAYER_ACTION)
                    .key(format!("toggle-{id}-{hide}"))
                    .center()
                    .focusable(true)
                    .focus_ring(2., 0., t.accent)
                    .hover(t.down)
                    .role("button")
                    .help(tooltip)
                    .label(tooltip)
                    .on_press(move |s: &mut Studio| s.toggle_layer(id, hide))
                    .child(icon(glyph, 13.).color(t.dim)),
            );
        }
    }
    if let Some((target, placement)) = s.layer_drop
        && id == target
    {
        if placement == Placement::Inside {
            node = node.border(1.5, t.accent);
        } else {
            node = node.child(
                el().absolute(
                    0.,
                    if placement == Placement::Above {
                        0.
                    } else {
                        HEIGHT - 2.
                    },
                )
                .h(2.)
                .w_full()
                .fill(t.accent),
            );
        }
    }
    node
}
fn assets(s: &Studio, t: Theme) -> El {
    let mut list = scroll("asset-list").child(
        section("project-guide").child(
            row()
                .key("edit-guide")
                .w_full()
                .h(35.)
                .center_y()
                .gap(8.)
                .px(9.)
                .radius(8.)
                .fill(t.field)
                .hover(t.hover)
                .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Guide, tx))
                .child(icon(&i::GUIDE, 16.).color(t.dim))
                .child(t.title("Design guide"))
                .child(spacer())
                .child(icon(&i::RIGHT, 12.).color(t.faint)),
        ),
    );
    let mut colors = section("swatches").child(
        heading(t, "Brand colors").child(t.button("new-swatch", "New color", &i::PLUS).on_press(
            |s: &mut Studio| {
                let color = s
                    .scene()
                    .primary()
                    .and_then(|n| n.fill)
                    .map_or(s.new_color, |v| s.doc().rgb(v));
                s.edit("Add brand color", |scene| {
                    let name = format!("Color {}", scene.doc.swatches.len() + 1);
                    scene.doc.add_color(name, color);
                    Ok(())
                });
                if let Some(c) = s.doc().swatches.last() {
                    s.picker = Some(ColorTarget::Swatch(c.id));
                }
            },
        )),
    );
    if s.doc().swatches.is_empty() {
        colors = colors.child(
            t.caption("Add a shared color to reuse across products.")
                .wrap(),
        );
    }
    for sw in &s.doc().swatches {
        let id = sw.id;
        let target = ColorTarget::Swatch(id);
        colors = colors.child(
            row()
                .key(format!("swatch-{id}"))
                .gap(8.)
                .w_full()
                .center_y()
                .child(
                    el().size(28., 28.)
                        .border(1., t.line)
                        .radius(7.)
                        .continuous_corners()
                        .fill(rgb(sw.rgb))
                        .key(format!("edit-color-{id}"))
                        .role("button")
                        .label("Edit color")
                        .help("Edit color")
                        .on_press(move |s: &mut Studio| s.picker = Some(target)),
                )
                .child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .w(0.)
                        .child(
                            row().h(21.).w_full().child(
                                fields::field(
                                    s,
                                    t,
                                    &format!("swatch-name-{id}"),
                                    Field::SwatchName(id),
                                )
                                .h(21.),
                            ),
                        )
                        .child(row().h(20.).w_full().child(if s.picker == Some(target) {
                            t.caption(format!("{:06X}", sw.rgb))
                        } else {
                            fields::field(s, t, &format!("swatch-code-{id}"), Field::Color(target))
                                .h(20.)
                        })),
                )
                .child(
                    t.button(
                        format!("delete-swatch-{id}"),
                        "Remove and keep existing colors",
                        &i::MINUS,
                    )
                    .size(28., 28.)
                    .on_press(move |s: &mut Studio| {
                        s.edit("Remove color", |scene| {
                            scene.doc.remove_color(id);
                            Ok(())
                        })
                    }),
                ),
        );
    }
    list = list
        .child(t.rule())
        .child(crate::logos::assets(s, t))
        .child(t.rule())
        .child(colors)
        .child(t.rule());
    let mut components = section("components").child(
        heading(t, "Components").child(
            t.button("add-component", "Create from selection", &i::PLUS)
                .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Component, tx)),
        ),
    );
    let masters: Vec<_> = s
        .doc()
        .components()
        .into_iter()
        .filter(|n| s.doc().logo_variant(n.id).is_none())
        .collect();
    if masters.is_empty() {
        components = components.child(
            t.caption("Select layers and press ⌥⌘K to create a component.")
                .wrap(),
        );
    }
    for n in masters {
        let id = n.id;
        const ROW: RoundedRow = RoundedRow::new(36., 12.);
        const ADD: f32 = 24.;
        components = components.child(
            ROW.row()
                .key(format!("component-{id}"))
                .px(ROW.inset(ADD))
                .w_full()
                .gap(6.)
                .hover(t.hover)
                .child(icon(&i::COMPONENT, 16.).color(t.component))
                .child(
                    label(&n.name, 12., 500., t.text)
                        .truncate()
                        .shrink()
                        .min_w(0.),
                )
                .child(spacer())
                .on_press(move |s: &mut Studio| s.go_to_layer(id))
                .child(
                    ROW.square(
                        t.button(format!("make-instance-{id}"), "Insert instance", &i::PLUS),
                        ADD,
                    )
                    .on_press(move |s: &mut Studio| {
                        let center = s.camera(s.stage.size()).center;
                        s.edit("Create instance", |scene| {
                            scene.instance(id, scene.page, center).map(|_| ())
                        });
                    }),
                ),
        );
    }
    let mut images = vec![];
    for p in &s.doc().pages {
        p.visit(&mut |n| {
            if matches!(n.kind, Kind::Image { .. }) {
                images.push(n.id);
            }
        });
    }
    let mut placed = section("placed").child(
        heading(t, "Images").child(
            t.button("import-image", "Place image", &i::PLUS)
                .on_press(Studio::place_images),
        ),
    );
    for id in images {
        let Some(p) = s.images.get(&id) else {
            continue;
        };
        let n = s.doc().get(id).unwrap();
        const ROW: RoundedRow = RoundedRow::new(38., 9.);
        const PREVIEW: f32 = 30.;
        placed = placed.child(
            ROW.row()
                .key(format!("image-{id}"))
                .w_full()
                .px(ROW.inset(PREVIEW))
                .gap(8.)
                .hover(t.hover)
                .on_press(move |s: &mut Studio| s.go_to_layer(id))
                .child(
                    ROW.square(el(), PREVIEW)
                        .key(format!("thumbnail-{id}"))
                        .clip_rounded(ROW.inner_radius(PREVIEW))
                        .pixels(p),
                )
                .child(t.caption(&n.name).shrink().min_w(0.).truncate()),
        );
    }
    list.child(components).child(t.rule()).child(placed)
}
