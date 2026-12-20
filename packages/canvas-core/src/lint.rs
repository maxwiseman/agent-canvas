//! Project rules are data. The trainer gets exactly the same results as the inspector.
//! Keep an explicit count of observations so "nothing applicable" cannot pass a trial.
use crate::{Document, Id, Ink, Kind, Layer, Product, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpaceUnit {
    #[default]
    Pixels,
    Width,
    Height,
}
impl SpaceUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pixels => "px",
            Self::Width => "× logo width",
            Self::Height => "× logo height",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Check {
    Property {
        property: Metric,
        test: Comparison,
        value: f32,
    },
    Palette,
    LinkedColors,
    MinimumText {
        px: f32,
    },
    Typeface {
        family: String,
    },
    Contrast {
        ratio: f32,
    },
    WithinFrame,
    Inset {
        px: f32,
    },
    RequiredLayer {
        name: String,
    },
    ProductSize {
        width: u32,
        height: u32,
    },
    LayoutStep {
        px: f32,
    },
    NoEmptyText,
    LogoClearSpace {
        logo: Option<Id>,
        value: f32,
        unit: SpaceUnit,
    },
    LogoWidth {
        logo: Option<Id>,
        px: f32,
    },
    LogoProportions {
        logo: Option<Id>,
    },
    RequiredLogo {
        logo: Option<Id>,
    },
    Review {
        instruction: String,
    },
}

impl Check {
    pub fn logo(&self) -> Option<Id> {
        match self {
            Self::LogoClearSpace { logo, .. }
            | Self::LogoWidth { logo, .. }
            | Self::LogoProportions { logo }
            | Self::RequiredLogo { logo } => *logo,
            _ => None,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::Property {
                property,
                test,
                value,
            } => format!("{} {} {value}", property.label(), test.label()),
            Self::Palette => "Use brand colors".into(),
            Self::LinkedColors => "Link colors to swatches".into(),
            Self::MinimumText { px } => format!("Type at least {px} px"),
            Self::Typeface { family } => format!("Use {family}"),
            Self::Contrast { ratio } => format!("Text contrast ≥ {ratio}∶1"),
            Self::WithinFrame => "Keep artwork in frame".into(),
            Self::Inset { px } => format!("Keep {px} px clear at edges"),
            Self::RequiredLayer { name } => format!("Include {name}"),
            Self::ProductSize { width, height } => format!("Size {width} × {height}"),
            Self::LayoutStep { px } => format!("Space in steps of {px} px"),
            Self::NoEmptyText => "No empty text".into(),
            Self::LogoClearSpace { value, unit, .. } => {
                format!("Logo clear space ≥ {value} {}", unit.label())
            }
            Self::LogoWidth { px, .. } => format!("Logo width ≥ {px} px"),
            Self::LogoProportions { .. } => "Preserve logo proportions".into(),
            Self::RequiredLogo { .. } => "Include a logo".into(),
            Self::Review { instruction } => instruction.clone(),
        }
    }
    pub fn valid(&self) -> bool {
        match self {
            Self::LogoClearSpace { value, .. } => (0.001..=100000.).contains(value),
            Self::LogoWidth { px, .. } => (0.01..=100000.).contains(px),
            Self::Review { instruction } => {
                !instruction.trim().is_empty() && instruction.len() <= 2048
            }
            Self::Property { value, .. } => value.is_finite() && value.abs() <= 1e7,
            Self::MinimumText { px } | Self::LayoutStep { px } | Self::Inset { px } => {
                (0.01..=100000.).contains(px)
            }
            Self::Typeface { family: s } | Self::RequiredLayer { name: s } => {
                !s.trim().is_empty() && s.len() <= 256
            }
            Self::Contrast { ratio } => (1.0..=21.).contains(ratio),
            Self::ProductSize { width, height } => {
                (1..=1000000).contains(width) && (1..=1000000).contains(height)
            }
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    #[default]
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSpec {
    pub check: Check,
    #[serde(default)]
    pub product: Option<Product>,
    #[serde(default)]
    pub severity: Severity,
    /// Optional, exact layer name for styles that apply only to a specific role.
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub rationale: String,
}

impl RuleSpec {
    pub fn new(check: Check) -> Self {
        Self {
            check,
            product: None,
            severity: Severity::Error,
            layer: None,
            rationale: String::new(),
        }
    }
    pub fn valid(&self) -> bool {
        self.check.valid()
            && self
                .layer
                .as_ref()
                .is_none_or(|s| !s.trim().is_empty() && s.len() <= 256)
            && self.rationale.len() <= 4096
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: Id,
    pub enabled: bool,
    pub spec: RuleSpec,
}

/// An exception is scoped to one rule and layer pair. Copies get independent
/// identities and do not inherit exceptions from their source design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exception {
    pub rule: Id,
    pub layer: Id,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ignored {
    pub finding: Finding,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub rule: Id,
    pub severity: Severity,
    pub page: Id,
    pub layer: Id,
    pub name: String,
    pub expected: String,
    pub actual: String,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Report {
    pub rule: Id,
    pub checked: usize,
    pub findings: Vec<Finding>,
    pub ignored: Vec<Ignored>,
    pub skipped: usize,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.checked > 0 && self.skipped == 0 && self.findings.is_empty() && self.ignored.is_empty()
    }
}

impl Document {
    pub fn add_rule(&mut self, spec: RuleSpec) -> Result<Id, String> {
        if !spec.valid() {
            return Err("Invalid rule.".into());
        }
        if self.rules.iter().any(|r| r.spec == spec) {
            return Err("This rule already exists.".into());
        }
        let id = self.reserve_id();
        self.rules.push(Rule {
            id,
            enabled: true,
            spec,
        });
        Ok(id)
    }
    pub fn lint(&self) -> Vec<Report> {
        self.rules
            .iter()
            .filter(|rule| rule.enabled)
            .map(|r| self.evaluate(r, None))
            .collect()
    }
    /// Limit a fresh trial to its new deliverable. Existing failures elsewhere
    /// cannot be used as evidence for or against this individual generation.
    pub fn evaluate_raw(&self, rule: &Rule, only: Option<Id>) -> Report {
        if matches!(
            rule.spec.check,
            Check::LogoClearSpace { .. }
                | Check::LogoWidth { .. }
                | Check::LogoProportions { .. }
                | Check::RequiredLogo { .. }
        ) {
            return crate::logo_lint::evaluate(self, rule, only);
        }
        let mut report = Report {
            rule: rule.id,
            ..Report::default()
        };
        for page in &self.pages {
            if only.is_some_and(|id| page.get(id).is_none()) {
                continue;
            }
            let mut evaluator = Evaluator {
                doc: self,
                rule,
                page: page.id,
                report: &mut report,
            };
            evaluator.visit(page, Context::default(), only);
        }
        report
    }
}

#[derive(Clone, Copy, Default)]
struct Context {
    product: Option<Product>,
    parent: Option<Rect>,
    background: Option<u32>,
    instance: Option<Id>,
}

struct Evaluator<'a> {
    doc: &'a Document,
    rule: &'a Rule,
    page: Id,
    report: &'a mut Report,
}

impl Evaluator<'_> {
    fn visit(&mut self, n: &Layer, mut ctx: Context, only: Option<Id>) {
        if n.hidden || n.opacity <= 0. {
            return;
        }
        let only = only.filter(|id| *id != n.id);
        if let Some(n) = self.doc.resolved_instance(n) {
            ctx.instance = Some(ctx.instance.unwrap_or(n.id));
            self.visit(&n, ctx, only);
            return;
        }
        ctx.product = n.product.or(ctx.product);
        let spec = &self.rule.spec;
        if only.is_none()
            && !matches!(n.kind, Kind::Page)
            && spec.product.is_none_or(|p| Some(p) == ctx.product)
            && spec
                .layer
                .as_ref()
                .is_none_or(|s| n.name.eq_ignore_ascii_case(s))
        {
            self.check(n, ctx);
        }
        if !matches!(n.kind, Kind::Page) {
            ctx.parent = Some(Rect::new(0., 0., n.bounds.w, n.bounds.h));
        }
        if n.fill.is_some() {
            ctx.background = n.fill.map(|i| self.doc.rgb(i));
        }
        if n.gradient.is_some() || n.opacity < 1. {
            ctx.background = None;
        }
        for (i, child) in n.children.iter().enumerate() {
            let mut local = ctx;
            // Claim contrast only where a solid backing can be identified.
            if matches!(self.rule.spec.check, Check::Contrast { .. }) {
                let b = child.bounds.rotated(child.rotation);
                for lower in n.children[..i]
                    .iter()
                    .rev()
                    .filter(|l| !l.hidden && l.opacity > 0.)
                {
                    if !b.intersects(lower.bounds.rotated(lower.rotation)) {
                        continue;
                    }
                    local.background = if lower.rotation == 0.
                        && lower.radius == 0.
                        && lower.opacity == 1.
                        && lower.gradient.is_none()
                        && matches!(lower.kind, Kind::Rectangle)
                        && lower.bounds.contains(b.origin())
                        && lower.bounds.contains(b.end())
                    {
                        lower.fill.map(|i| self.doc.rgb(i))
                    } else {
                        None
                    };
                    break;
                }
            }
            self.visit(child, local, only);
        }
    }
    fn check(&mut self, n: &Layer, ctx: Context) {
        let rule = self.rule;
        let mut observe = |failed: bool, actual: &dyn std::fmt::Display| {
            self.report.checked += 1;
            if failed {
                self.report.findings.push(Finding {
                    rule: rule.id,
                    severity: rule.spec.severity,
                    page: self.page,
                    layer: ctx.instance.unwrap_or(n.id),
                    name: n.name.clone(),
                    expected: rule.spec.check.label(),
                    actual: actual.to_string(),
                });
            }
        };
        match &rule.spec.check {
            Check::Review { .. } if n.product.is_some() || rule.spec.layer.is_some() => {
                observe(true, &"Needs review")
            }
            Check::Property {
                property,
                test,
                value,
            } => {
                if let Some(observed) = property.measure(n) {
                    observe(
                        !test.matches(observed, *value),
                        &format_args!("{} = {observed:.2}", property.label()),
                    );
                }
            }
            Check::Palette | Check::LinkedColors => {
                let inks = [
                    n.fill,
                    n.stroke.map(|s| s.ink),
                    n.gradient.map(|g| g.end),
                    n.shadow.map(|s| s.ink),
                ];
                for ink in inks.into_iter().flatten() {
                    let rgb = self.doc.rgb(ink);
                    let linked = matches!(rule.spec.check, Check::LinkedColors);
                    let bad = if linked {
                        matches!(ink, Ink::Rgb(_))
                    } else {
                        !self.doc.swatches.iter().any(|s| s.rgb == rgb)
                    };
                    observe(bad, &format_args!("#{rgb:06X}"));
                }
            }
            Check::MinimumText { px } => {
                if let Kind::Text(t) = &n.kind {
                    observe(t.size < *px, &format_args!("{} px", t.size));
                }
            }
            Check::Typeface { family } => {
                if let Kind::Text(t) = &n.kind {
                    observe(!family.eq_ignore_ascii_case(&t.family), &t.family);
                }
            }
            Check::NoEmptyText => {
                if let Kind::Text(t) = &n.kind {
                    observe(t.text.trim().is_empty(), &"Empty");
                }
            }
            Check::Contrast { ratio } => {
                if matches!(n.kind, Kind::Text(_)) {
                    if let (Some(ink), Some(bg)) = (n.fill, ctx.background)
                        && n.opacity == 1.
                        && n.gradient.is_none()
                    {
                        let actual = contrast(self.doc.rgb(ink), bg);
                        observe(actual < *ratio, &format_args!("{actual:.2}∶1"));
                    } else {
                        self.report.skipped += 1;
                    }
                }
            }
            Check::WithinFrame | Check::Inset { .. } => {
                if let Some(parent) = ctx.parent {
                    let b = n.bounds.rotated(n.rotation);
                    let min = if let Check::Inset { px } = rule.spec.check {
                        px
                    } else {
                        0.
                    };
                    let distance =
                        b.x.min(b.y)
                            .min(parent.w - b.right())
                            .min(parent.h - b.bottom());
                    observe(
                        distance + 0.01 < min,
                        &format_args!("{distance:.1} px from edge"),
                    );
                }
            }
            Check::ProductSize { width, height } if n.product.is_some() => {
                observe(
                    n.bounds.w != *width as f32 || n.bounds.h != *height as f32,
                    &format_args!("{} × {}", n.bounds.w, n.bounds.h),
                );
            }
            Check::RequiredLayer { name }
                if n.product.is_some() || (n.kind.frame() && ctx.parent.is_none()) =>
            {
                fn contains(n: &Layer, name: &str) -> bool {
                    n.children.iter().any(|c| {
                        !c.hidden
                            && c.opacity > 0.
                            && (c.name.eq_ignore_ascii_case(name) || contains(c, name))
                    })
                }
                observe(!contains(n, name), &"Missing");
            }
            Check::LayoutStep { px } => {
                if let Some(l) = n.layout {
                    for value in [l.gap, l.padding] {
                        observe(
                            (value / px - (value / px).round()).abs() > 0.001,
                            &format_args!("{value} px"),
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn contrast(a: u32, b: u32) -> f32 {
    let channel = |x: u32| {
        let s = (x & 255) as f32 / 255.;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let luma = |v: u32| 0.2126 * channel(v >> 16) + 0.7152 * channel(v >> 8) + 0.0722 * channel(v);
    let (a, b) = (luma(a), luma(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// Agent-created numerical rules use the same bounded comparisons as the inspector.
/// A property that doesn't exist on a layer contributes no observations.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    X,
    Y,
    Width,
    Height,
    Rotation,
    Radius,
    Opacity,
    FontSize,
    FontWeight,
    Tracking,
    LineHeight,
    Gap,
    Padding,
    StrokeWidth,
}
impl Metric {
    pub const ALL: [Self; 14] = [
        Self::Width,
        Self::Height,
        Self::X,
        Self::Y,
        Self::Rotation,
        Self::Radius,
        Self::Opacity,
        Self::FontSize,
        Self::FontWeight,
        Self::Tracking,
        Self::LineHeight,
        Self::Gap,
        Self::Padding,
        Self::StrokeWidth,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Width => "Width",
            Self::Height => "Height",
            Self::Rotation => "Rotation",
            Self::Radius => "Corner radius",
            Self::Opacity => "Opacity (%)",
            Self::FontSize => "Font size",
            Self::FontWeight => "Font weight",
            Self::Tracking => "Letter spacing",
            Self::LineHeight => "Line height (%)",
            Self::Gap => "Gap",
            Self::Padding => "Padding",
            Self::StrokeWidth => "Stroke width",
        }
    }
    pub fn measure(self, n: &Layer) -> Option<f32> {
        Some(match self {
            Self::X => n.bounds.x,
            Self::Y => n.bounds.y,
            Self::Width => n.bounds.w,
            Self::Height => n.bounds.h,
            Self::Rotation => n.rotation,
            Self::Radius => n.radius,
            Self::Opacity => n.opacity * 100.,
            Self::Gap => n.layout?.gap,
            Self::Padding => n.layout?.padding,
            Self::StrokeWidth => n.stroke?.width,
            _ => {
                let Kind::Text(t) = &n.kind else {
                    return None;
                };
                match self {
                    Self::FontSize => t.size,
                    Self::FontWeight => t.weight as f32,
                    Self::Tracking => t.tracking,
                    Self::LineHeight => t.line_height * 100.,
                    _ => unreachable!(),
                }
            }
        })
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    AtLeast,
    AtMost,
    Equal,
}
impl Comparison {
    pub fn label(self) -> &'static str {
        match self {
            Self::AtLeast => "≥",
            Self::AtMost => "≤",
            Self::Equal => "=",
        }
    }
    pub fn matches(self, actual: f32, expected: f32) -> bool {
        match self {
            Self::AtLeast => actual + 0.001 >= expected,
            Self::AtMost => actual - 0.001 <= expected,
            Self::Equal => (actual - expected).abs() <= 0.001,
        }
    }
}
impl Document {
    pub fn evaluate(&self, rule: &Rule, only: Option<Id>) -> Report {
        let mut report = self.evaluate_raw(rule, only);
        if self.exceptions.is_empty() {
            return report;
        }
        let reasons: std::collections::BTreeMap<_, _> = self
            .exceptions
            .iter()
            .filter(|x| x.rule == rule.id)
            .map(|x| (x.layer, &x.reason))
            .collect();
        report.findings.retain(|f| {
            if let Some(reason) = reasons.get(&f.layer) {
                report.ignored.push(Ignored {
                    finding: f.clone(),
                    reason: (*reason).clone(),
                });
                false
            } else {
                true
            }
        });
        report
    }
    pub fn ignore_here(&mut self, rule: Id, layer: Id, reason: String) -> Result<(), String> {
        let reason = reason.trim().to_owned();
        if reason.len() > 1024 {
            return Err("Use a shorter note for this exception.".into());
        }
        let r = self
            .rules
            .iter()
            .find(|r| r.id == rule && r.enabled)
            .ok_or("Unknown or disabled rule.")?;
        if !self
            .evaluate_raw(r, None)
            .findings
            .iter()
            .any(|f| f.layer == layer)
        {
            return Err("This layer has no matching finding.".into());
        }
        self.restore_check(rule, layer);
        self.exceptions.push(Exception {
            rule,
            layer,
            reason,
        });
        Ok(())
    }
    pub fn restore_check(&mut self, rule: Id, layer: Id) {
        self.exceptions
            .retain(|x| x.rule != rule || x.layer != layer);
    }
    pub(crate) fn validate_exceptions(&self) -> Result<(), String> {
        let mut pairs = std::collections::BTreeSet::new();
        for x in &self.exceptions {
            if x.reason.len() > 1024
                || !pairs.insert((x.rule, x.layer))
                || !self.rules.iter().any(|r| r.id == x.rule)
                || self.get(x.layer).is_none()
            {
                return Err("Invalid rule exception.".into());
            }
        }
        Ok(())
    }
}
