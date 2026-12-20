use super::interaction::{Gesture, HANDLES};
use super::{Camera, Field, Studio, Theme, Tool, label, number, paint};
use canvas_core::{Contour, Kind, Layer, Point, Rect};
use paint::{Painter, rgb};
use rune::{Color, El, LineCap, PointerButton, Shape, TextStyle, Tx, canvas, el, row};

fn dots(c: Camera, size: Point, t: Theme) -> El {
    let mut step = 32. * c.zoom;
    while step < 18. {
        step *= 2.;
    }
    while step > 36. {
        step *= 0.5;
    }
    let origin = c.origin(size);
    let mut shape = Shape::new();
    let mut y = origin.y.rem_euclid(step);
    while y < size.y {
        let mut x = origin.x.rem_euclid(step);
        while x < size.x {
            shape = shape.rect([x.round(), y.round(), 1.1, 1.1], t.grid);
            x += step;
        }
        y += step;
    }
    canvas(shape).absolute(0., 0.).w_full().h_full()
}

pub fn surface(s: &Studio, bounds: Rect, t: Theme) -> El {
    let size = bounds.size();
    let c = s.camera(size);
    let origin = c.origin(size);
    let mut stage = el()
        .key("viewport")
        .role("group")
        .label("Design canvas")
        .size(size.x, size.y)
        .fill(t.canvas)
        .clip_rounded(0.)
        .cursor(s.stage_cursor())
        .instant_changes()
        .on_layout(move |s: &mut Studio, _| s.stage = bounds)
        .pointer_buttons([PointerButton::Middle])
        .on_drag(Studio::drag_canvas)
        .on_pointer_move_local(|s: &mut Studio, e, tx| {
            let p = Point::new(e.x, e.y);
            let before = s.stage_cursor();
            let old = s.hover;
            s.pointer = Some(p);
            s.hover = if s.drag.is_none() && !s.space && s.tool == Tool::Select && s.nodes.is_none()
            {
                s.hit(p, tx.mods().cmd)
            } else {
                None
            };
            if before == s.stage_cursor() && s.hover == old && s.path.is_empty() {
                tx.live_only();
            } else {
                tx.instant();
            }
        })
        .on_hover_change(|s: &mut Studio, over, tx| {
            if !over {
                s.hover = None;
                s.pointer = None;
                tx.instant();
            }
        })
        .on_wheel(move |s: &mut Studio, e, tx| {
            if s.drag.is_some() {
                return true;
            }
            if e.mods.cmd || e.mods.ctrl || e.notch {
                s.zoom((e.dy * 0.006).exp(), Some(Point::new(e.x, e.y)));
            } else {
                let mut cam = s.camera(size);
                cam.center = cam.center - Point::new(e.dx, e.dy) / cam.zoom;
                s.camera = Some(cam);
                s.hover = None;
            }
            tx.instant();
            true
        })
        .on_magnify(|s: &mut Studio, e, tx| {
            if s.drag.is_none() {
                s.zoom(1. + e.delta, Some(Point::new(e.x, e.y)));
            }
            tx.instant();
            true
        })
        .on_smart_magnify(|s: &mut Studio, x, y, tx| {
            if s.camera.is_none()
                && let Some(id) = s.hit(Point::new(x, y), false)
            {
                s.select(id, false);
                s.fit(true);
            } else {
                s.fit(false);
            }
            tx.instant();
            true
        })
        .on_secondary_press_local(|s: &mut Studio, p, tx| {
            s.finish_field(true);
            if let Some(id) = s.hit(Point::new(p.x, p.y), false)
                && !s.scene().selection.contains(&id)
            {
                s.select(id, false);
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            s.context_menu(p.window(), tx);
            #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
            tx.instant();
        });
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    {
        stage = stage.on_drop_files(Studio::drop_files);
    }
    if s.grid {
        stage = stage.child(dots(c, size, t));
    }
    let editing = s.field.as_ref().and_then(|e| match e.field {
        Field::Text(id) => Some(id),
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
        _ => None,
    });
    let painter = Painter {
        doc: s.doc(),
        images: &s.images,
        zoom: c.zoom,
        editing,
        artboard_shadows: true,
        flat: s.flat,
        folds: s.folds,
    };
    let visible = Rect::new(0., 0., size.x, size.y).outset(60.);
    for n in &s.page().children {
        if n.hidden || !c.rect(n.visual_bounds(), size).intersects(visible) {
            continue;
        }
        stage = stage.child(painter.layer(n, origin, true));
        let b = c.rect(n.bounds, size);
        if n.kind.frame() && b.w > 18. {
            let selected = s.scene().selection.contains(&n.id) || s.hover == Some(n.id);
            let fg = if selected {
                t.accent
            } else if matches!(n.kind, Kind::Component) {
                t.component
            } else {
                t.dim
            };
            let mut title = row()
                .absolute(b.x, b.y - 24.)
                .w(b.w)
                .h(21.)
                .center_y()
                .gap(5.)
                .child(label(&n.name, 11.5, 530., fg).shrink().min_w(0.).truncate());
            if b.w > 168. && selected {
                title = title.child(el().grow(1.)).child(label(
                    format!("{} × {}", number(n.bounds.w), number(n.bounds.h)),
                    11.,
                    450.,
                    t.faint,
                ));
            }
            stage = stage.child(title);
        }
    }
    if let Some(id) = s.hover_row.or(s.hover)
        && !s.scene().selection.contains(&id)
        && let Some(n) = s.page().get(id)
        && !n.hidden
        && !n.locked
        && s.drag.is_none()
    {
        let b = c.rect(s.page().world(id).unwrap(), size);
        stage = stage.child(outline(b, n.rotation, t.accent.alpha(0.88), 1.));
    }
    if let Some(id) = s.nodes
        && let Some(n) = s.page().get(id)
    {
        stage = stage.child(nodes(s, n, c, size, t));
    } else if let Some(b) = s.scene().bounds() {
        stage = stage.child(selection(s, b, c, size, t));
    }
    if let Some(id) = editing
        && let Some(n) = s.page().get(id)
        && let Kind::Text(text) = &n.kind
    {
        let r = c.rect(s.page().world(id).unwrap(), size);
        let color = n.fill.map_or(t.text, |ink| rgb(s.doc().rgb(ink)));
        stage = stage.child(
            inline_text(s, paint::font(text, c.zoom), color)
                .absolute(r.x, r.y)
                .size(r.w.max(25.), r.h.max(12.))
                .rotate(n.rotation.to_radians())
                .align(paint::alignment(text.align))
                .no_focus_ring(),
        );
    }
    if let Some(Gesture::Marquee { rect, .. }) = &s.drag {
        let b = c.rect(*rect, size);
        stage = stage.child(outline(b, 0., t.accent, 1.).fill(t.accent.alpha(0.09)));
    }
    if !s.guides.is_empty() {
        let mut shape = Shape::new();
        for guide in &s.guides {
            shape = shape.line(
                c.screen(guide.a, size).array(),
                c.screen(guide.b, size).array(),
                1.,
                LineCap::Butt,
                rgb(0xff4069),
            );
        }
        stage = stage.child(overlay(shape));
    }
    if !s.path.is_empty() || matches!(s.drag, Some(Gesture::Pencil { .. })) {
        stage = stage.child(draft(s, t, c, size));
    }
    stage
}

fn overlay(shape: Shape) -> El {
    canvas(shape).absolute(0., 0.).w_full().h_full()
}
fn outline(b: Rect, angle: f32, color: Color, width: f32) -> El {
    el().absolute(b.x, b.y)
        .size(b.w, b.h)
        .border(width, color)
        .rotate(angle.to_radians())
        .instant_changes()
}
fn selection(s: &Studio, b: Rect, c: Camera, size: Point, t: Theme) -> El {
    let r = c.rect(b, size);
    let mut group = el().key("selection").absolute(0., 0.).w_full().h_full();
    let many = s.scene().selection.len() > 1;
    let color = if s
        .scene()
        .primary()
        .is_some_and(|n| matches!(n.kind, Kind::Component | Kind::Instance { .. }))
    {
        t.component
    } else {
        t.accent
    };
    let angle = s.angle();
    for id in &s.scene().selection {
        if let Some(layer) = s.page().get(*id)
            && !layer.hidden
        {
            let b = c.rect(s.page().world(*id).unwrap(), size);
            if many {
                group = group.child(outline(b, layer.rotation, color.alpha(0.6), 1.));
            }
        }
    }
    group = group.child(outline(r, angle, color, 1.5));
    if s.scene().editable() && s.tool == Tool::Select && s.field.is_none() {
        for h in HANDLES {
            if h.x == 0 && r.w < 56. || h.y == 0 && r.h < 56. {
                continue;
            }
            let p = h.point(r).at(r.center(), angle);
            group = group.child(
                el().absolute(p.x - 3.5, p.y - 3.5)
                    .size(7., 7.)
                    .radius(1.3)
                    .fill(Color::WHITE)
                    .border(1.25, color)
                    .rotate(angle.to_radians()),
            );
        }
        if s.rotatable() {
            let anchor = Point::new(r.center().x, r.y);
            let dot = (anchor - Point::new(0., 22.)).at(r.center(), angle);
            group = group
                .child(overlay(Shape::new().line(
                    anchor.at(r.center(), angle).array(),
                    dot.array(),
                    1.,
                    LineCap::Round,
                    color,
                )))
                .child(
                    el().absolute(dot.x - 4., dot.y - 4.)
                        .size(8., 8.)
                        .radius(4.)
                        .fill(Color::WHITE)
                        .border(1.4, color),
                );
        }
        let caption = format!("{} × {}", number(b.w), number(b.h));
        let w = caption.chars().count() as f32 * 6.4 + 14.;
        let at = Point::new(r.center().x - w * 0.5, r.rotated(angle).bottom() + 10.);
        group = group.child(
            el().absolute(at.x, at.y)
                .size(w, 19.)
                .radius(5.)
                .center()
                .fill(color)
                .child(label(caption, 10.5, 560., Color::WHITE)),
        );
    }
    group
}

fn nodes(s: &Studio, n: &Layer, c: Camera, size: Point, t: Theme) -> El {
    let Kind::Vector { paths } = &n.kind else {
        return el();
    };
    let r = c.rect(s.page().world(n.id).unwrap(), size);
    let project = |p: Point| p.placed_in(r).at(r.center(), n.rotation);
    let mut shape = Shape::new();
    for (i, path) in paths.iter().enumerate() {
        let mut line = path.clone();
        line.map(project);
        let p = paint::path(&[line], Rect::new(0., 0., 1., 1.));
        shape = shape.stroke_path(&p, 1., LineCap::Round, t.accent);
        for (j, v) in path.vertices.iter().enumerate() {
            let a = project(v.at);
            let selected = s.node.is_some_and(|h| h.contour == i && h.index == j);
            if selected {
                for b in [v.incoming, v.outgoing] {
                    let q = project(b);
                    shape = shape
                        .line(a.array(), q.array(), 1., LineCap::Round, t.accent)
                        .line(q.array(), q.array(), 6., LineCap::Round, t.accent);
                }
            }
            shape = shape.rect([a.x - 3.5, a.y - 3.5, 7., 7.], t.accent);
            if !selected {
                shape = shape.rect([a.x - 2.25, a.y - 2.25, 4.5, 4.5], Color::WHITE);
            }
        }
    }
    overlay(shape)
}

fn draft(s: &Studio, t: Theme, c: Camera, size: Point) -> El {
    let screen = |p: Point| c.screen(p, size);
    let mut path = if let Some(Gesture::Pencil { points }) = &s.drag {
        Contour::polygon(points.iter().copied(), false)
    } else {
        Contour {
            vertices: s.path.clone(),
            closed: false,
        }
    };
    path.map(screen);
    if s.drag.is_none()
        && let Some(p) = s.pointer
    {
        path.vertices.push(canvas_core::Vertex::corner(p));
    }
    let p = paint::path(&[path], Rect::new(0., 0., 1., 1.));
    let mut shape = Shape::new().stroke_path(&p, 1.7, LineCap::Round, t.accent);
    for v in &s.path {
        let a = screen(v.at);
        shape = shape.rect([a.x - 3., a.y - 3., 6., 6.], t.accent);
        if v.incoming != v.outgoing {
            let (a, b) = (screen(v.incoming).array(), screen(v.outgoing).array());
            shape = shape
                .line(a, b, 1., LineCap::Round, t.accent)
                .line(a, a, 6., LineCap::Round, t.accent)
                .line(b, b, 6., LineCap::Round, t.accent);
        }
    }
    overlay(shape)
}

fn inline_text(s: &Studio, style: TextStyle, fg: Color) -> El {
    let edit = s.field.as_ref().unwrap();
    let field = edit.field;
    rune::text_input(&edit.buffer, style)
        .key("active-input")
        .label("Text")
        .color(fg)
        .on_edit_opt(move |s: &mut Studio| {
            s.field
                .as_mut()
                .filter(|e| e.field == field)
                .map(|e| &mut e.buffer)
        })
        .on_focus_change(move |s: &mut Studio, focused, tx: &mut Tx| {
            if !focused && s.field.as_ref().is_some_and(|e| e.field == field) {
                s.finish_field(true);
                tx.instant();
            }
        })
        .return_inserts_newline(true)
}
