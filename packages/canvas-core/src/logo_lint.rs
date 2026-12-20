//! A clear-space rule measures an exclusion rectangle around the whole mark,
//! including neighbours in other groups and the nearest containing frame.
//! Children inside the logo are artwork, never obstacles to their own logo.
use crate::{
    Document, Id, Kind, Layer, Point, Product, Rect,
    lint::{Check, Finding, Report, Rule, SpaceUnit},
};

struct Item {
    id: Id,
    name: String,
    bounds: Rect,
    frame: Option<Rect>,
    product: Option<Product>,
    logo: Option<(Id, Id)>,
    ancestors: Vec<Id>,
    target: bool,
    surface: bool,
    paint: bool,
    background: bool,
    width: f32,
    height: f32,
}

#[derive(Default, Clone, Copy)]
struct Walk {
    offset: Point,
    frame: Option<Rect>,
    product: Option<Product>,
    only: Option<Id>,
    instance: Option<Id>,
}

fn collect(doc: &Document, n: &Layer, mut ctx: Walk, path: &mut Vec<Id>, items: &mut Vec<Item>) {
    if n.hidden || n.opacity <= 0. {
        return;
    }
    if ctx.only == Some(n.id) {
        ctx.only = None;
    }
    let logo = doc
        .logo_source(n)
        .and_then(|id| doc.logo_variant(id).map(|(l, _)| (l.id, id)));
    // A freestanding master is library artwork. A master made from artwork
    // on a deliverable is also a real placement and still needs checking.
    if logo.is_some()
        && matches!(n.kind, Kind::Component)
        && ctx.frame.is_none()
        && ctx.instance.is_none()
    {
        return;
    }
    if logo.is_none()
        && let Some(view) = doc.resolved_instance(n)
    {
        ctx.instance = Some(ctx.instance.unwrap_or(n.id));
        collect(doc, &view, ctx, path, items);
        return;
    }
    let world = n.bounds.translated(ctx.offset);
    let b = world
        .rotated(n.rotation)
        .outset(n.stroke.map_or(0., |s| s.width * 0.5));
    ctx.product = n.product.or(ctx.product);
    let surface = n.product.is_some()
        || matches!(n.kind, Kind::Frame) && ctx.frame.is_none() && ctx.instance.is_none();
    let is_page = matches!(n.kind, Kind::Page);
    if !is_page {
        items.push(Item {
            id: ctx.instance.unwrap_or(n.id),
            name: n.name.clone(),
            bounds: b,
            frame: ctx.frame,
            product: ctx.product,
            logo,
            ancestors: path.clone(),
            target: ctx.only.is_none(),
            surface,
            paint: logo.is_some() || !n.kind.container() || n.fill.is_some() || n.stroke.is_some(),
            background: matches!(n.kind, Kind::Rectangle | Kind::Frame | Kind::Image { .. })
                && n.rotation == 0.,
            width: world.w,
            height: world.h,
        });
    }
    if logo.is_some() {
        return;
    }
    ctx.offset = world.origin();
    if n.kind.frame() && ctx.instance.is_none() {
        ctx.frame = Some(world);
    }
    path.push(n.id);
    for c in &n.children {
        collect(doc, c, ctx, path, items);
    }
    path.pop();
}

fn gap(a: Rect, b: Rect) -> f32 {
    // A neighbour intersecting a corner of the exclusion rectangle is a hit.
    (a.x - b.right())
        .max(b.x - a.right())
        .max(a.y - b.bottom())
        .max(b.y - a.bottom())
        .max(0.)
}

pub fn evaluate(doc: &Document, rule: &Rule, only: Option<Id>) -> Report {
    let mut report = Report {
        rule: rule.id,
        ..Report::default()
    };
    for page in &doc.pages {
        if only.is_some_and(|id| page.get(id).is_none()) {
            continue;
        }
        let mut items = vec![];
        collect(
            doc,
            page,
            Walk {
                only,
                ..Default::default()
            },
            &mut vec![],
            &mut items,
        );
        let family = rule.spec.check.logo();
        let matches_logo = |item: &Item| {
            item.logo
                .is_some_and(|(id, _)| family.is_none_or(|f| id == f))
        };
        for (index, item) in items.iter().enumerate() {
            if !item.target
                || rule.spec.product.is_some_and(|p| Some(p) != item.product)
                || rule
                    .spec
                    .layer
                    .as_ref()
                    .is_some_and(|n| !n.eq_ignore_ascii_case(&item.name))
            {
                continue;
            }
            let mut check = |fail: bool, actual: String| {
                report.checked += 1;
                if fail {
                    report.findings.push(Finding {
                        rule: rule.id,
                        severity: rule.spec.severity,
                        page: page.id,
                        layer: item.id,
                        name: item.name.clone(),
                        expected: rule.spec.check.label(),
                        actual,
                    });
                }
            };
            if matches!(rule.spec.check, Check::RequiredLogo { .. }) {
                if item.surface {
                    let has = items
                        .iter()
                        .any(|other| matches_logo(other) && other.ancestors.contains(&item.id));
                    check(!has, "Missing logo".into());
                }
                continue;
            }
            if !matches_logo(item) {
                continue;
            }
            let b = item.bounds;
            match rule.spec.check {
                Check::LogoWidth { px, .. } => {
                    check(item.width + 0.01 < px, format!("{:.1} px wide", item.width))
                }
                Check::LogoProportions { .. } => {
                    let source = doc.get(item.logo.unwrap().1).unwrap().bounds;
                    let scale = (item.width / item.height) / (source.w / source.h);
                    check(
                        (scale - 1.).abs() > 0.005,
                        format!("{:.1}% of original ratio", scale * 100.),
                    );
                }
                Check::LogoClearSpace { value, unit, .. } => {
                    let min = value
                        * match unit {
                            SpaceUnit::Pixels => 1.,
                            SpaceUnit::Height => item.height,
                            SpaceUnit::Width => item.width,
                        };
                    let mut nearest = item.frame.map_or(f32::INFINITY, |r| {
                        (b.x - r.x)
                            .min(b.y - r.y)
                            .min(r.right() - b.right())
                            .min(r.bottom() - b.bottom())
                    });
                    let mut label = "frame edge";
                    for (j, other) in items.iter().enumerate() {
                        if index == j
                            || !other.paint
                            || other.id == item.id
                            || item.ancestors.contains(&other.id)
                        {
                            continue;
                        }
                        // A solid layer beneath the whole logo is its backdrop.
                        if j < index
                            && other.background
                            && other.bounds.contains(b.origin())
                            && other.bounds.contains(b.end())
                        {
                            continue;
                        }
                        let d = gap(b, other.bounds);
                        if d < nearest {
                            nearest = d;
                            label = &other.name;
                        }
                    }
                    check(
                        nearest + 0.01 < min,
                        format!("{nearest:.1} px to {label} (need {min:.1})"),
                    );
                }
                _ => {}
            }
        }
    }
    report
}
