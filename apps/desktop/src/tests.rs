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
    click(&mut rt, "agent-role-1");
    click(&mut rt, "agent-brief");
    type_key(&mut rt, Key::Text("Use the brand blue.".into()));
    click(&mut rt, "save-note");
    let agent = rt.state.doc().agent(id).unwrap();
    assert!(agent.trainer);
    assert_eq!(agent.notes[0].text, "Use the brand blue.");
    click(&mut rt, "pin-agent");
    assert!(rt.state.active.is_none());
    assert_eq!(rt.state.pinned, Some(id));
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
