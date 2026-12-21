//! Project rules are declarative and previewable. The same RuleSpec and Report
//! travel through the inspector, feedback composer, and headless agent interface.
use crate::{commands::Command, dialogs, icons as i, state::Studio, theme::*};
use canvas_core::{
    Document, Edit, Id, Kind, Product,
    lint::{Check, Comparison, Metric, Rule, RuleSpec, Severity, SpaceUnit},
};
use rune::{El, TextEdit, TextStyle, Tx, col, el, icon, row, text_input};

pub struct Draft {
    id: Option<Id>,
    kind: usize,
    logo: Option<Id>,
    unit: SpaceUnit,
    metric: Metric,
    test: Comparison,
    product: Option<Product>,
    severity: Severity,
    value: TextEdit,
    role: TextEdit,
    reason: TextEdit,
    teach: bool,
}

const TYPES: [&str; 17] = [
    "Minimum text size",
    "Use brand colors",
    "Link brand colors",
    "Typeface",
    "Text contrast",
    "Inside frame",
    "Edge clearance",
    "Required layer",
    "Product size",
    "Spacing step",
    "No empty text",
    "Layer property",
    "Logo clear space",
    "Minimum logo width",
    "Logo proportions",
    "Required logo",
    "Review guidance",
];

impl Draft {
    pub fn from_spec(id: Option<Id>, spec: RuleSpec) -> Self {
        let logo = spec.check.logo();
        let mut unit = SpaceUnit::Pixels;
        let mut metric = Metric::Width;
        let mut test = Comparison::AtLeast;
        let (kind, value) = match spec.check {
            Check::LogoClearSpace { value, unit: u, .. } => {
                unit = u;
                (12, value.to_string())
            }
            Check::LogoWidth { px, .. } => (13, px.to_string()),
            Check::LogoProportions { .. } => (14, String::new()),
            Check::RequiredLogo { .. } => (15, String::new()),
            Check::Review { instruction } => (16, instruction),
            Check::MinimumText { px } => (0, px.to_string()),
            Check::Palette => (1, String::new()),
            Check::LinkedColors => (2, String::new()),
            Check::Typeface { family } => (3, family),
            Check::Contrast { ratio } => (4, ratio.to_string()),
            Check::WithinFrame => (5, String::new()),
            Check::Inset { px } => (6, px.to_string()),
            Check::RequiredLayer { name } => (7, name),
            Check::ProductSize { width, height } => (8, format!("{width} × {height}")),
            Check::LayoutStep { px } => (9, px.to_string()),
            Check::NoEmptyText => (10, String::new()),
            Check::Property {
                property,
                test: cmp,
                value,
            } => {
                metric = property;
                test = cmp;
                (11, value.to_string())
            }
        };
        Self {
            id,
            kind,
            logo,
            unit,
            metric,
            test,
            product: spec.product,
            severity: spec.severity,
            value: TextEdit::new(value),
            role: TextEdit::new(spec.layer.unwrap_or_default()),
            reason: TextEdit::new(spec.rationale),
            teach: false,
        }
    }
    fn change_kind(&mut self, k: usize) {
        self.kind = k;
        self.value = TextEdit::new(match k {
            0 => "16",
            3 => "Helvetica Neue",
            4 => "4.5",
            6 => "24",
            7 => "Wordmark",
            8 => "1080 × 1080",
            9 => "8",
            11 => "32",
            12 => "24",
            13 => "80",
            _ => "",
        });
        if k == 7 || k == 8 || k >= 12 {
            self.role = TextEdit::new("");
        }
    }
    fn spec(&self) -> Option<RuleSpec> {
        let v = self.value.text.trim();
        let check = match self.kind {
            0 => Check::MinimumText {
                px: v.parse().ok()?,
            },
            1 => Check::Palette,
            2 => Check::LinkedColors,
            3 => Check::Typeface {
                family: v.to_owned(),
            },
            4 => Check::Contrast {
                ratio: v.parse().ok()?,
            },
            5 => Check::WithinFrame,
            6 => Check::Inset {
                px: v.parse().ok()?,
            },
            7 => Check::RequiredLayer { name: v.to_owned() },
            8 => {
                let (w, h) = v.split_once(['x', 'X', '×'])?;
                Check::ProductSize {
                    width: w.trim().parse().ok()?,
                    height: h.trim().parse().ok()?,
                }
            }
            9 => Check::LayoutStep {
                px: v.parse().ok()?,
            },
            10 => Check::NoEmptyText,
            11 => Check::Property {
                property: self.metric,
                test: self.test,
                value: v.parse().ok()?,
            },
            12 => Check::LogoClearSpace {
                logo: self.logo,
                value: v.parse().ok()?,
                unit: self.unit,
            },
            13 => Check::LogoWidth {
                logo: self.logo,
                px: v.parse().ok()?,
            },
            14 => Check::LogoProportions { logo: self.logo },
            15 => Check::RequiredLogo { logo: self.logo },
            16 => Check::Review {
                instruction: v.to_owned(),
            },
            _ => return None,
        };
        let role = self.role.text.trim();
        let spec = RuleSpec {
            check,
            product: self.product,
            severity: self.severity,
            layer: (!role.is_empty()).then(|| role.into()),
            rationale: self.reason.text.trim().into(),
        };
        spec.valid().then_some(spec)
    }
    /// Seed the form from the marked spot. The author can change all fields and
    /// sees how many observations the definition yields before saving.
    pub fn feedback(doc: &Document, text: &str, layer: Option<Id>) -> Self {
        let mut current = layer.and_then(|id| doc.get(id));
        let target = current;
        let mut product = None;
        while let Some(n) = current {
            if n.product.is_some() {
                product = n.product;
                break;
            }
            current = doc.parent(n.id);
        }
        let text = text.trim();
        let phrase = text.to_lowercase();
        let number = phrase
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .find_map(|s| s.trim_end_matches('.').parse::<f32>().ok());
        let has = |terms: &[&str]| terms.iter().any(|s| phrase.contains(s));
        let font = target.and_then(|n| {
            if let Kind::Text(t) = &n.kind {
                Some(t)
            } else {
                None
            }
        });
        let logo = target
            .and_then(|n| doc.logo_source(n))
            .and_then(|id| doc.logo_variant(id))
            .map(|(l, _)| l.id);
        let check = if (logo.is_some() || has(&["logo"]))
            && has(&["space", "padding", "margin", "around", "clearance"])
        {
            let unit = if has(&["height"]) {
                SpaceUnit::Height
            } else if has(&["width"]) {
                SpaceUnit::Width
            } else {
                SpaceUnit::Pixels
            };
            Check::LogoClearSpace {
                logo,
                value: number.unwrap_or(if unit == SpaceUnit::Pixels { 24. } else { 0.5 }),
                unit,
            }
        } else if has(&["contrast"]) {
            Check::Contrast {
                ratio: number.unwrap_or(4.5),
            }
        } else if has(&["margin", "edge", "clearance", "around", "inset"]) {
            Check::Inset {
                px: number.unwrap_or(24.),
            }
        } else if has(&["padding", "gap", "spacing"]) {
            Check::LayoutStep {
                px: number.unwrap_or(8.),
            }
        } else if has(&["swatch", "linked", "token"]) {
            Check::LinkedColors
        } else if has(&["color", "colour", "palette"]) {
            Check::Palette
        } else if has(&["typeface", "font family"]) {
            Check::Typeface {
                family: font.map_or_else(|| "Helvetica Neue".into(), |t| t.family.clone()),
            }
        } else if has(&["width", "height", "weight", "radius", "opacity"]) {
            let property = if has(&["width"]) {
                Metric::Width
            } else if has(&["height"]) {
                Metric::Height
            } else if has(&["weight"]) {
                Metric::FontWeight
            } else if has(&["radius"]) {
                Metric::Radius
            } else {
                Metric::Opacity
            };
            let test = if has(&["at most", "maximum", "no more"]) {
                Comparison::AtMost
            } else if has(&["minimum", "at least"]) {
                Comparison::AtLeast
            } else {
                Comparison::Equal
            };
            Check::Property {
                property,
                test,
                value: number
                    .or_else(|| target.and_then(|n| property.measure(n)))
                    .unwrap_or(0.),
            }
        } else if font.is_some() || has(&["text", "type", "font", "readable"]) {
            Check::MinimumText {
                px: number.or_else(|| font.map(|f| f.size)).unwrap_or(16.),
            }
        } else {
            Check::WithinFrame
        };
        let mut spec = RuleSpec::new(check);
        spec.rationale = text.to_owned();
        spec.product = product;
        spec.layer = target
            .filter(|n| !matches!(n.kind, Kind::Page) && n.product.is_none())
            .map(|n| n.name.clone());
        if matches!(spec.check, Check::LogoClearSpace { .. }) {
            spec.layer = None;
        }
        let mut draft = Self::from_spec(None, spec);
        draft.teach = true;
        draft
    }
}

impl Studio {
    pub fn rule_from_note(&mut self, agent: Id, index: usize, tx: &mut Tx) {
        if let Some(n) = self.doc().agent(agent).and_then(|a| a.notes.get(index)) {
            self.rule = Some(Draft::feedback(self.doc(), &n.text, n.layer));
            self.comment = None;
            tx.blur();
            tx.instant();
        }
    }
    fn commit_rule(&mut self, tx: &mut Tx) {
        let Some(draft) = self.rule.as_ref() else {
            return;
        };
        let Some(spec) = draft.spec() else {
            return;
        };
        let (id, teach) = (draft.id, draft.teach);
        let teaching = spec.rationale.clone();
        let edit = if let Some(id) = id {
            Edit::UpdateRule { id, spec }
        } else {
            Edit::AddRule { spec }
        };
        self.edit("Save project rule", |s| {
            s.apply(edit)?;
            if teach
                && !teaching.is_empty()
                && !s
                    .doc
                    .design_md
                    .lines()
                    .any(|l| l.trim_start_matches("- ") == teaching)
            {
                let mut markdown = s.doc.design_md.trim_end().to_owned();
                if !markdown.contains("## Feedback") {
                    markdown.push_str("\n\n## Feedback\n");
                }
                markdown.push_str(&format!("\n- {teaching}"));
                s.apply(Edit::SetDesignGuide { markdown })?;
            }
            Ok(())
        });
        if self.error.is_none() {
            self.rule = None;
            self.run(Command::Checks, tx);
            if let Some(id) = id.or_else(|| self.doc().rules.last().map(|r| r.id)) {
                tx.scroll_into_view(format!("rule-{id}"));
            }
        }
    }
}

fn edit(
    t: Theme,
    buffer: &TextEdit,
    key: &'static str,
    name: &'static str,
    access: fn(&mut Draft) -> &mut TextEdit,
) -> El {
    text_input(buffer, TextStyle::new(12.5, 455.))
        .key(key)
        .label(name)
        .placeholder(name, t.faint)
        .w(0.)
        .grow(1.)
        .min_w(0.)
        .h(30.)
        .px(9.)
        .single_line()
        .align_y(rune::Align::Center)
        .fill(t.field)
        .color(t.text)
        .radius(7.)
        .on_edit_opt(move |s: &mut Studio| s.rule.as_mut().map(access))
        .on_submit(Studio::commit_rule)
}
pub fn editor(s: &Studio, t: Theme, d: &Draft) -> El {
    let form = |name: &str| {
        row()
            .w_full()
            .h(31.)
            .center_y()
            .gap(8.)
            .child(t.caption(name).w(84.))
    };
    let value_name = match d.kind {
        0 | 6 | 9 => "Pixels",
        3 => "Font family",
        4 => "Ratio",
        7 => "Name",
        8 => "Width × height",
        11 | 12 => "Value",
        13 => "Pixels",
        16 => "Instruction",
        _ => "",
    };
    let mut card = dialogs::card(t, "rule-editor", 444., true)
        .gap(10.)
        .child(dialogs::title(
            t,
            if d.id.is_some() {
                "Edit project rule"
            } else {
                "New project rule"
            },
        ))
        .child(
            form("Check").child(choice(
                t,
                "rule-kind",
                d.kind,
                TYPES
                    .into_iter()
                    .enumerate()
                    .map(|(j, l)| (j, l.to_owned()))
                    .collect(),
                |s, j| s.rule.as_mut().unwrap().change_kind(j),
            )),
        );
    if d.kind == 11 {
        card = card.child(
            form("Property")
                .child(choice(
                    t,
                    "rule-metric",
                    d.metric,
                    Metric::ALL
                        .into_iter()
                        .map(|m| (m, m.label().into()))
                        .collect(),
                    |s, v| s.rule.as_mut().unwrap().metric = v,
                ))
                .child(choice(
                    t,
                    "rule-test",
                    d.test,
                    vec![
                        (Comparison::AtLeast, "At least".into()),
                        (Comparison::AtMost, "At most".into()),
                        (Comparison::Equal, "Equal to".into()),
                    ],
                    |s, v| s.rule.as_mut().unwrap().test = v,
                )),
        );
    }
    if (12..=15).contains(&d.kind) {
        let choices = std::iter::once((None, "All logos".into()))
            .chain(s.doc().logos.iter().map(|l| (Some(l.id), l.name.clone())))
            .collect();
        card = card.child(
            form("Logo").child(choice(t, "rule-logo", d.logo, choices, |s, v| {
                s.rule.as_mut().unwrap().logo = v
            })),
        );
        if d.kind == 12 {
            let units = [SpaceUnit::Pixels, SpaceUnit::Height, SpaceUnit::Width]
                .into_iter()
                .map(|u| (u, u.label().into()))
                .collect();
            card = card.child(
                form("Unit").child(choice(t, "rule-unit", d.unit, units, |s, v| {
                    s.rule.as_mut().unwrap().unit = v
                })),
            );
        }
    }
    if !value_name.is_empty() {
        card =
            card.child(
                form(value_name).child(edit(t, &d.value, "rule-value", value_name, |d| {
                    &mut d.value
                })),
            );
    }
    let products = std::iter::once((None, "All products".into()))
        .chain(Product::ALL.into_iter().map(|p| (Some(p), p.name().into())))
        .collect();
    card = card.child(form("Product").child(choice(
        t,
        "rule-product",
        d.product,
        products,
        |s, v| s.rule.as_mut().unwrap().product = v,
    )));
    if d.kind != 7 && d.kind != 8 && !(12..=15).contains(&d.kind) {
        card = card.child(form("Layer name").child(edit(
            t,
            &d.role,
            "rule-layer",
            "All matching layers",
            |d| &mut d.role,
        )));
    }
    card = card
        .child(form("Severity").child(choice(
            t,
            "rule-severity",
            d.severity,
            vec![
                (Severity::Error, "Error".into()),
                (Severity::Warning, "Warning".into()),
            ],
            |s, v| s.rule.as_mut().unwrap().severity = v,
        )))
        .child(form("Feedback").child(edit(
            t,
            &d.reason,
            "rule-feedback",
            "Why this matters",
            |d| &mut d.reason,
        )))
        .child(toggle(
            t,
            "rule-guide",
            "Also add this feedback to the design guide",
            d.teach,
            |s| {
                if let Some(d) = &mut s.rule {
                    d.teach = !d.teach;
                }
            },
        ))
        .child(t.rule());
    let spec = d.spec();
    let (preview, fg) = if let Some(spec) = spec.clone() {
        let report = s.doc().evaluate(
            &Rule {
                id: d.id.unwrap_or_default(),
                enabled: true,
                spec,
            },
            None,
        );
        let count = report.findings.len();
        if report.checked == 0 && report.skipped == 0 {
            ("No matching layers yet".into(), t.dim)
        } else {
            (
                format!(
                    "{} checked  ·  {count} flagged  ·  {} skipped",
                    report.checked, report.skipped
                ),
                if count > 0 { t.danger } else { t.dim },
            )
        }
    } else {
        ("Enter a valid rule value.".into(), t.danger)
    };
    dialogs::overlay(
        card.child(label(preview, 12., 520., fg)).child(
            dialogs::actions()
                .child(spacer())
                .child(
                    t.action("cancel-rule", "Cancel", false)
                        .on_press(Studio::dismiss),
                )
                .child(
                    t.action(
                        "save-rule",
                        if d.id.is_some() {
                            "Apply"
                        } else {
                            "Create rule"
                        },
                        true,
                    )
                    .disabled(spec.is_none())
                    .on_press(Studio::commit_rule),
                ),
        ),
    )
}

pub fn panel(s: &Studio, t: Theme) -> El {
    let mut list = scroll("checks");
    let reports = s.doc().lint();
    let count: usize = reports.iter().map(|r| r.findings.len()).sum();
    let mut summary = section("rule-summary").pt(6.).child(
        heading(t, "Project rules").child(
            t.button("new-rule", "New project rule", &i::PLUS)
                .on_press(|s: &mut Studio| {
                    s.rule = Some(Draft::from_spec(
                        None,
                        RuleSpec::new(Check::MinimumText { px: 16. }),
                    ));
                }),
        ),
    );
    let unchecked = reports
        .iter()
        .filter(|r| r.checked == 0 || r.skipped > 0)
        .count();
    let ignored: usize = reports.iter().map(|r| r.ignored.len()).sum();
    let status = if ignored > 0 {
        format!("{count} flagged  ·  {ignored} ignored")
    } else if reports.is_empty() {
        "No active rules".into()
    } else if count == 0 && unchecked == 0 {
        "All checks passed".into()
    } else {
        format!("{count} flagged  ·  {unchecked} incomplete")
    };
    summary = summary.child(t.caption(status).wrap()).child(
        t.action("guide", "Edit design guide", false)
            .w_full()
            .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Guide, tx)),
    );
    list = list.child(summary);
    for r in &s.doc().rules {
        let id = r.id;
        let report = reports.iter().find(|report| report.rule == id);
        let mut group = section(format!("rule-{id}")).gap(6.);
        let enabled = r.enabled;
        let caption = if enabled { "Enabled" } else { "Disabled" };
        let line = row()
            .w_full()
            .center_y()
            .gap(3.)
            .child(el().grow(1.).min_w(0.).child(toggle(
                t,
                &format!("enabled-{id}"),
                caption,
                enabled,
                move |s| {
                    s.edit("Toggle rule", |scene| {
                        scene.apply(Edit::EnableRule {
                            id,
                            enabled: !enabled,
                        })
                    })
                },
            )))
            .child(
                t.button(format!("edit-rule-{id}"), "Edit rule", &i::PENCIL)
                    .size(22., 22.)
                    .on_press(move |s: &mut Studio| {
                        if let Some(r) = s.doc().rules.iter().find(|r| r.id == id) {
                            s.rule = Some(Draft::from_spec(Some(id), r.spec.clone()));
                        }
                    }),
            )
            .child(
                t.button(format!("remove-rule-{id}"), "Remove rule", &i::TRASH)
                    .size(22., 22.)
                    .on_press(move |s: &mut Studio| {
                        s.edit("Remove rule", |scene| scene.apply(Edit::RemoveRule { id }));
                    }),
            );
        group = group.child(t.title(r.spec.check.label()).w_full().wrap());
        if let Some(logo) = r.spec.check.logo().and_then(|v| s.doc().logo(v)) {
            group = group.child(t.caption(&logo.name));
        }
        if r.spec.product.is_some() || r.spec.layer.is_some() {
            let mut scope = r
                .spec
                .product
                .map_or("All products", Product::name)
                .to_string();
            if let Some(name) = &r.spec.layer {
                scope += &format!("  ·  {name}");
            }
            group = group.child(t.caption(scope).wrap());
        }
        if !r.spec.rationale.is_empty() {
            group = group.child(t.caption(&r.spec.rationale).wrap().w_full());
        }
        if let Some(report) = report {
            let status = if !report.ignored.is_empty() {
                format!(
                    "{} flagged  ·  {} ignored",
                    report.findings.len(),
                    report.ignored.len()
                )
            } else if report.passed() {
                format!("{} passed", report.checked)
            } else if report.checked == 0 && report.skipped == 0 {
                "No matching layers".into()
            } else {
                format!(
                    "{} flagged  ·  {} skipped",
                    report.findings.len(),
                    report.skipped
                )
            };
            group = group.child(label(
                status,
                12.,
                510.,
                if report.findings.is_empty() {
                    t.dim
                } else {
                    t.danger
                },
            ));
            for (index, f) in report.findings.iter().take(40).enumerate() {
                let target = f.layer;
                group = group.child(
                    row()
                        .key(format!("finding-{id}-{index}"))
                        .gap(6.)
                        .padding(8.)
                        .w_full()
                        .center_y()
                        .fill(t.field)
                        .radius(7.)
                        .hover(t.hover)
                        .role("button")
                        .label(format!("Go to {}", f.name))
                        .on_press(move |s: &mut Studio| s.go_to_layer(target))
                        .child(
                            col()
                                .w(0.)
                                .min_w(0.)
                                .grow(1.)
                                .gap(3.)
                                .child(label(&f.name, 12., 530., t.text).truncate())
                                .child(t.caption(&f.actual).truncate()),
                        )
                        .child(
                            t.button(format!("ignore-{id}-{index}"), "Ignore here", &i::MINUS)
                                .size(22., 22.)
                                .on_press(move |s: &mut Studio, tx: &mut Tx| {
                                    s.exception = Some(ExceptionDraft {
                                        rule: id,
                                        layer: target,
                                        reason: TextEdit::new(""),
                                    });
                                    tx.focus_when_shown("ignore-reason", false);
                                }),
                        )
                        .child(icon(&i::RIGHT, 12.).color(t.dim)),
                );
            }
            if report.findings.len() > 40 {
                group = group.child(t.caption("Showing the first 40 issues."));
            }
        }
        for x in s.doc().exceptions.iter().filter(|e| e.rule == id) {
            let target = x.layer;
            let Some(n) = s.doc().get(target) else {
                continue;
            };
            group = group.child(
                col()
                    .w_full()
                    .gap(4.)
                    .padding(8.)
                    .radius(7.)
                    .fill(t.field)
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .child(
                                t.caption(format!("Ignored · {}", n.name))
                                    .min_w(0.)
                                    .shrink()
                                    .truncate(),
                            )
                            .child(spacer())
                            .child(
                                t.button(
                                    format!("restore-{id}-{target}"),
                                    "Restore check",
                                    &i::REFRESH,
                                )
                                .size(22., 22.)
                                .on_press(move |s: &mut Studio| {
                                    s.edit("Restore check", |scene| {
                                        scene.apply(Edit::RestoreCheck {
                                            rule: id,
                                            layer: target,
                                        })
                                    })
                                }),
                            ),
                    )
                    .children((!x.reason.is_empty()).then(|| t.caption(&x.reason).w_full().wrap())),
            );
        }
        list = list.child(t.rule()).child(group.child(line));
    }
    list
}
pub struct ExceptionDraft {
    rule: Id,
    layer: Id,
    reason: TextEdit,
}
impl Studio {
    fn ignore_here(&mut self, tx: &mut Tx) {
        let Some(e) = self.exception.take() else {
            return;
        };
        self.edit("Ignore finding", |s| {
            s.apply(Edit::IgnoreHere {
                rule: e.rule,
                layer: e.layer,
                reason: e.reason.text.clone(),
            })
        });
        tx.blur();
    }
}
pub fn exception(t: Theme, d: &ExceptionDraft) -> El {
    dialogs::overlay(dialogs::card(t,"ignore-finding",394.,true)
        .child(dialogs::title(t,"Ignore here"))
        .child(t.caption("This exception applies only to this layer and rule. Other designs will still be checked.").w_full().wrap())
        .child(text_input(&d.reason,TextStyle::new(13.,440.)).key("ignore-reason").label("Reason")
            .placeholder("Reason (optional)",t.faint).h(34.).w_full().single_line().align_y(rune::Align::Center).px(9.).radius(8.).fill(t.field).color(t.text)
            .on_edit_opt(|s:&mut Studio|s.exception.as_mut().map(|d|&mut d.reason)).on_submit(Studio::ignore_here))
        .child(dialogs::actions().child(spacer()).child(t.action("cancel-ignore","Cancel",false).on_press(Studio::dismiss))
            .child(t.action("ignore-confirm","Ignore here",true).on_press(Studio::ignore_here))))
}
