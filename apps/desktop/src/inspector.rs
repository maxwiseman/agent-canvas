use crate::{
    camera::Metrics,
    commands::Command,
    fields::{self, ColorTarget, Field, Property as P, numeric},
    icons as i, layers, product,
    state::Studio,
    theme::*,
};
use canvas_core::{Align, Flow, Gradient, Id, Ink, Kind, Layer, Pin, Product, Shadow, Stroke};
use rune::{Color, El, Icon, PopupItem, PopupMenu, Tx, col, el, icon, row};

pub fn panel(s: &Studio, t: Theme, m: Metrics) -> El {
    let panel = col()
        .key("inspector")
        .w(m.right)
        .h_full()
        .fill(t.panel)
        .child(col().w_full().px(12.).pt(12.).pb(9.).child(segments(
            t,
            "inspector-mode",
            &["Design", "Checks"],
            usize::from(s.checks),
            |s, i, tx| {
                s.checks = i == 1;
                tx.blur();
            },
        )));
    if s.checks {
        return panel.child(crate::checks::panel(s, t));
    }
    let selected = s.scene().primary();
    let mut list = scroll(if selected.is_some() {
        "properties"
    } else {
        "document-properties"
    });
    if let Some(n) = selected {
        list = list.child(selection(s, t, n));
        if let Some((root, frame)) = s.doc().collection_for(n.id) {
            list = list
                .child(t.rule())
                .child(crate::deck::controls(s, t, root, frame));
        }
        let single = s.scene().selection.len() == 1;
        if s.scene().editable() {
            if single {
                list = list.child(t.rule()).child(geometry(s, t, n));
                match &n.kind {
                    Kind::Text(ty) => list = list.child(t.rule()).child(typography(s, t, n, ty)),
                    Kind::Instance { source, .. } => {
                        list = list.child(t.rule()).child(instance(s, t, *source, n.id))
                    }
                    _ => {}
                }
                if n.kind.container() {
                    list = list.child(t.rule()).child(layout(s, t, n));
                }
                if product::is_garment(n) {
                    list = list.child(t.rule()).child(fabric(s, t));
                }
                if s.page()
                    .parent(n.id)
                    .is_some_and(|p| p.kind.frame() && p.layout.is_none())
                {
                    list = list.child(t.rule()).child(constraints(t, n));
                }
            } else {
                list = list.child(t.rule()).child(multiple(t, s));
            }
            if n.kind.can_fill() {
                list = list.child(t.rule()).child(fill(s, t, n, single));
            }
            if single
                && !matches!(
                    n.kind,
                    Kind::Text(_) | Kind::Image { .. } | Kind::Instance { .. }
                )
                && !product::is_garment(n)
            {
                list = list.child(t.rule()).child(stroke(s, t, n));
            }
            if single && !matches!(n.kind, Kind::Instance { .. }) && !product::is_garment(n) {
                list = list.child(t.rule()).child(shadow(s, t, n));
            }
        } else {
            list = list.child(
                section("protected").child(
                    t.caption("Show and unlock this layer and its parents to edit.")
                        .wrap(),
                ),
            );
        }
    } else {
        if s.page().children.iter().any(product::is_garment) {
            list = list.child(fabric(s, t)).child(t.rule());
        }
        list = list.child(products(t)).child(t.rule()).child(
            section("workspace")
                .child(heading(t, "Canvas"))
                .child(toggle(t, "snap", "Snap to objects", s.snap, |s| {
                    s.snap = !s.snap
                }))
                .child(toggle(t, "grid", "Dot grid", s.grid, |s| s.grid = !s.grid))
                .child(toggle(
                    t,
                    "comments",
                    "Show comments",
                    !s.hide_comments,
                    |s| s.hide_comments = !s.hide_comments,
                )),
        );
    }
    if !s.doc().swatches.is_empty() && selected.is_none_or(|n| n.kind.can_fill()) {
        list = list.child(t.rule()).child(brand(s, t));
    }
    if !s.page().children.is_empty() {
        list = list.child(t.rule()).child(export(s, t));
    }
    panel.child(list.child(el().h(10.)))
}

fn pair() -> El {
    row().w_full().center_y().gap(7.)
}
fn product_glyph(p: Product) -> &'static Icon {
    match p {
        Product::TShirt => &i::SHIRT,
        Product::Hoodie => &i::HOODIE,
        Product::Poster => &i::POSTER,
        Product::Social => &i::IMAGE,
        Product::Mobile => &i::PHONE,
        Product::Story => &i::PAGE,
        Product::Website => &i::SCREEN,
        Product::Deck => &i::DECK,
        Product::Carousel => &i::LAYERS,
        Product::Pdf => &i::PAGE,
        Product::Pass => &i::PASS,
        Product::Brochure => &i::BOOK,
    }
}
fn products(t: Theme) -> El {
    let mut group = section("products")
        .gap(2.)
        .pt(6.)
        .child(heading(t, "Add product").child(
            t.button("presets", "More frame sizes", &i::PLUS).on_press(
                |_: &mut Studio, tx: &mut Tx| {
                    let mut menu = PopupMenu::new();
                    const FRAMES: [(&str, u32, u32); 8] = [
                        ("Phone", 390, 844),
                        ("Large phone", 430, 932),
                        ("Tablet", 1024, 1366),
                        ("Desktop", 1440, 900),
                        ("Presentation", 1920, 1080),
                        ("A4", 2480, 3508),
                        ("US Letter", 2550, 3300),
                        ("Business card", 1050, 600),
                    ];
                    for (index, (label, w, h)) in FRAMES.iter().enumerate() {
                        menu = menu.item(PopupItem::new(
                            index.to_string(),
                            format!("{label}     {w} × {h}"),
                        ));
                    }
                    tx.popup_menu(menu, "presets", |s: &mut Studio, p, _| {
                        if let Some(&(name, w, h)) = p
                            .and_then(|p| p.parse::<usize>().ok())
                            .and_then(|i| FRAMES.get(i))
                        {
                            s.add_preset(name, w as f32, h as f32);
                        }
                    });
                },
            ),
        ));
    // The 16-point glyph has its own side bearings. The 11-point numerals
    // have almost none, so inset each end to its visible height.
    const ROW: RoundedRow = RoundedRow::new(30., 7.);
    const ICON: f32 = 16.;
    const NUMERALS: f32 = 10.;
    for p in Product::ALL {
        let (w, h) = p.dimensions();
        group = group.child(
            ROW.row()
                .key(format!("product-{p:?}"))
                .w_full()
                .pl(ROW.inset(ICON))
                .pr(ROW.inset(NUMERALS))
                .gap(9.)
                .role("button")
                .label(format!("Add {}", p.name()))
                .focusable(true)
                .focus_ring(2., 0., t.accent)
                .hover(t.hover)
                .press(t.down)
                .on_press(move |s: &mut Studio| s.add_product(p))
                .child(
                    icon(product_glyph(p), ICON)
                        .key(format!("product-icon-{p:?}"))
                        .color(t.dim),
                )
                .child(label(p.name(), 12., 480., t.text))
                .child(spacer())
                .child(
                    row().pt(1.).child(
                        label(format!("{w} × {h}"), 11., 460., t.faint)
                            .key(format!("product-size-{p:?}")),
                    ),
                ),
        );
    }
    group
}

fn fabric(s: &Studio, t: Theme) -> El {
    section("fabric")
        .child(heading(t, "Apparel preview"))
        .child(segments(
            t,
            "fabric-mode",
            &["Fabric", "Smooth", "Print"],
            if s.flat {
                2
            } else if s.folds {
                0
            } else {
                1
            },
            |s, i, _| {
                s.flat = i == 2;
                s.folds = i == 0;
            },
        ))
}

/// Dark brand colors need a brighter outline to stay visible on a dark panel.
fn swatch_edge(t: Theme) -> Color {
    if t.dark {
        Color::WHITE.alpha(0.22)
    } else {
        t.hover
    }
}
fn brand(s: &Studio, t: Theme) -> El {
    let mut group = section("brand").child(
        heading(t, "Brand colors").child(
            t.button("manage-colors", "Edit brand colors", &i::SLIDERS)
                .on_press(|s: &mut Studio| {
                    s.layers = true;
                    s.assets = true;
                }),
        ),
    );
    for (index, chunk) in s.doc().swatches.chunks(5).enumerate() {
        let mut colors = row().key(format!("brand-{index}")).w_full().gap(8.);
        for swatch in chunk {
            let id = swatch.id;
            let active = s.scene().primary().and_then(|n| n.fill) == Some(Ink::Swatch(id));
            let mut color = el()
                .key(format!("brand-color-{id}"))
                .role("button")
                .label(&swatch.name)
                .help(format!("{}   #{:06X}", swatch.name, swatch.rgb))
                .focusable(true)
                .focus_ring(2., 2., t.accent)
                .size(31., 31.)
                .radius(8.)
                .continuous_corners()
                .border(1., swatch_edge(t))
                .fill(rgb(swatch.rgb))
                .center()
                .on_press(move |s: &mut Studio| {
                    if s.scene().editable() {
                        s.set_color(ColorTarget::Fill, Ink::Swatch(id));
                    } else {
                        s.picker = Some(ColorTarget::Swatch(id));
                    }
                });
            if active {
                color = color.child(icon(&i::CHECK, 16.).color(
                    if canvas_core::lint::contrast(swatch.rgb, 0) > 4.5 {
                        Color::BLACK
                    } else {
                        Color::WHITE
                    },
                ));
            }
            colors = colors.child(color);
        }
        group = group.child(colors);
    }
    group
}

fn selection(s: &Studio, t: Theme, n: &Layer) -> El {
    let id = n.id;
    let count = s.scene().selection.len();
    let mut head = pair()
        .child(icon(layers::glyph(&n.kind), 15.).color(t.dim))
        .child(
            t.title(if count == 1 {
                n.name.clone()
            } else {
                format!("{count} layers")
            })
            .min_w(0.)
            .shrink()
            .truncate(),
        )
        .child(spacer());
    if count == 1 {
        head = head
            .child(
                t.button(
                    "layer-lock",
                    if n.locked { "Unlock" } else { "Lock" },
                    if n.locked { &i::LOCK } else { &i::UNLOCK },
                )
                .size(24., 24.)
                .on_press(move |s: &mut Studio| s.toggle_layer(id, false)),
            )
            .child(
                t.button(
                    "layer-show",
                    if n.hidden { "Show" } else { "Hide" },
                    if n.hidden { &i::HIDDEN } else { &i::VISIBLE },
                )
                .size(24., 24.)
                .on_press(move |s: &mut Studio| s.toggle_layer(id, true)),
            );
    }
    let mut group = section("selection").pt(6.).child(head);
    if s.scene().editable() && (count > 1 || s.scene().common_parent() != Some(s.scene().page)) {
        let mut align = row().w_full().h(28.).center_y().justify_between();
        for (index, (name, glyph)) in [
            ("Align left", &i::ALIGN_LEFT),
            ("Center horizontally", &i::ALIGN_CENTER),
            ("Align right", &i::ALIGN_RIGHT),
            ("Align top", &i::ALIGN_TOP),
            ("Center vertically", &i::ALIGN_MIDDLE),
            ("Align bottom", &i::ALIGN_BOTTOM),
        ]
        .into_iter()
        .enumerate()
        {
            if index == 3 {
                align = align.child(t.divider());
            }
            align = align.child(t.button(format!("align-{index}"), name, glyph).on_press(
                move |s: &mut Studio| {
                    s.edit("Align", |scene| {
                        scene.align(
                            index < 3,
                            [Align::Start, Align::Center, Align::End][index % 3],
                        );
                        Ok(())
                    });
                },
            ));
        }
        group = group.child(align);
    }
    group
}
fn geometry(s: &Studio, t: Theme, n: &Layer) -> El {
    let mut group = section("geometry")
        .child(
            heading(t, "Position").child(
                t.button(
                    "proportions",
                    "Constrain proportions",
                    if s.constrain { &i::LINK } else { &i::UNLINK },
                )
                .size(23., 23.)
                .fill(if s.constrain {
                    t.highlight
                } else {
                    Color::TRANSPARENT
                })
                .on_press(|s: &mut Studio| s.constrain = !s.constrain),
            ),
        )
        .child(
            pair()
                .child(numeric(s, t, n, P::X, "X"))
                .child(numeric(s, t, n, P::Y, "Y")),
        )
        .child(pair().child(numeric(s, t, n, P::Width, "W")).child(numeric(
            s,
            t,
            n,
            P::Height,
            "H",
        )));
    let mut line = pair().child(numeric(s, t, n, P::Opacity, "Opacity"));
    if !n.kind.container() {
        line = line.child(numeric(s, t, n, P::Angle, "°"));
    } else {
        line = line.child(numeric(s, t, n, P::Radius, "Radius"));
    }
    group = group.child(line);
    if matches!(n.kind, Kind::Rectangle | Kind::Image { .. }) {
        group = group.child(pair().child(numeric(s, t, n, P::Radius, "Corner radius")));
    }
    if let Kind::Polygon { inner, .. } = n.kind {
        let mut row = pair().child(numeric(s, t, n, P::Sides, "Points"));
        if inner.is_some() {
            row = row.child(numeric(s, t, n, P::Inner, "Inner %"));
        }
        group = group.child(row);
    }
    if n.kind.frame() && !product::is_garment(n) {
        group = group.child(toggle(t, "clip", "Clip content", n.clip, |s| {
            s.change("Clip content", |n| n.clip = !n.clip)
        }));
    }
    group
}
fn multiple(t: Theme, s: &Studio) -> El {
    let mut section = section("multi").child(heading(t, "Selection"));
    for (cmd, name) in [
        (Command::Group, "Group"),
        (Command::Frame, "Frame selection"),
        (Command::AutoLayout, "Add auto layout"),
        (Command::Component, "Create component"),
        (Command::DistributeX, "Distribute horizontally"),
        (Command::DistributeY, "Distribute vertically"),
    ] {
        if matches!(cmd, Command::DistributeX | Command::DistributeY)
            && s.scene().selection.len() < 3
        {
            continue;
        }
        section = section.child(
            t.action(&format!("multi-{cmd:?}"), name, false)
                .w_full()
                .on_press(move |s: &mut Studio, tx: &mut Tx| s.run(cmd, tx)),
        );
    }
    section
}
fn alignment_buttons(
    t: Theme,
    key: &str,
    current: Align,
    apply: impl Fn(&mut Layer, Align) + Copy + 'static,
) -> El {
    segments(
        t,
        key,
        &["Start", "Center", "End"],
        match current {
            Align::Start => 0,
            Align::Center => 1,
            Align::End => 2,
        },
        move |s, j, _| {
            s.change("Alignment", |n| {
                apply(n, [Align::Start, Align::Center, Align::End][j])
            })
        },
    )
}
fn typography(s: &Studio, t: Theme, n: &Layer, ty: &canvas_core::Typography) -> El {
    let family = row()
        .key("font-family")
        .w_full()
        .h(29.)
        .center_y()
        .px(8.)
        .radius(7.)
        .continuous_corners()
        .fill(t.field)
        .hover(t.hover)
        .role("button")
        .label("Font family")
        .focusable(true)
        .child(
            label(&ty.family, 12., 510., t.text)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(spacer())
        .child(icon(&i::DOWN, 12.).color(t.dim))
        .on_press(|s: &mut Studio, tx: &mut Tx| {
            let mut names = vec!["Inter", "System"];
            names.extend(rune::text::installed_families().iter().map(|f| f.name()));
            names.sort_by_key(|name| name.to_lowercase());
            names.dedup();
            let Some(Kind::Text(ty)) = s.scene().primary().map(|n| &n.kind) else {
                return;
            };
            let mut menu = PopupMenu::new();
            for face in names {
                menu = menu.item(PopupItem::new(face, face).checked(ty.family == face));
            }
            tx.popup_menu(menu, "font-family", |s: &mut Studio, p, _| {
                if let Some(name) = p {
                    s.change("Font family", |n| {
                        if let Kind::Text(ty) = &mut n.kind {
                            ty.family = name.to_owned();
                        }
                    });
                }
            });
        });
    let weights = [
        (100, "Thin"),
        (200, "Extra Light"),
        (300, "Light"),
        (400, "Regular"),
        (500, "Medium"),
        (600, "Semibold"),
        (700, "Bold"),
        (800, "Extra Bold"),
        (900, "Black"),
    ];
    section("typography")
        .child(
            heading(t, "Typography").child(
                t.button("edit-text", "Edit text", &i::PENCIL)
                    .size(23., 23.)
                    .on_press(|s: &mut Studio, tx: &mut Tx| {
                        if let Some(n) = s.scene().primary() {
                            s.start_field(Field::Text(n.id), tx);
                        }
                    }),
            ),
        )
        .child(family)
        .child(
            pair()
                .child(choice(
                    t,
                    "font-weight",
                    ty.weight,
                    weights.into_iter().map(|(w, l)| (w, l.into())).collect(),
                    |s, w| {
                        s.change("Font weight", |n| {
                            if let Kind::Text(ty) = &mut n.kind {
                                ty.weight = w;
                            }
                        })
                    },
                ))
                .child(numeric(s, t, n, P::Size, "Size")),
        )
        .child(
            pair()
                .child(numeric(s, t, n, P::Leading, "Line %"))
                .child(numeric(s, t, n, P::Tracking, "Track")),
        )
        .child(alignment_buttons(t, "text-align", ty.align, |n, a| {
            if let Kind::Text(ty) = &mut n.kind {
                ty.align = a;
            }
        }))
        .child(toggle(t, "italic", "Italic", ty.italic, |s| {
            s.change("Italic", |n| {
                if let Kind::Text(ty) = &mut n.kind {
                    ty.italic = !ty.italic;
                }
            })
        }))
}
fn instance(s: &Studio, t: Theme, master: Id, id: Id) -> El {
    let mut group = section("instance").child(heading(t, "Instance")).child(
        pair()
            .child(
                t.action("source", "Go to main", false)
                    .grow(1.)
                    .on_press(move |s: &mut Studio| s.go_to_layer(master)),
            )
            .child(
                t.action("detach", "Detach", false)
                    .grow(1.)
                    .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Detach, tx)),
            ),
    );
    if let Some(switch) = crate::logos::variant(s, t, master, id) {
        group = group.child(switch);
    }
    if let Some(source) = s.doc().get(master) {
        let mut edits = vec![];
        source.visit(&mut |n| {
            if matches!(n.kind, Kind::Text(_)) {
                edits.push((n.id, n.name.clone()));
            }
        });
        for (key, name) in edits {
            group = group.child(t.caption(name).truncate()).child(
                pair().px(8.).fill(t.field).radius(7.).child(fields::field(
                    s,
                    t,
                    &format!("override-{key}"),
                    Field::Override(id, key),
                )),
            );
        }
    }
    group
}
fn layout(s: &Studio, t: Theme, n: &Layer) -> El {
    let mut group = section("layout").child(
        heading(t, "Auto layout").child(
            t.button(
                "toggle-layout",
                "Toggle auto layout   ⇧A",
                if n.layout.is_some() {
                    &i::MINUS
                } else {
                    &i::PLUS
                },
            )
            .size(23., 23.)
            .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::AutoLayout, tx)),
        ),
    );
    if let Some(l) = n.layout {
        group = group
            .child(segments(
                t,
                "flow",
                &["Row", "Column", "Grid"],
                match l.flow {
                    Flow::Row => 0,
                    Flow::Column => 1,
                    Flow::Grid => 2,
                },
                |s, j, _| {
                    s.change("Direction", |n| {
                        if let Some(l) = &mut n.layout {
                            l.flow = [Flow::Row, Flow::Column, Flow::Grid][j];
                        }
                    })
                },
            ))
            .child(pair().child(numeric(s, t, n, P::Gap, "Gap")).child(numeric(
                s,
                t,
                n,
                P::Padding,
                "Pad",
            )))
            .child(alignment_buttons(t, "align", l.align, |n, a| {
                if let Some(l) = &mut n.layout {
                    l.align = a;
                }
            }));
        if l.flow == Flow::Grid {
            group = group.child(pair().child(numeric(s, t, n, P::Columns, "Columns")));
        }
        group = group.child(toggle(t, "hug", "Hug contents", l.hug, |s| {
            s.change("Fit contents", |n| {
                if let Some(l) = &mut n.layout {
                    l.hug = !l.hug;
                }
            })
        }));
    }
    group
}
fn constraints(t: Theme, n: &Layer) -> El {
    let pin = |horizontal: bool| {
        use Pin::*;
        let directions = if horizontal {
            ["Left", "Center", "Right", "Stretch", "Scale"]
        } else {
            ["Top", "Center", "Bottom", "Stretch", "Scale"]
        };
        choice(
            t,
            if horizontal { "pin-x" } else { "pin-y" },
            if horizontal { n.horizontal } else { n.vertical },
            [Start, Center, End, Stretch, Scale]
                .into_iter()
                .zip(directions.map(String::from))
                .collect(),
            move |s, p| {
                s.change("Constraint", |n| {
                    if horizontal {
                        n.horizontal = p;
                    } else {
                        n.vertical = p;
                    }
                })
            },
        )
    };
    section("constraints")
        .child(heading(t, "Constraints"))
        .child(pair().child(pin(true)).child(pin(false)))
}

fn color(s: &Studio, t: Theme, target: ColorTarget) -> El {
    let key = format!("color-{target:?}");
    const ROW: RoundedRow = RoundedRow::new(30., 10.);
    const SWATCH: f32 = 20.;
    const UNLINK: f32 = 22.;
    let mut row = ROW
        .row()
        .key(format!("field-{key}"))
        .w_full()
        .gap(7.)
        .fill(t.field)
        .pl(ROW.inset(SWATCH))
        .pr(ROW.inset(UNLINK))
        .child(
            ROW.square(el(), SWATCH)
                .key(key.clone())
                .fill(rgb(target.color(s)))
                .border(1., swatch_edge(t))
                .role("button")
                .label("Choose color")
                .help("Choose color")
                .focusable(true)
                .on_press(move |s: &mut Studio| s.picker = Some(target)),
        );
    if let Some(Ink::Swatch(id)) = target.current(s)
        && let Some(sw) = s.doc().swatches.iter().find(|v| v.id == id)
    {
        row = row
            .child(
                label(&sw.name, 12., 480., t.text)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            )
            .child(spacer())
            .child(
                ROW.square(
                    t.button(format!("unlink-{key}"), "Detach color", &i::UNLINK),
                    UNLINK,
                )
                .on_press(move |s: &mut Studio| s.set_color(target, Ink::Rgb(target.color(s)))),
            );
    } else if s.picker != Some(target) {
        row = row.child(t.caption("#")).child(fields::field(
            s,
            t,
            &format!("hex-{key}"),
            Field::Color(target),
        ));
    } else {
        row = row.child(t.caption(format!("#{:06X}", target.color(s))));
    }
    row
}
fn fill(s: &Studio, t: Theme, n: &Layer, single: bool) -> El {
    let has = n.fill.is_some();
    let garment = product::is_garment(n);
    let mut group = section("fill").child(
        heading(t, if garment { "Garment color" } else { "Fill" }).child(
            t.button(
                "toggle-fill",
                if has { "Remove fill" } else { "Add fill" },
                if has { &i::MINUS } else { &i::PLUS },
            )
            .size(23., 23.)
            .on_press(move |s: &mut Studio| {
                s.change("Fill", |n| {
                    if n.kind.can_fill() {
                        n.fill = (!has).then_some(Ink::Rgb(0xced0d5));
                        n.gradient = None;
                    }
                })
            }),
        ),
    );
    if has {
        if single && !garment && !matches!(n.kind, Kind::Text(_)) {
            group = group.child(segments(
                t,
                "paint-style",
                &["Solid", "Linear", "Radial"],
                n.gradient.map_or(0, |g| 1 + usize::from(g.radial)),
                |s, j, _| {
                    s.change("Fill style", |n| {
                        n.gradient = if j == 0 {
                            None
                        } else {
                            Some(Gradient {
                                radial: j == 2,
                                ..n.gradient.unwrap_or(Gradient {
                                    end: Ink::Rgb(0xffffff),
                                    angle: 90.,
                                    radial: false,
                                })
                            })
                        };
                    });
                },
            ));
        }
        group = group.child(color(s, t, ColorTarget::Fill));
        if let Some(g) = n.gradient
            && single
        {
            group = group.child(color(s, t, ColorTarget::Gradient));
            if !g.radial {
                group = group.child(pair().child(numeric(s, t, n, P::GradientAngle, "Angle °")));
            }
        }
    }
    group
}
fn stroke(s: &Studio, t: Theme, n: &Layer) -> El {
    let mut group = section("stroke").child(
        heading(t, "Stroke").child(
            t.button(
                "toggle-stroke",
                "Toggle stroke",
                if n.stroke.is_some() {
                    &i::MINUS
                } else {
                    &i::PLUS
                },
            )
            .size(23., 23.)
            .on_press(|s: &mut Studio| {
                s.change("Stroke", |n| {
                    n.stroke = n.stroke.is_none().then_some(Stroke {
                        ink: Ink::Rgb(0x131315),
                        width: 1.,
                    })
                })
            }),
        ),
    );
    if n.stroke.is_some() {
        group = group
            .child(color(s, t, ColorTarget::Stroke))
            .child(pair().child(numeric(s, t, n, P::Stroke, "Width")));
    }
    group
}
fn shadow(s: &Studio, t: Theme, n: &Layer) -> El {
    let mut group = section("shadow").child(
        heading(t, "Drop shadow").child(
            t.button(
                "toggle-shadow",
                "Toggle shadow",
                if n.shadow.is_some() {
                    &i::MINUS
                } else {
                    &i::PLUS
                },
            )
            .size(23., 23.)
            .on_press(|s: &mut Studio| {
                s.change("Shadow", |n| {
                    n.shadow = n.shadow.is_none().then(Shadow::default)
                })
            }),
        ),
    );
    if n.shadow.is_some() {
        group = group
            .child(color(s, t, ColorTarget::Shadow))
            .child(
                pair()
                    .child(numeric(s, t, n, P::ShadowX, "X"))
                    .child(numeric(s, t, n, P::ShadowY, "Y")),
            )
            .child(
                pair()
                    .child(numeric(s, t, n, P::Blur, "Blur"))
                    .child(numeric(s, t, n, P::ShadowOpacity, "Alpha")),
            );
    }
    group
}
fn export(s: &Studio, t: Theme) -> El {
    let name = if s.exporting {
        "Exporting…"
    } else if s.scene().selection.is_empty() {
        "Export page"
    } else {
        "Export selection"
    };
    let scale = choice(
        t,
        "export-scale",
        s.export_scale,
        [0.5, 1., 1.5, 2., 3., 4.]
            .into_iter()
            .map(|v| (v, format!("{v}×")))
            .collect(),
        |s, v| s.export_scale = v,
    );
    let format = choice(
        t,
        "export-format",
        s.export_format,
        crate::files::Format::ALL
            .into_iter()
            .map(|v| (v, v.name().into()))
            .collect(),
        |s, v| s.export_format = v,
    );
    let mut group = section("export")
        .child(heading(t, "Export"))
        .child(pair().child(scale).child(format));
    if s.export_format == crate::files::Format::Svg
        && s.page().children.iter().any(product::is_garment)
    {
        group = group.child(t.caption("SVG includes flat print artwork only.").wrap());
    }
    group.child(
        t.action("export-art", name, false)
            .w_full()
            .disabled(s.exporting)
            .on_press(Studio::export),
    )
}
