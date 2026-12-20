use canvas_core::{
    Document, Editor, Kind, Layer, Point, Product, Rect,
    lint::{Check, RuleSpec, SpaceUnit},
};

fn mark(name: &str, w: f32, h: f32) -> Layer {
    let mut source = Layer::new(Kind::Component, Rect::new(0., 0., w, h)).named(name);
    source
        .children
        .push(Layer::new(Kind::Rectangle, Rect::new(0., 0., w, h)));
    source
}

fn example() -> (Document, u64, u64, u64, u64) {
    let mut d = Document::new("Marks");
    let first = d.insert(1, mark("Primary", 120., 40.)).unwrap();
    let alternate = d.insert(1, mark("Stacked", 100., 100.)).unwrap();
    let logo = d.register_logo(first, "AC", "Primary").unwrap();
    assert_eq!(d.register_logo(alternate, "AC", "Stacked").unwrap(), logo);
    let mut frame = Product::Poster.frame(Point::new(500., 0.));
    frame
        .children
        .push(Layer::new(Kind::Rectangle, Rect::new(0., 0., 1200., 1800.)));
    frame
        .children
        .push(d.logo_instance(first, Point::new(80., 60.), 180.).unwrap());
    let product = d.insert(1, frame).unwrap();
    let instance = d.get(product).unwrap().children[1].id;
    d.validate().unwrap();
    (d, logo, product, instance, alternate)
}

#[test]
fn logo_variant_swap_retains_center_width_and_live_source() {
    let (mut doc, _, _, id, source) = example();
    let old = doc.get(id).unwrap().bounds;
    doc.switch_variant(id, source).unwrap();
    let n = doc.get(id).unwrap();
    assert_eq!(n.bounds.center(), old.center());
    assert_eq!(n.bounds.w, old.w);
    assert_eq!(n.bounds.h, old.w);
    doc.get_mut(source).unwrap().children[0].name = "Changed".into();
    let resolved = doc.resolved_instance(doc.get(id).unwrap()).unwrap();
    assert_eq!(resolved.children[0].name, "Changed");
    assert_eq!(Document::from_bytes(&doc.to_bytes().unwrap()).unwrap(), doc);
}

#[test]
fn clear_space_tracks_nested_neighbours_hidden_layers_background_and_edges() {
    let (mut doc, logo, frame, id, _) = example();
    let mut spec = RuleSpec::new(Check::LogoClearSpace {
        logo: Some(logo),
        unit: SpaceUnit::Height,
        value: 0.5,
    });
    spec.product = Some(Product::Poster);
    doc.add_rule(spec).unwrap();
    assert!(doc.lint()[0].passed());
    let mut group = Layer::new(Kind::Group, Rect::new(260., 50., 300., 100.));
    group
        .children
        .push(Layer::new(Kind::Rectangle, Rect::new(30., 20., 20., 20.)).named("Caption"));
    let g = doc.insert(frame, group).unwrap();
    assert!(doc.lint()[0].passed());
    doc.get_mut(g).unwrap().bounds.x -= 1.;
    let report = &doc.lint()[0];
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].layer, id);
    assert!(report.findings[0].actual.contains("Caption"));
    doc.get_mut(g).unwrap().hidden = true;
    assert!(doc.lint()[0].passed());
    doc.get_mut(id).unwrap().bounds.y = 29.;
    assert_eq!(doc.lint()[0].findings.len(), 1);
    doc.get_mut(id).unwrap().bounds.h = 50.;
    assert!(doc.lint()[0].passed());
}

#[test]
fn width_ratio_and_required_logo_are_distinct_rules() {
    let (mut doc, logo, _, id, _) = example();
    for check in [
        Check::LogoWidth {
            logo: Some(logo),
            px: 200.,
        },
        Check::LogoProportions { logo: None },
        Check::RequiredLogo { logo: Some(logo) },
    ] {
        let mut spec = RuleSpec::new(check);
        spec.product = Some(Product::Poster);
        doc.add_rule(spec).unwrap();
    }
    let lint = doc.lint();
    assert_eq!(lint[0].findings.len(), 1);
    assert!(lint[1].passed() && lint[2].passed());
    doc.get_mut(id).unwrap().bounds.w += 30.;
    assert!(doc.lint()[0].passed());
    assert_eq!(doc.lint()[1].findings.len(), 1);
    doc.get_mut(id).unwrap().hidden = true;
    assert_eq!(doc.lint()[2].findings.len(), 1);
}

#[test]
fn creating_a_logo_and_undoing_does_not_change_the_artwork() {
    let mut doc = Document::new("Project");
    let id = doc
        .insert(1, Layer::new(Kind::Ellipse, Rect::new(31., 27., 111., 90.)))
        .unwrap();
    let original = doc.clone();
    let mut e = Editor::new(doc);
    e.scene.select(id, false);
    e.edit("Make logo", |s| s.make_logo("Signal", "Icon").map(|_| ()))
        .unwrap();
    assert_eq!(e.scene.doc.logos.len(), 1);
    assert!(e.edit("Delete", |s| s.delete()).is_err());
    assert_eq!(
        e.scene.page().world(id).unwrap(),
        original.pages[0].world(id).unwrap()
    );
    e.undo();
    assert_eq!(e.scene.doc, original);
}
#[test]
fn exceptions_are_scoped_to_one_rule_and_layer_and_survive_undo_and_reload() {
    let (mut doc, logo, frame, instance, _) = example();
    let size = doc
        .add_rule(RuleSpec::new(Check::LogoWidth {
            logo: Some(logo),
            px: 240.,
        }))
        .unwrap();
    let spacing = doc
        .add_rule(RuleSpec::new(Check::LogoClearSpace {
            logo: None,
            unit: SpaceUnit::Pixels,
            value: 100.,
        }))
        .unwrap();
    let mut editor = Editor::new(doc);
    editor.scene.select(instance, false);
    editor
        .edit("Ignore here", |s| {
            s.doc
                .ignore_here(size, instance, "  Small sponsor credit  ".into())
        })
        .unwrap();
    let reports = editor.scene.doc.lint();
    assert_eq!(reports[0].ignored[0].reason, "Small sponsor credit");
    assert_eq!(reports[0].findings.len(), 0);
    assert!(!reports[0].passed());
    assert_eq!(reports[1].findings[0].rule, spacing);
    assert_eq!(reports[1].findings[0].layer, instance);
    assert_eq!(
        editor
            .scene
            .doc
            .evaluate_raw(&editor.scene.doc.rules[0], Some(frame))
            .findings
            .len(),
        1
    );
    assert_eq!(
        Document::from_bytes(&editor.scene.doc.to_bytes().unwrap()).unwrap(),
        editor.scene.doc
    );
    editor
        .edit("Duplicate", |s| s.duplicate(Point::new(300., 0.)))
        .unwrap();
    let after = &editor.scene.doc.lint()[0];
    assert_eq!(after.findings.len(), 1);
    assert_ne!(after.findings[0].layer, instance);
    assert_eq!(after.ignored.len(), 1);
    editor.undo();
    editor.undo();
    assert!(editor.scene.doc.exceptions.is_empty());
    editor.redo();
    assert_eq!(editor.scene.doc.exceptions.len(), 1);
    editor
        .edit("Restore", |s| {
            s.doc.restore_check(size, instance);
            Ok(())
        })
        .unwrap();
    assert_eq!(editor.scene.doc.lint()[0].findings.len(), 1);
    editor.undo();
    editor.edit("Remove", |s| s.delete()).unwrap();
    assert!(editor.scene.doc.exceptions.is_empty());
    editor.undo();
    editor
        .apply_batch(
            "Change rule",
            [canvas_core::Edit::UpdateRule {
                id: size,
                spec: RuleSpec::new(Check::LogoWidth {
                    logo: None,
                    px: 260.,
                }),
            }],
        )
        .unwrap();
    assert!(editor.scene.doc.exceptions.is_empty());
    assert_eq!(editor.scene.doc.lint()[0].findings.len(), 1);
}

#[test]
fn a_missing_logo_can_be_intentional_on_just_one_product() {
    let (mut doc, logo, original, _, _) = example();
    let mut spec = RuleSpec::new(Check::RequiredLogo { logo: Some(logo) });
    spec.product = Some(Product::Poster);
    let id = doc.add_rule(spec).unwrap();
    let first = doc
        .insert(1, Product::Poster.frame(Point::new(1800., 0.)))
        .unwrap();
    let second = doc
        .insert(1, Product::Poster.frame(Point::new(3100., 0.)))
        .unwrap();
    assert!(doc.ignore_here(id, original, String::new()).is_err());
    doc.ignore_here(id, first, "Teaser".into()).unwrap();
    doc.ignore_here(id, first, "Unbranded teaser".into())
        .unwrap();
    let report = &doc.lint()[0];
    assert_eq!(report.checked, 3);
    assert_eq!(report.ignored.len(), 1);
    assert_eq!(report.ignored[0].reason, "Unbranded teaser");
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].layer, second);
    assert_eq!(doc.exceptions.len(), 1);
    doc.validate().unwrap();
}
