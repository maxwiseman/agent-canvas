use canvas_core::{lint::*, training::*, *};

fn project() -> (Editor, Lesson) {
    let doc = example::festival();
    let example = doc.pages[1].children.last().unwrap().id;
    let mut rule = RuleSpec::new(Check::MinimumText { px: 32. });
    rule.product = Some(Product::TShirt);
    rule.layer = Some("Caption".into());
    (
        Editor::new(doc),
        Lesson {
            example,
            feedback: "Make the small print larger.".into(),
            brief: "Create the next shirt.".into(),
            rule,
        },
    )
}
fn attempt(e: &Editor, lesson: &Lesson, size: f32) -> Attempt {
    let mut design = e.scene.doc.get(lesson.example).unwrap().clone();
    let caption = design.children.last_mut().unwrap();
    let Kind::Text(t) = &mut caption.kind else {
        panic!()
    };
    t.size = size;
    Attempt {
        guide: format!("Use size {size}."),
        design,
    }
}

#[test]
fn only_a_reproduced_and_fixed_regression_is_verified() {
    let (mut e, lesson) = project();
    let before = e.scene.clone();
    let mut irrelevant = lesson.clone();
    irrelevant.rule.layer = Some("Doesn't exist".into());
    let unverified = e
        .replay(&irrelevant, vec![attempt(&e, &lesson, 56.)])
        .unwrap();
    assert!(unverified.accepted.is_none() && unverified.review.is_some());
    e.undo();
    let failed = attempt(&e, &lesson, 30.);
    let mut missing = attempt(&e, &lesson, 36.);
    missing.design.children.pop();
    let mut off_brand = attempt(&e, &lesson, 36.);
    off_brand.design.fill = Some(Ink::Rgb(0x010203));
    let accepted = attempt(&e, &lesson, 32.);
    let later = attempt(&e, &lesson, 40.);
    let result = e
        .replay(&lesson, vec![failed, missing, off_brand, accepted, later])
        .unwrap();
    assert_eq!(result.original.findings.len(), 1);
    assert_eq!(result.attempts.len(), 3);
    assert_eq!(result.attempts[1].target.checked, 0);
    assert!(!result.attempts[1].passed);
    assert!(result.attempts[2].target.passed());
    assert!(result.attempts[2].passed);
    assert!(
        result.attempts[2]
            .other_rules
            .iter()
            .any(|r| !r.findings.is_empty())
    );
    let output = result.accepted.unwrap();
    assert_ne!(output, lesson.example);
    assert_eq!(e.scene.selection, [output]);
    assert_eq!(e.scene.page().children.len(), 3);
    assert_eq!(e.scene.doc.design_md, "Use size 36.");
    assert_eq!(
        e.scene.doc.get(lesson.example),
        before.doc.get(lesson.example)
    );
    assert_eq!(e.scene.doc.rules.last().unwrap().spec, lesson.rule);
    e.undo();
    assert_eq!(before, e.scene);
    assert!(!e.dirty());
}

#[test]
fn exhausted_trials_retain_the_latest_draft_for_review_and_preserve_the_original() {
    let (mut e, lesson) = project();
    let before = e.scene.clone();
    let run = e
        .replay(
            &lesson,
            vec![attempt(&e, &lesson, 26.), attempt(&e, &lesson, 28.)],
        )
        .unwrap();
    assert!(run.accepted.is_none());
    assert_eq!(run.attempts.len(), 2);
    assert!(e.scene.doc.get(run.review.unwrap()).is_some());
    assert_eq!(
        e.scene.doc.get(lesson.example),
        before.doc.get(lesson.example)
    );
    e.undo();
    assert_eq!(before, e.scene);
    assert!(e.undo_label().is_none());
}

#[test]
fn property_rule_and_guide_are_an_atomic_agent_edit() {
    let (mut e, _) = project();
    let batch = r##"[
        {"op":"set_design_guide","markdown":"Use 700 for the wordmark."},
        {"op":"add_rule","spec":{"check":{"kind":"property","property":"font_weight","test":"equal","value":700},"layer":"Wordmark","product":"poster"}}
    ]"##;
    let edits: Vec<Edit> = serde_json::from_str(batch).unwrap();
    e.apply_batch("Learn", edits).unwrap();
    let result = e.scene.doc.lint().pop().unwrap();
    assert!(result.passed());
    assert_eq!(result.checked, 1);
    let before = e.scene.clone();
    let mut spec = RuleSpec::new(Check::Contrast { ratio: 40. });
    spec.product = Some(Product::Poster);
    assert!(
        e.apply_batch(
            "Invalid",
            [
                Edit::SetDesignGuide {
                    markdown: "Replace it".into()
                },
                Edit::AddRule { spec }
            ]
        )
        .is_err()
    );
    assert_eq!(e.scene, before);
    e.undo();
    assert_eq!(e.scene.doc, example::festival());
}

#[test]
fn unknown_backgrounds_are_inconclusive_not_passes() {
    let mut doc = Document::new("Contrast");
    let frame = doc.insert(1, Product::Social.frame(Point::ZERO)).unwrap();
    let bg = doc
        .insert(
            frame,
            Layer::new(Kind::Rectangle, Rect::new(0., 0., 500., 240.)),
        )
        .unwrap();
    let text = doc
        .insert(
            frame,
            Layer::new(
                Kind::Text(Typography::new("Mark", 32.)),
                Rect::new(8., 8., 100., 80.),
            ),
        )
        .unwrap();
    let rule = Rule {
        id: 55,
        enabled: true,
        spec: RuleSpec::new(Check::Contrast { ratio: 4.5 }),
    };
    assert!(doc.evaluate(&rule, Some(frame)).passed());
    doc.get_mut(bg).unwrap().opacity = 0.5;
    let skipped = doc.evaluate(&rule, Some(text));
    assert_eq!(skipped.skipped, 1);
    assert!(!skipped.passed());
    assert!((contrast(0, 0xffffff) - 21.).abs() < 0.001);
}

#[test]
fn pinned_feedback_is_stable_through_resize_rotation_deletion_and_reload() {
    let mut e = Editor::new(Document::new("Review"));
    let frame = e
        .scene
        .doc
        .insert(1, Product::Poster.frame(Point::new(100., 50.)))
        .unwrap();
    let id = e
        .scene
        .doc
        .insert(
            frame,
            Layer::new(Kind::Rectangle, Rect::new(10., 30., 200., 100.)),
        )
        .unwrap();
    let who = e.scene.doc.add_agent("Pip".into(), true, 7);
    let p = Point::new(160., 130.);
    e.apply_batch(
        "Comment",
        [Edit::Comment {
            agent: who,
            page: 1,
            point: p,
            text: "Here".into(),
        }],
    )
    .unwrap();
    let pin = e.scene.doc.comments().next().unwrap().2;
    let comment = pin.id;
    assert_eq!(pin.anchor.uv, Point::new(0.25, 0.5));
    e.edit("Transform", |s| {
        let n = s.doc.get_mut(id).unwrap();
        n.bounds = Rect::new(50., 70., 400., 120.);
        n.rotation = 90.;
        Ok(())
    })
    .unwrap();
    let position = |e: &Editor| {
        e.scene
            .doc
            .comments()
            .next()
            .unwrap()
            .2
            .anchor
            .position(e.scene.page())
            .unwrap()
    };
    assert_eq!(position(&e), Point::new(350., 80.));
    e.apply_batch(
        "Agent reply",
        [
            Edit::Reply {
                id: comment,
                text: "Updated.".into(),
            },
            Edit::ResolveComment {
                id: comment,
                resolved: true,
            },
        ],
    )
    .unwrap();
    let pin = e.scene.doc.comments().next().unwrap().2;
    assert!(pin.resolved && pin.replies[0].from_agent);
    e.apply_batch("Remove layer", [Edit::Remove { id }])
        .unwrap();
    assert_eq!(position(&e), Point::new(350., 80.));
    assert_eq!(e.scene.doc.comments().next().unwrap().2.anchor.layer, None);
    e.undo();
    assert_eq!(
        e.scene.doc.comments().next().unwrap().2.anchor.layer,
        Some(id)
    );
    assert_eq!(
        Document::from_bytes(&e.scene.doc.to_bytes().unwrap()).unwrap(),
        e.scene.doc
    );
}

#[test]
fn empty_canvas_pins_are_page_specific_and_do_not_enter_svg() {
    let mut doc = example::festival();
    let a = doc.add_agent("Pip".into(), false, 0);
    let pt = Point::new(-25., -40.);
    let anchor = Anchor::at(&doc.pages[0], pt, 0.);
    assert!(anchor.layer.is_none());
    assert_eq!(anchor.position(&doc.pages[0]), Some(pt));
    assert!(anchor.position(&doc.pages[1]).is_none());
    doc.comment(a, anchor, "Private review notes".into())
        .unwrap();
    let artwork = Scene::new(doc.clone()).artwork().unwrap();
    assert!(!artwork.svg(&doc, 1.).contains("Private review"));
}
#[test]
fn qualitative_feedback_updates_the_guide_without_claiming_verification() {
    let (mut editor, mut lesson) = project();
    lesson.rule = RuleSpec::new(Check::Review {
        instruction: "Keep sponsor copy understated.".into(),
    });
    let draft = attempt(&editor, &lesson, 33.);
    let run = editor
        .replay(&lesson, vec![draft, attempt(&editor, &lesson, 40.)])
        .unwrap();
    assert!(!run.reproduced);
    assert_eq!(run.attempts.len(), 1);
    assert!(run.review.is_some() && run.accepted.is_none());
    assert_eq!(editor.scene.doc.design_md, "Use size 33.");
    assert_eq!(editor.scene.doc.rules.last().unwrap().spec, lesson.rule);
}
