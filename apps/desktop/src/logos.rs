use crate::{dialogs, icons as i, paint::Painter, state::Studio, theme::*};
use canvas_core::{Id, Kind, Layer, Point};
use rune::{
    El, FileDialogOptions, PopupItem, PopupMenu, TextEdit, TextStyle, Tx, col, el, row, text_input,
};

pub struct Draft {
    source: Option<Id>,
    family: TextEdit,
    variant: TextEdit,
}

impl Studio {
    fn begin_logo(&mut self, source: Option<Id>, tx: &mut Tx) {
        let existing = source.and_then(|id| self.doc().logo_variant(id));
        let name = existing.map(|(l, _)| l.name.clone()).unwrap_or_else(|| {
            self.scene()
                .primary()
                .map_or_else(String::new, |n| n.name.clone())
        });
        let variant = existing.map_or("Primary", |(_, v)| v.name.as_str());
        self.logo = Some(Draft {
            source,
            family: TextEdit::new(&name),
            variant: TextEdit::new(variant),
        });
        tx.focus_when_shown("logo-family", true);
    }
    fn add_logo(&mut self, tx: &mut Tx) {
        let can_select = self.scene().editable() && self.scene().common_parent().is_some();
        let menu = PopupMenu::new()
            .item(PopupItem::new("selection", "From selection").enabled(can_select))
            .item(PopupItem::new("import", "Import logo…"));
        tx.popup_menu(
            menu,
            "add-logo",
            |s: &mut Studio, choice, tx| match choice {
                Some("selection") => {
                    let source = s
                        .scene()
                        .primary()
                        .filter(|n| {
                            s.scene().selection.len() == 1 && matches!(n.kind, Kind::Component)
                        })
                        .map(|n| n.id);
                    s.begin_logo(source, tx);
                }
                Some("import") => {
                    let options = FileDialogOptions {
                        title: "Import a logo".into(),
                        ..Default::default()
                    }
                    .filter("Logo", &["svg", "png", "jpg", "jpeg", "webp"]);
                    tx.open_file(
                        options,
                        |s: &mut Studio, result, tx: &mut Tx| match result {
                            Ok(Some(path)) => {
                                let at = s.editor.revision();
                                s.import_files(&[path], None);
                                if s.editor.revision() != at && s.error.is_none() {
                                    s.begin_logo(None, tx);
                                }
                            }
                            Err(e) => s.error = Some(e.to_string()),
                            _ => {}
                        },
                    );
                }
                _ => {}
            },
        );
    }
    fn save_logo(&mut self, tx: &mut Tx) {
        let Some(draft) = &self.logo else {
            return;
        };
        let family = draft.family.text.trim().to_owned();
        let variant = draft.variant.text.trim().to_owned();
        let source = draft.source;
        self.edit("Register logo", |s| {
            if let Some(source) = source {
                s.doc.register_logo(source, &family, &variant)?;
            } else {
                s.make_logo(&family, &variant)?;
            }
            Ok(())
        });
        if self.error.is_none() {
            self.logo = None;
            self.assets = true;
            tx.blur();
        }
    }
    fn place_logo(&mut self, source: Id) {
        let page = self.page();
        let selected = self.scene().primary();
        let mut parent = selected.map(|n| n.id);
        while let Some(id) = parent {
            if id != source
                && page.get(id).is_some_and(|n| matches!(n.kind, Kind::Frame))
                && page.editable(id)
            {
                break;
            }
            parent = page.parent(id).map(|n| n.id);
        }
        let center = self.camera(self.stage.size()).center;
        let parent = parent.unwrap_or(self.scene().page);
        let view = self.stage.size() / self.camera(self.stage.size()).zoom;
        self.edit("Place logo", |s| {
            let source_bounds = s.doc.get(source).ok_or("Missing variant.")?.bounds;
            let (origin, max) = if parent == s.page {
                (center, view * 0.4)
            } else {
                let size = s.page().get(parent).unwrap().bounds.size();
                (size * 0.5, size * 0.4)
            };
            let width = source_bounds
                .w
                .min(max.x)
                .min(max.y * source_bounds.w / source_bounds.h);
            let mut layer = s.doc.logo_instance(source, Point::ZERO, width)?;
            layer.bounds = canvas_core::Rect::centered(origin, layer.bounds.size());
            s.add(parent, layer)?;
            Ok(())
        });
    }
}
pub fn editor(s: &Studio, t: Theme, d: &Draft) -> El {
    let mut card = dialogs::card(t, "logo-editor", 408., true)
        .child(dialogs::title(
            t,
            if d.source.is_some() {
                "Logo variant"
            } else {
                "Add a logo"
            },
        ))
        .child(
            t.caption(
                "Each variant uses a component. Edit its source to update linked placements.",
            )
            .w_full()
            .wrap(),
        );
    let mut line = row()
        .w_full()
        .center_y()
        .child(t.title("Logo family"))
        .child(spacer());
    if !s.doc().logos.is_empty() {
        line = line.child(t.action("family-picker", "Use existing…", false).on_press(
            |s: &mut Studio, tx: &mut Tx| {
                let mut menu = PopupMenu::new();
                for l in &s.doc().logos {
                    menu = menu.item(PopupItem::new(l.id.to_string(), &l.name));
                }
                tx.popup_menu(menu, "family-picker", |s: &mut Studio, v, tx| {
                    if let Some(name) = v
                        .and_then(|v| v.parse().ok())
                        .and_then(|id| s.doc().logo(id))
                        .map(|l| l.name.clone())
                        && let Some(d) = &mut s.logo
                    {
                        d.family = TextEdit::new(&name);
                        tx.focus_when_shown("logo-variant", true);
                    }
                });
            },
        ));
    }
    let input = |field: &TextEdit, key: &'static str, name: &'static str, is_family: bool| {
        text_input(field, TextStyle::new(13., 455.))
            .key(key)
            .label(name)
            .placeholder(name, t.faint)
            .w_full()
            .h(34.)
            .px(9.)
            .single_line()
            .align_y(rune::Align::Center)
            .radius(8.)
            .color(t.text)
            .fill(t.field)
            .on_edit_opt(move |s: &mut Studio| {
                s.logo.as_mut().map(|d| {
                    if is_family {
                        &mut d.family
                    } else {
                        &mut d.variant
                    }
                })
            })
            .on_submit(move |s: &mut Studio, tx: &mut Tx| {
                if is_family {
                    tx.focus_when_shown("logo-variant", true);
                } else {
                    s.save_logo(tx);
                }
            })
    };
    card = card
        .child(line)
        .child(input(&d.family, "logo-family", "Logo family", true))
        .child(t.title("Variant"))
        .child(input(
            &d.variant,
            "logo-variant",
            "Horizontal, stacked, reversed…",
            false,
        ));
    let mut controls = dialogs::actions();
    if let Some(source) = d.source
        && s.doc().logo_variant(source).is_some()
    {
        controls = controls.child(
            t.action("unregister", "Remove from library", false)
                .on_press(move |s: &mut Studio, tx: &mut Tx| {
                    s.edit("Unregister logo", |scene| {
                        scene.doc.remove_logo_variant(source);
                        Ok(())
                    });
                    if s.error.is_none() {
                        s.logo = None;
                        tx.blur();
                    }
                }),
        );
    }
    dialogs::overlay(
        card.child(
            controls
                .child(spacer())
                .child(
                    t.action("cancel-logo", "Cancel", false)
                        .on_press(Studio::dismiss),
                )
                .child(
                    t.action("save-logo", "Save", true)
                        .disabled(
                            d.family.text.trim().is_empty() || d.variant.text.trim().is_empty(),
                        )
                        .on_press(Studio::save_logo),
                ),
        ),
    )
}

const ROW: RoundedRow = RoundedRow::new(40., 13.);
const TILE: f32 = 32.;
const ACTION: f32 = 24.;

fn preview(s: &Studio, t: Theme, n: &Layer) -> El {
    let bounds = n.visual_bounds();
    let zoom = (TILE - 6.) / bounds.w.max(bounds.h).max(1.);
    let painter = Painter {
        doc: s.doc(),
        images: &s.images,
        zoom,
        editing: None,
        artboard_shadows: false,
        flat: true,
        folds: false,
    };
    let origin = Point::new(TILE * 0.5, TILE * 0.5) - bounds.center() * zoom;
    let mut bright = false;
    n.visit(&mut |v| {
        if let Some(ink) = v.fill {
            bright |= canvas_core::lint::contrast(s.doc().rgb(ink), 0xffffff) < 1.5;
        }
    });
    ROW.square(el(), TILE)
        .key(format!("logo-preview-{}", n.id))
        .clip_rounded(ROW.inner_radius(TILE))
        .fill(if bright {
            rgb(0x43444e)
        } else if t.dark {
            rgb(0xe2e2e6)
        } else {
            t.field
        })
        .child(painter.layer(n, origin, false))
}

pub fn assets(s: &Studio, t: Theme) -> El {
    let mut section = section("logos").child(
        heading(t, "Logos").child(
            t.button("add-logo", "Add logo or variant", &i::PLUS)
                .on_press(Studio::add_logo),
        ),
    );
    if s.doc().logos.is_empty() {
        section = section.child(
            t.caption("Import artwork or select layers to create a linked logo.")
                .w_full()
                .wrap(),
        );
    }
    for l in &s.doc().logos {
        let mut family = col()
            .w_full()
            .gap(4.)
            .child(t.caption(&l.name).w_full().truncate());
        for v in &l.variants {
            let source = v.source;
            if let Some(n) = s.doc().get(source) {
                family = family.child(
                    ROW.row()
                        .key(format!("logo-{source}"))
                        .w_full()
                        .pl(ROW.inset(TILE))
                        .pr(ROW.inset(ACTION))
                        .gap(6.)
                        .hover(t.hover)
                        .role("button")
                        .label(&v.name)
                        .help("Show source component")
                        .on_press(move |s: &mut Studio| s.go_to_layer(source))
                        .child(preview(s, t, n))
                        .child(
                            label(&v.name, 12., 480., t.text)
                                .truncate()
                                .min_w(0.)
                                .shrink(),
                        )
                        .child(spacer())
                        .child(
                            ROW.square(
                                t.button(
                                    format!("edit-logo-{source}"),
                                    "Edit variant",
                                    &i::ELLIPSIS,
                                ),
                                ACTION,
                            )
                            .on_press(
                                move |s: &mut Studio, tx: &mut Tx| s.begin_logo(Some(source), tx),
                            ),
                        )
                        .child(
                            ROW.square(
                                t.button(
                                    format!("insert-logo-{source}"),
                                    "Place linked logo",
                                    &i::PLUS,
                                ),
                                ACTION,
                            )
                            .on_press(move |s: &mut Studio| s.place_logo(source)),
                        ),
                );
            }
        }
        section = section.child(family);
    }
    section
}

pub fn variant(s: &Studio, t: Theme, source: Id, id: Id) -> Option<El> {
    let (logo, _) = s.doc().logo_variant(source)?;
    let options = logo
        .variants
        .iter()
        .map(|v| (v.source, v.name.clone()))
        .collect();
    Some(
        col()
            .w_full()
            .gap(6.)
            .child(t.caption(&logo.name))
            .child(row().w_full().child(choice(
                t,
                "logo-choice",
                source,
                options,
                move |s, source| {
                    s.edit("Switch logo variant", |scene| {
                        scene.doc.switch_variant(id, source)
                    })
                },
            ))),
    )
}
