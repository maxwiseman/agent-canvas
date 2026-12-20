//! A chat reference is the same page or layer the next prompt targets.
use crate::{commands::Command, icons as i, paint::Painter, state::Studio, theme::*};
use canvas_core::{Id, Layer, Point};
use rune::{El, PopupItem, PopupMenu, Tx, col, el, icon, row};

fn menu<'a>(
    mut list: PopupMenu,
    layers: impl Iterator<Item = &'a Layer>,
    selected: Id,
) -> PopupMenu {
    for n in layers.filter(|n| !n.hidden) {
        if n.children.iter().any(|child| !child.hidden) {
            let items = PopupMenu::new()
                .item(
                    PopupItem::new(n.id.to_string(), format!("Use {}", n.name))
                        .checked(selected == n.id),
                )
                .separator();
            list = list.submenu(&n.name, menu(items, n.children.iter(), selected));
        } else {
            list = list.item(PopupItem::new(n.id.to_string(), &n.name).checked(selected == n.id));
        }
    }
    list
}
impl Studio {
    pub fn pick_reference(&mut self, id: Id) {
        let Some(page) = self
            .doc()
            .pages
            .iter()
            .find(|p| p.get(id).is_some())
            .map(|p| p.id)
        else {
            return;
        };
        if self.scene().page != page {
            self.switch_page(page);
        }
        self.select(id, false);
        if self.pinned.is_some() {
            self.fit(id != page);
        }
    }
    fn references(&mut self, anchor: &'static str, tx: &mut Tx) {
        let page = self.page();
        let selected = self.scene().primary().unwrap_or(page).id;
        let mut items = PopupMenu::new().item(
            PopupItem::new(page.id.to_string(), format!("Entire page · {}", page.name))
                .checked(page.id == selected),
        );
        if page.children.iter().any(|n| !n.hidden) {
            items = items.separator();
            items = menu(items, page.children.iter(), selected);
        }
        if self.doc().pages.len() > 1 {
            items = items.separator().submenu(
                "Other pages",
                menu(
                    PopupMenu::new(),
                    self.doc().pages.iter().filter(|p| p.id != page.id),
                    selected,
                ),
            );
        }
        tx.popup_menu(items, anchor, |s: &mut Studio, item, tx| {
            if let Some(id) = item.and_then(|v| v.parse().ok()) {
                s.pick_reference(id);
            }
            tx.focus_when_shown("agent-brief", false);
        });
    }
}
pub fn picker(s: &Studio, t: Theme, pip: bool) -> El {
    let (context, glyph, kind) = match s.scene().primary() {
        Some(layer) => (layer, &i::LAYERS, "Layer"),
        None => (s.page(), &i::PAGE, "Page"),
    };
    let desc = format!("Change context · {kind} · {}", context.name);
    row()
        .key("agent-context")
        .role("button")
        .focusable(true)
        .center_y()
        .gap(5.)
        .h(28.)
        .px(8.)
        .max_w(if pip { 146. } else { 240. })
        .min_w(0.)
        .shrink()
        .radius(8.)
        .continuous_corners()
        .hover(t.hover)
        .press(t.down)
        .label(desc.clone())
        .help(desc)
        .on_press(|s: &mut Studio, tx: &mut Tx| s.references("agent-context", tx))
        .child(icon(glyph, 14.).color(t.dim))
        .child(t.caption(&context.name).shrink().min_w(0.).truncate())
        .child(icon(&i::DOWN, 11.).color(t.dim))
}

fn preview(s: &Studio, t: Theme, w: f32, h: f32) -> El {
    let focus = s.scene().primary();
    let mut pane = el()
        .size(w, h)
        .radius(10.)
        .clip_rounded(10.)
        .fill(t.canvas)
        .border(1., t.line)
        .center()
        .key("reference-preview")
        .role("button")
        .focusable(true)
        .label("Show reference on canvas")
        .help("Show reference on canvas")
        .on_press(|s: &mut Studio, tx: &mut Tx| {
            s.set_tab(None, tx);
            s.fit(s.scene().primary().is_some());
        });
    let Some(bounds) = focus
        .map(Layer::visual_bounds)
        .or_else(|| s.page().content_bounds())
    else {
        return pane.child(t.caption("Empty page"));
    };
    let zoom = ((w - 28.) / bounds.w.max(1.))
        .min((h - 28.) / bounds.h.max(1.))
        .min(4.);
    let painter = Painter {
        doc: s.doc(),
        images: &s.images,
        zoom,
        editing: None,
        artboard_shadows: true,
        flat: s.flat,
        folds: s.folds,
    };
    let origin = Point::new(w, h) * 0.5 - bounds.center() * zoom;
    if let Some(n) = focus {
        pane = pane.child(painter.layer(n, origin, true));
    } else {
        for layer in s.page().children.iter().filter(|n| !n.hidden) {
            pane = pane.child(painter.layer(layer, origin, true));
        }
    }
    pane
}

pub fn sidebar(s: &Studio, t: Theme, w: f32, h: f32) -> El {
    let layer = s.scene().primary();
    let current = layer.unwrap_or_else(|| s.page());
    let glyph = if layer.is_some() {
        &i::LAYERS
    } else {
        &i::PAGE
    };
    let reports = s.doc().lint();
    let flagged: usize = reports.iter().map(|r| r.findings.len()).sum();
    let rules = if flagged > 0 {
        format!("{flagged} flagged")
    } else {
        format!("{}", s.doc().rules.len())
    };
    let mut body = scroll("summary-sections").px(17.).gap(10.).pt(12.).pb(18.);
    body = body
        .child(t.caption("Reference"))
        .child(preview(s, t, w - 35., (h * 0.22).clamp(132., 190.)))
        .child(
            row()
                .w_full()
                .h(28.)
                .center_y()
                .gap(7.)
                .child(icon(glyph, 15.).color(t.dim))
                .child(
                    label(&current.name, 13., 520., t.text)
                        .shrink()
                        .min_w(0.)
                        .truncate(),
                )
                .child(spacer())
                .child(
                    t.button("switch-reference", "Change reference", &i::DOWN)
                        .on_press(|s: &mut Studio, tx: &mut Tx| {
                            s.references("switch-reference", tx)
                        }),
                ),
        );
    if let Some(n) = layer {
        body = body.child(t.caption(format!(
            "{}  ·  {:.0} × {:.0}",
            n.product.map_or_else(|| n.kind.name(), |p| p.name()),
            n.bounds.w,
            n.bounds.h
        )));
    } else {
        for n in current
            .children
            .iter()
            .filter(|n| !n.hidden && n.product.is_some())
            .take(5)
        {
            let id = n.id;
            body = body.child(
                row()
                    .w_full()
                    .h(28.)
                    .pl(7.)
                    .pr(9.)
                    .gap(7.)
                    .center_y()
                    .radius(7.)
                    .continuous_corners()
                    .hover(t.hover)
                    .key(format!("reference-{id}"))
                    .role("button")
                    .label(format!("Use {}", n.name))
                    .focusable(true)
                    .on_press(move |s: &mut Studio| s.pick_reference(id))
                    .child(icon(&i::FRAME, 14.).color(t.faint))
                    .child(t.caption(&n.name).min_w(0.).shrink().truncate())
                    .child(spacer())
                    .child(t.caption(format!("{:.0} × {:.0}", n.bounds.w, n.bounds.h))),
            );
        }
    }
    body = body
        .child(el().h(8.))
        .child(t.rule())
        .child(el().h(4.))
        .child(t.caption("Brand"));
    for (key, name, symbol, cmd) in [
        ("summary-guide", "Design guide", &i::GUIDE, Command::Guide),
        (
            "summary-rules",
            "Brand rules",
            &i::CHECKLIST,
            Command::Checks,
        ),
    ] {
        let mut action = row()
            .key(key)
            .w_full()
            .h(32.)
            .center_y()
            .gap(9.)
            .radius(8.)
            .continuous_corners()
            .hover(t.hover)
            .px(8.)
            .focusable(true)
            .role("button")
            .label(name)
            .on_press(move |s: &mut Studio, tx: &mut Tx| s.run(cmd, tx))
            .child(icon(symbol, 16.).color(t.dim))
            .child(label(name, 13., 490., t.text))
            .child(spacer());
        if key == "summary-rules" {
            action = action.child(t.caption(&rules));
        }
        body = body.child(action.child(icon(&i::RIGHT, 12.).color(t.faint)));
    }
    row()
        .key("agent-summary")
        .size(w, h)
        .child(el().w(1.).h_full().fill(t.line))
        .child(
            col()
                .grow(1.)
                .h_full()
                .min_w(0.)
                .child(
                    row()
                        .w_full()
                        .h(55.)
                        .center_y()
                        .px(17.)
                        .child(label("Summary", 14., 580., t.text)),
                )
                .child(body),
        )
}
