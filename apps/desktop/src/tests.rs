use super::*;
use canvas_core::{Document, Ink, Kind, Point, Product};
use rune::{CloseResponse, Env, Key, KeyEvent, Runtime, Tx};

fn app(s: Studio) -> Runtime<Studio> {
    let mut rt = Runtime::new(s, view, (1360., 860.), Env::new(false, 1.));
    frame(&mut rt);
    rt
}
fn frame(rt: &mut Runtime<Studio>) {
    rt.frame(0.02);
}
fn click(rt: &mut Runtime<Studio>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_move(x, y);
    frame(rt);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frame(rt);
}
fn drag(rt: &mut Runtime<Studio>, a: Point, b: Point) {
    rt.pointer_move(a.x, a.y);
    rt.pointer_down(a.x, a.y);
    frame(rt);
    rt.pointer_move(b.x, b.y);
    rt.pointer_up(b.x, b.y);
    frame(rt);
}
fn type_key(rt: &mut Runtime<Studio>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    frame(rt);
}
fn screen(s: &Studio, p: Point) -> Point {
    s.stage.origin() + s.camera(s.stage.size()).screen(p, s.stage.size())
}

#[test]
fn create_draw_undo_and_guard_close() {
    let mut rt = app(Studio::new(Document::new("Drawing")));
    click(&mut rt, "product-TShirt");
    assert_eq!(
        rt.state.scene().primary().unwrap().product,
        Some(Product::TShirt)
    );
    let id = rt.state.scene().primary().unwrap().id;
    click(&mut rt, "tool-Rectangle");
    assert_eq!(rt.state.tool, state::Tool::Rectangle);
    drag(&mut rt, Point::new(603., 312.), Point::new(706., 430.));
    let rect = rt.state.scene().primary().unwrap();
    assert_eq!(rect.kind, Kind::Rectangle);
    assert_eq!(rt.state.page().parent(rect.id).unwrap().id, id);
    assert!(rect.bounds.w > 100.);
    rt.update(|s: &mut Studio, tx: &mut Tx| assert_eq!(s.on_close(tx), CloseResponse::Defer));
    frame(&mut rt);
    click(&mut rt, "cancel");
    assert!(rt.state.confirm.is_none());
    click(&mut rt, "undo");
    assert!(rt.state.page().get(id).unwrap().children.is_empty());
    click(&mut rt, "undo");
    assert!(!rt.state.editor.dirty());
    click(&mut rt, "redo");
    assert!(rt.state.editor.dirty());
}

#[test]
fn select_in_layers_edit_dimensions_and_link_color() {
    let mut rt = app(Studio::default());
    let id = rt.state.page().children.last().unwrap().children[1].id;
    click(&mut rt, &format!("select-{id}"));
    assert_eq!(rt.state.scene().selection, [id]);
    click(&mut rt, "prop-Width");
    type_key(&mut rt, Key::Text("470".into()));
    type_key(&mut rt, Key::Enter);
    assert_eq!(rt.state.scene().primary().unwrap().bounds.w, 470.);
    rt.update(|_: &mut Studio, tx| tx.scroll_into_view("brand-color-2"));
    frame(&mut rt);
    click(&mut rt, "brand-color-2");
    assert_eq!(
        rt.state.scene().primary().unwrap().fill,
        Some(Ink::Swatch(2))
    );
}

#[test]
fn artwork_moves_as_a_layer_on_the_garment() {
    let mut rt = app(Studio::default());
    let page = rt.state.doc().pages[1].id;
    click(&mut rt, &format!("page-{page}"));
    let tee = rt.state.page().children.last().unwrap();
    let mark = &tee.children[1];
    let id = mark.id;
    let before = mark.bounds;
    let pt = (0..100)
        .map(|x| Point::new(before.x + before.w * x as f32 / 100., before.center().y))
        .find(|p| mark.contains(*p, 0.1))
        .unwrap();
    let a = screen(&rt.state, pt);
    drag(&mut rt, a, a + Point::new(21., 11.));
    assert_eq!(rt.state.scene().selection, [id]);
    assert!(rt.state.page().get(id).unwrap().bounds.x > before.x + 15.);
    click(&mut rt, "undo");
    assert_eq!(rt.state.page().get(id).unwrap().bounds, before);
}

#[test]
fn new_agent_tabs_keep_the_same_notes_when_pinned() {
    let mut rt = app(Studio::default());
    click(&mut rt, "add-agent");
    let id = rt.state.active.unwrap();
    assert!(rt.find("agent-summary").is_some());
    click(&mut rt, "reference-20");
    assert_eq!(rt.state.scene().primary().unwrap().name, "Poster");
    click(&mut rt, "toggle-summary");
    assert!(rt.find("agent-summary").is_none());
    click(&mut rt, "toggle-summary");
    click(&mut rt, "mode-Trainer");
    click(&mut rt, "agent-brief");
    type_key(&mut rt, Key::Text("Use the brand blue.".into()));
    click(&mut rt, "save-note");
    let agent = rt.state.doc().agent(id).unwrap();
    assert!(agent.trainer);
    assert_eq!(agent.notes[0].layer, Some(20));
    assert_eq!(agent.notes[0].text, "Use the brand blue.");
    click(&mut rt, "pin-agent");
    assert!(rt.state.active.is_none());
    assert_eq!(rt.state.pinned, Some(id));
    assert!(rt.find("agent-summary").is_none());
    assert!(rt.find("agent-rules").is_none());
    assert!(rt.find("agent-guide").is_none());
    click(&mut rt, "mode-Designer");
    assert!(!rt.state.doc().agent(id).unwrap().trainer);
    click(&mut rt, "expand-agent");
    assert_eq!(rt.state.active, Some(id));
    assert!(rt.state.pinned.is_none());
    let doc = rt.state.doc();
    assert_eq!(
        Document::from_bytes(&doc.to_bytes().unwrap()).unwrap(),
        *doc
    );
}
#[test]
fn post_reply_resolve_and_reopen_a_pin() {
    let mut rt = app(Studio::default());
    click(&mut rt, "tool-Comment");
    assert_eq!(rt.state.tool, state::Tool::Comment);
    let p = screen(&rt.state, Point::new(207., 460.));
    rt.pointer_down(p.x, p.y);
    rt.pointer_up(p.x, p.y);
    frame(&mut rt);
    assert!(rt.state.comment.is_some());
    type_key(
        &mut rt,
        Key::Text("Leave more space around this mark.".into()),
    );
    click(&mut rt, "post-comment");
    assert!(rt.state.comment.is_none());
    let (agent, note, pin) = rt.state.doc().comments().next().unwrap();
    assert_eq!(note.text, "Leave more space around this mark.");
    assert_eq!(
        rt.state.page().get(pin.anchor.layer.unwrap()).unwrap().name,
        "Orbit"
    );
    let (agent, id) = (agent.id, pin.id);
    click(&mut rt, &format!("pin-{id}"));
    type_key(&mut rt, Key::Text("Another 16 pixels.".into()));
    click(&mut rt, "post-comment");
    assert_eq!(
        rt.state.doc().comments().next().unwrap().2.replies[0].text,
        "Another 16 pixels."
    );
    click(&mut rt, &format!("pin-{id}"));
    click(&mut rt, "resolve-thread");
    assert!(rt.find(&format!("pin-{id}")).is_none());
    click(&mut rt, &format!("agent-tab-{agent}"));
    click(&mut rt, &format!("show-pin-{id}"));
    assert_eq!(rt.state.comment.as_ref().unwrap().thread, Some(id));
    click(&mut rt, "resolve-thread");
    assert!(rt.find(&format!("pin-{id}")).is_some());
    assert_eq!(
        Document::from_bytes(&rt.state.doc().to_bytes().unwrap()).unwrap(),
        *rt.state.doc()
    );
}
#[test]
fn turn_pin_into_a_repeatable_rule_and_undo_both_changes() {
    let mut s = Studio::default();
    let tee = s.doc().pages[1].children.last().unwrap();
    let caption = tee.children.last().unwrap();
    let point = caption.bounds.center();
    let caption_id = caption.id;
    let anchor = canvas_core::Anchor::at(&s.doc().pages[1], point, 0.);
    let original = s.doc().design_md.clone();
    let text = "Keep this caption at least 32 px.".to_owned();
    let agent = s.editor.scene.doc.add_agent("Guide".into(), true, 7);
    s.editor
        .scene
        .doc
        .comment(agent, anchor, text.clone())
        .unwrap();
    let mut rt = app(s);
    rt.update(|s: &mut Studio, tx| s.open_bot(agent, tx));
    frame(&mut rt);
    click(&mut rt, "teach-0");
    assert!(rt.state.rule.is_some());
    click(&mut rt, "save-rule");
    let rule = rt.state.doc().rules.last().unwrap();
    assert_eq!(rule.spec.product, Some(Product::TShirt));
    assert_eq!(rule.spec.layer.as_deref(), Some("Caption"));
    let report = rt.state.doc().evaluate(rule, None);
    assert_eq!(report.checked, 1);
    assert_eq!(report.findings[0].layer, caption_id);
    assert!(rt.state.doc().design_md.contains(&text));
    assert!(rt.state.checks);
    let id = rule.id;
    click(&mut rt, "undo");
    assert_eq!(rt.state.doc().design_md, original);
    assert!(!rt.state.doc().rules.iter().any(|r| r.id == id));
}

#[test]
fn simple_svg_keeps_curves_and_layers_but_no_external_files() {
    let layer=crate::import::svg(br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="80"><g transform="translate(4 6)"><path fill="#ffaa77" d="M0 0Q20 0 20 20L0 20Z"/><circle cx="40" cy="25" r="4"/></g></svg>"##).unwrap();
    assert_eq!(layer.children.len(), 2);
    let curve = &layer.children[0];
    assert_eq!(curve.fill, Some(Ink::Rgb(0xffaa77)));
    assert_eq!(curve.bounds.origin(), Point::new(4., 6.));
    let Kind::Vector { paths } = &curve.kind else {
        panic!()
    };
    assert!(paths[0].closed);
    assert_ne!(paths[0].vertices[0].at, paths[0].vertices[0].outgoing);
    let external=crate::import::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="128" height="128"><image width="128" height="128" xlink:href="apps/web/public/materials/tee.png"/></svg>"#);
    assert!(external.is_err());
}
#[test]
fn references_keep_the_draft_and_switch_page_without_editing_the_document() {
    let mut rt = app(Studio::default());
    click(&mut rt, "add-agent");
    let key = rt.state.active.unwrap();
    click(&mut rt, "agent-brief");
    type_key(&mut rt, Key::Text("Move the logo".into()));
    let page = &rt.state.doc().pages[1];
    let page_id = page.id;
    let product = page.children[0].id;
    let before = rt.state.doc().clone();
    rt.state.pick_reference(product);
    assert_eq!(rt.state.scene().primary().unwrap().id, product);
    assert_eq!(rt.state.page().id, page_id);
    rt.state.pick_reference(page_id);
    assert!(rt.state.scene().primary().is_none());
    assert_eq!(rt.state.doc(), &before);
    assert_eq!(
        rt.state
            .bots
            .iter()
            .find(|b| b.id == key)
            .unwrap()
            .brief
            .text,
        "Move the logo"
    );
    frame(&mut rt);
    click(&mut rt, "reference-preview");
    assert_eq!(rt.state.active, None);
    assert_eq!(rt.state.page().id, page_id);
}
fn check_inset(rt: &Runtime<Studio>, parent: &str, key: &str, left: bool) {
    let nodes = rt.elements();
    let find = |id: &str| {
        nodes
            .iter()
            .find(|e| e.key.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("Missing {id}"))
    };
    let row = find(parent);
    let child = find(key);
    let [x, y, w, h] = row.rect;
    let [a, b, width, height] = child.rect;
    let gap = b - y;
    assert!(gap > 0., "{parent}: {key} touches an edge");
    for difference in [
        width - height,
        (y + h - b - height) - gap,
        if left {
            a - x - gap
        } else {
            x + w - a - width - gap
        },
        row.radius - child.radius - gap,
    ] {
        assert!(
            difference.abs() < 0.01,
            "{parent} {:?} vs {key} {:?}: {difference}",
            row.rect,
            child.rect
        );
    }
}

#[test]
fn nested_icon_highlights_are_square_concentric_and_evenly_inset() {
    for size in [(852., 540.), (1360., 860.)] {
        let s = Studio {
            assets: true,
            ..Default::default()
        };
        let source = s.doc().logos[0].variants[0].source;
        let mut rt = Runtime::new(s, view, size, Env::new(true, 2.));
        frame(&mut rt);
        let plus = format!("insert-logo-{source}");
        let (x, y) = rt.find(&plus).unwrap();
        rt.pointer_move(x, y);
        frame(&mut rt);
        let row = format!("logo-{source}");
        check_inset(&rt, &row, &format!("logo-preview-{source}"), true);
        check_inset(&rt, &row, &plus, false);
        check_inset(&rt, "tools", "control-Select", true);
        check_inset(&rt, "tools", "control-Comment", false);
        check_inset(&rt, "zoom", "zoom-out", true);
        check_inset(&rt, "zoom", "zoom-in", false);
        for tool in ["Frame", "Rectangle", "Pen"] {
            let nodes = rt.elements();
            let rect = |key: &str| {
                nodes
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [x, y, w, h] = rect(&format!("tool-{tool}"));
            let [a, b, u, v] = rect(&format!("more-{tool}"));
            let group = rect(&format!("control-{tool}"));
            assert_eq!((a, b, v), (x + w, y, h));
            assert_eq!(group, [x, y, w + u, h]);
            assert!(u > 0. && u < w);
        }
        click(&mut rt, "add-agent");
        let id = rt.state.active.unwrap();
        check_inset(
            &rt,
            &format!("agent-tab-{id}"),
            &format!("close-tab-{id}"),
            false,
        );
        check_inset(&rt, "agent-role", "mode-Designer", true);
        check_inset(&rt, "agent-role", "mode-Trainer", false);
        for k in ["mode-Trainer", "mode-Designer"] {
            click(&mut rt, k);
            assert_eq!(
                rt.state.doc().agent(id).unwrap().trainer,
                k == "mode-Trainer"
            );
        }
    }
}
#[test]
fn hovered_layer_actions_stay_square_when_one_or_both_are_visible() {
    for (size, scale) in [((852., 540.), 1.), ((1360., 860.), 2.)] {
        let mut s = Studio::default();
        s.switch_page(s.doc().pages[1].id);
        let caption = s
            .page()
            .children
            .iter()
            .find(|n| n.product == Some(Product::TShirt))
            .unwrap()
            .children
            .iter()
            .find(|n| n.name == "Caption")
            .unwrap()
            .id;
        let mut rt = Runtime::new(s, view, size, Env::new(true, scale));
        frame(&mut rt);
        let row = format!("item-{caption}");
        let eye = format!("toggle-{caption}-true");
        let lock = format!("toggle-{caption}-false");
        let (x, y) = rt.find(&row).unwrap();
        rt.pointer_move(x, y);
        frame(&mut rt);
        for key in [&eye, &lock] {
            let (a, b) = rt.find(key).unwrap();
            rt.pointer_move(a, b);
            frame(&mut rt);
            check_inset(&rt, &row, &eye, false);
            let nodes = rt.elements();
            let rect = |key: &str| {
                nodes
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [u, v, w, h] = rect(&lock);
            let [r, t, m, n] = rect(&eye);
            assert_eq!((w, h, v), (m, n, t));
            assert!(u + w <= r);
            click(&mut rt, key);
            let layer = rt.state.doc().get(caption).unwrap();
            assert_eq!((layer.locked, layer.hidden), (key == &lock, key == &eye));
            rt.pointer_move(552., 120.);
            frame(&mut rt);
            check_inset(&rt, &row, &eye, false);
            assert_eq!(
                rt.find(key),
                Some((a, b)),
                "An action moved under the pointer"
            );
            click(&mut rt, key);
            let layer = rt.state.doc().get(caption).unwrap();
            assert!(
                !layer.locked && !layer.hidden,
                "{size:?} failed to toggle {key} back. hidden={} locked={}",
                layer.hidden,
                layer.locked
            );
        }
    }
}
#[test]
fn product_rows_balance_icon_and_dimension_margins() {
    for (size, scale) in [((852., 540.), 1.), ((1360., 860.), 2.)] {
        let mut rt = Runtime::new(Studio::default(), view, size, Env::new(true, scale));
        frame(&mut rt);
        let nodes = rt.elements();
        let rect = |key: String| {
            nodes
                .iter()
                .find(|n| n.key.as_ref() == Some(&key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };
        for p in Product::ALL {
            let [x, y, w, h] = rect(format!("product-{p:?}"));
            let [ix, iy, iw, ih] = rect(format!("product-icon-{p:?}"));
            assert_eq!(iw, ih);
            assert_eq!(ix - x, iy - y);
            assert_eq!(ix - x, y + h - iy - ih);
            let [tx, ty, tw, th] = rect(format!("product-size-{p:?}"));
            let trailing = x + w - tx - tw;
            assert!(
                (trailing - 10.).abs() < 0.02,
                "{p:?} dimensions have {trailing} pt margin"
            );
            assert!((ty + th / 2. - y - h / 2.).abs() <= 1.);
            assert!(tx > ix + iw);
        }
    }
}
fn bounds(rt: &Runtime<Studio>, key: &str) -> [f32; 4] {
    rt.elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("Missing {key}"))
        .rect
}

fn drop_pin(rt: &mut Runtime<Studio>) {
    click(rt, "tool-Comment");
    let p = screen(&rt.state, Point::new(207., 460.));
    rt.pointer_down(p.x, p.y);
    rt.pointer_up(p.x, p.y);
    frame(rt);
}

#[test]
fn comment_padding_and_recent_recipient_survive_tab_changes() {
    let mut rt = app(Studio::default());
    assert_eq!(rt.state.comment_recipient(), None);
    click(&mut rt, "add-agent");
    let first = rt.state.active.unwrap();
    click(&mut rt, "pin-agent");
    click(&mut rt, "add-agent");
    let second = rt.state.active.unwrap();
    click(&mut rt, "canvas-tab");
    assert_eq!(rt.state.pinned, Some(first));
    drop_pin(&mut rt);
    assert_eq!(rt.state.comment.as_ref().unwrap().agent, Some(second));
    let [x, y, w, h] = bounds(&rt, "comment-box");
    let [a, _, width, _] = bounds(&rt, "comment-text");
    let [_, b, _, _] = bounds(&rt, "comment-agent");
    let [u, v, sw, sh] = bounds(&rt, "post-comment");
    for inset in [
        a - x,
        x + w - a - width,
        b - y,
        x + w - u - sw,
        y + h - v - sh,
    ] {
        assert!((inset - 12.).abs() < 0.01, "unexpected inset {inset}");
    }
    type_key(&mut rt, Key::Text("Review this mark".into()));
    click(&mut rt, "post-comment");
    let (owner, _, thread) = rt.state.doc().comments().next().unwrap();
    assert_eq!(owner.id, second);
    let pin = thread.id;
    click(&mut rt, &format!("agent-tab-{first}"));
    click(&mut rt, &format!("close-tab-{first}"));
    click(&mut rt, "canvas-tab");
    // An automatically activated adjacent tab counts as the active agent.
    click(&mut rt, &format!("close-tab-{second}"));
    assert_eq!(rt.state.comment_recipient(), Some(second));
    rt.update(|s, tx| s.open_bot(first, tx));
    frame(&mut rt);
    click(&mut rt, "canvas-tab");
    assert_eq!(rt.state.comment_recipient(), Some(first));
    click(&mut rt, &format!("pin-{pin}"));
    assert_eq!(rt.state.comment.as_ref().unwrap().agent, Some(second));
    click(&mut rt, "close-comment");
    drop_pin(&mut rt);
    assert_eq!(rt.state.comment.as_ref().unwrap().agent, Some(second));
}

#[test]
fn conversation_keeps_user_bubbles_and_plain_answers_separate() {
    for pip in [false, true] {
        let mut s = Studio::default();
        demo_messages(&mut s, pip);
        s.editor.scene.doc.agents.last_mut().unwrap().notes[0].text =
            "Wrap this feedback across multiple lines. ".repeat(5);
        let rt = app(s);
        for i in [0, 1] {
            let [x, y, w, h] = bounds(&rt, &format!("note-{i}"));
            let [a, b, bw, bh] = bounds(&rt, &format!("user-{i}"));
            let [_, cy, _, ch] = bounds(&rt, &format!("message-actions-{i}"));
            let [u, v, rw, rh] = bounds(&rt, &format!("answer-{i}"));
            assert!(
                (a + bw - x - w).abs() < 1. && bw <= w * 0.87,
                "bubble bounds: {a} {bw} in {x} {w}"
            );
            assert!(b >= y && b + bh <= cy && cy + ch < v);
            assert!((u - x).abs() < 1. && (rw - w).abs() < 1. && v + rh <= y + h + 1.);
            if i == 0 {
                assert!(bh > 42.);
            } else {
                assert!(bw < w * 0.7);
            }
        }
    }
}
#[test]
fn tab_strip_uses_one_height_and_corner_radius() {
    for (size, scale) in [((852., 540.), 1.), ((1360., 860.), 2.)] {
        let mut rt = Runtime::new(Studio::default(), view, size, Env::new(true, scale));
        frame(&mut rt);
        let check = |rt: &Runtime<Studio>, other: Option<&str>| {
            let nodes = rt.elements();
            let get = |key: &str| {
                nodes
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
            };
            let tab = get("canvas-tab");
            for key in ["add-agent"].into_iter().chain(other) {
                let button = get(key);
                let [_, y, w, h] = button.rect;
                assert_eq!(
                    (y, h, button.radius),
                    (tab.rect[1], tab.rect[3], tab.radius),
                    "{key}"
                );
                if !key.starts_with("agent-tab-") {
                    assert_eq!(w, h);
                }
            }
        };
        check(&rt, None);
        click(&mut rt, "add-agent");
        let id = rt.state.active.unwrap();
        check(&rt, Some(&format!("agent-tab-{id}")));
        click(&mut rt, &format!("close-tab-{id}"));
        check(&rt, Some("agent-menu"));
        rt.update(|s, tx| {
            s.editor.scene.doc.name =
                "A very long project name for the festival and all its designs".into();
            for _ in 0..12 {
                s.new_bot(tx);
            }
            s.set_tab(None, tx);
        });
        frame(&mut rt);
        check(&rt, Some("agent-menu"));
        let [plus_x, _, plus_w, _] = bounds(&rt, "add-agent");
        let [name_x, _, name_w, _] = bounds(&rt, "file-menu");
        let [sync_x, _, _, _] = bounds(&rt, "cloud");
        let [export_x, _, export_w, _] = bounds(&rt, "export");
        assert!(plus_x + plus_w < name_x && name_x + name_w < sync_x);
        assert!(
            export_x + export_w <= size.0 - 12.,
            "clipped title bar at {}: {}",
            size.0,
            export_x + export_w
        );
    }
}
#[test]
fn deck_edits_and_presents_in_order() {
    let mut rt = app(Studio::new(Document::new("Slides")));
    click(&mut rt, "product-Deck");
    let first = rt.state.scene().primary().unwrap().id;
    click(&mut rt, "new-surface");
    let second = rt.state.scene().primary().unwrap().id;
    assert_ne!(first, second);
    click(&mut rt, "earlier");
    click(&mut rt, "present");
    assert_eq!(rt.state.presenting.unwrap().1, second);
    click(&mut rt, "next");
    assert_eq!(rt.state.presenting.unwrap().1, first);
    rt.update(|s, tx| {
        assert!(s.capture(
            &KeyEvent {
                key: Key::Escape,
                mods: Default::default()
            },
            tx
        ))
    });
    assert!(rt.state.presenting.is_none());
}
