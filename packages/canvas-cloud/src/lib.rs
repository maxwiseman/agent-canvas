//! Small WebAssembly boundary for Next. Native and cloud edits share the same
//! scene graph, validation, lint engine, and regression tests.
use canvas_core::{
    Align, Document, Editor, Id, Ink, Kind, Layer, Point, Product, Rect, Typography,
    lint::RuleSpec,
    training::{Attempt, Lesson},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub mod changes;
mod paths;
mod studio;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    document: Option<Document>,
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Models,
    Brand {
        name: String,
        assets: Vec<canvas_core::brand::Asset>,
        #[serde(default)]
        brief: String,
    },
    Markdown {
        text: String,
    },
    Preview {
        root: Id,
        edge: u32,
        crop: Option<Rect>,
    },
    InspectVector {
        id: Id,
        #[serde(default)]
        offset: usize,
    },
    EditVector {
        id: Id,
        edits: Vec<paths::Op>,
        #[serde(default)]
        convert: bool,
    },
    New {
        #[serde(default)]
        sample: bool,
    },
    Studio {
        page: Id,
        #[serde(default)]
        selection: Vec<Id>,
        commands: Vec<studio::Command>,
    },
    Hit {
        page: Id,
        point: Point,
        tolerance: f32,
        #[serde(default)]
        deep: bool,
    },
    View {
        page: Id,
    },
    Export {
        page: Id,
        #[serde(default)]
        selection: Vec<Id>,
        scale: f32,
    },
    Validate,
    Diff {
        updated: Document,
    },
    Apply {
        changes: Vec<changes::Change>,
    },
    Lint {
        root: Option<Id>,
    },
    Surfaces {
        root: Id,
        edits: Vec<canvas_core::SurfaceEdit>,
    },
    Product {
        page: Id,
        design: Design,
    },
    Edit {
        edits: Vec<Change>,
    },
    Lesson {
        example: Id,
        guide: String,
        rule: RuleSpec,
    },
    Trial {
        lesson: Lesson,
        design: Design,
    },
    Avatar {
        agent: Id,
        seed: u32,
    },
    Rule {
        rule: RuleSpec,
    },
    Ignore {
        rule: Id,
        layer: Id,
        #[serde(default)]
        reason: String,
    },
    Restore {
        rule: Id,
        layer: Id,
    },
    Guide {
        guide: String,
        #[serde(default)]
        colors: Vec<canvas_core::brand::Color>,
    },
    SwitchLogo {
        id: Id,
        source: Id,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Design {
    product: Product,
    name: String,
    background: String,
    layers: Vec<Mark>,
    #[serde(default)]
    surfaces: Vec<Panel>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    name: String,
    background: String,
    layers: Vec<Mark>,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    section: String,
    #[serde(default)]
    transition: canvas_core::Transition,
}

// Colors specified by hex are linked to the matching project swatch, if any.
fn color(doc: &Document, value: &str) -> Result<Ink, String> {
    if let Some(s) = doc
        .swatches
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(value.trim()))
    {
        return Ok(Ink::Swatch(s.id));
    }
    let rgb = canvas_core::parse_rgb(value)
        .ok_or_else(|| format!("Unknown color {value}. Use a swatch name or hex."))?;
    Ok(doc
        .swatches
        .iter()
        .find(|s| s.rgb == rgb)
        .map_or(Ink::Rgb(rgb), |s| Ink::Swatch(s.id)))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Shape {
    Rectangle,
    Ellipse,
    Text,
    Logo,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mark {
    shape: Shape,
    name: String,
    bounds: Rect,
    fill: Option<String>,
    source: Option<Id>,
    text: Option<String>,
    size: Option<f32>,
    weight: Option<u16>,
    family: Option<String>,
    tracking: Option<f32>,
    align: Option<Align>,
    radius: Option<f32>,
    rotation: Option<f32>,
    opacity: Option<f32>,
    line_height: Option<f32>,
}

impl Mark {
    fn layer(self, doc: &Document) -> Result<Layer, String> {
        let kind = match self.shape {
            Shape::Logo => {
                let id = self.source.ok_or("Choose a registered logo source.")?;
                let mut logo = doc.logo_instance(id, self.bounds.origin(), self.bounds.w)?;
                logo.rotation = self.rotation.unwrap_or_default();
                logo.opacity = self.opacity.unwrap_or(1.);
                if !self.name.trim().is_empty() {
                    logo.name = self.name;
                }
                return Ok(logo);
            }
            Shape::Rectangle => Kind::Rectangle,
            Shape::Ellipse => Kind::Ellipse,
            Shape::Text => {
                let text = self
                    .text
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("Set text on every text layer.")?;
                let mut t = Typography::new(text, self.size.unwrap_or(32.));
                if let Some(family) = self.family {
                    t.family = family;
                }
                t.align = self.align.unwrap_or_default();
                t.tracking = self.tracking.unwrap_or(0.);
                t.line_height = self.line_height.unwrap_or(1.1);
                t.weight = self.weight.unwrap_or(500);
                Kind::Text(t)
            }
        };
        let mut layer = Layer::new(kind, self.bounds)
            .named(self.name)
            .painted(color(doc, self.fill.as_deref().unwrap_or("#141415"))?);
        layer.opacity = self.opacity.unwrap_or(1.);
        layer.radius = self.radius.unwrap_or(0.);
        layer.rotation = self.rotation.unwrap_or(0.);
        Ok(layer)
    }
}

impl Design {
    fn frame(self, doc: &Document, origin: Point) -> Result<Layer, String> {
        if !(1..=120).contains(&self.layers.len()) {
            return Err("Include 1 to 120 editable layers.".into());
        }
        let mut frame = self
            .product
            .frame(origin)
            .named(self.name)
            .painted(color(doc, &self.background)?);
        for mark in self.layers {
            frame.children.push(mark.layer(doc)?);
        }
        Ok(frame)
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Insert {
        parent: Id,
        layer: Mark,
    },
    Update {
        id: Id,
        name: Option<String>,
        bounds: Option<Rect>,
        fill: Option<String>,
        text: Option<String>,
        size: Option<f32>,
        family: Option<String>,
        weight: Option<u16>,
        tracking: Option<f32>,
        radius: Option<f32>,
        rotation: Option<f32>,
        opacity: Option<f32>,
    },
}

impl Change {
    fn apply(self, doc: &mut Document) -> Result<(), String> {
        let id = match &self {
            Self::Insert { parent, .. } => *parent,
            Self::Update { id, .. } => *id,
        };
        if !doc.page_of(id).is_some_and(|p| p.editable(id)) {
            return Err("Missing or locked layer.".into());
        }
        match self {
            Self::Insert { parent, layer } => {
                doc.insert(parent, layer.layer(doc)?)?;
            }
            Self::Update {
                id,
                name,
                bounds,
                fill,
                text,
                size,
                family,
                weight,
                tracking,
                radius,
                rotation,
                opacity,
            } => {
                let ink = fill.as_deref().map(|v| color(doc, v)).transpose()?;
                let node = doc.get_mut(id).ok_or("Unknown layer.")?;
                if let Some(name) = name {
                    node.name = name;
                }
                if let Some(bounds) = bounds {
                    if !bounds.is_valid() {
                        return Err("Invalid bounds.".into());
                    }
                    node.resize(bounds, false);
                }
                if let Some(ink) = ink {
                    if !node.kind.can_fill() {
                        return Err("Layer cannot be filled.".into());
                    }
                    node.fill = Some(ink);
                    node.gradient = None;
                }
                if let Some(radius) = radius {
                    node.radius = radius;
                }
                if let Some(rotation) = rotation {
                    node.rotation = rotation;
                }
                if let Some(opacity) = opacity {
                    node.opacity = opacity;
                }
                if text.is_some()
                    || size.is_some()
                    || family.is_some()
                    || weight.is_some()
                    || tracking.is_some()
                {
                    let Kind::Text(ref mut t) = node.kind else {
                        return Err("Expected a text layer.".into());
                    };
                    if let Some(v) = text {
                        t.text = v;
                    }
                    if let Some(v) = size {
                        t.size = v;
                    }
                    if let Some(v) = family {
                        t.family = v;
                    }
                    if let Some(v) = weight {
                        t.weight = v;
                    }
                    if let Some(v) = tracking {
                        t.tracking = v;
                    }
                }
            }
        }
        Ok(())
    }
}
fn assess(doc: &Document, root: Option<Id>) -> Result<Value, String> {
    if root.is_some_and(|id| doc.get(id).is_none()) {
        return Err("Unknown layer.".into());
    }
    let reports:Vec<_>=doc.rules.iter().filter(|rule|rule.enabled).map(|rule|{
        let mut report=doc.evaluate(rule,root);
        let count=report.findings.len();
        report.findings.truncate(8);
        json!({"rule":rule.id,"checked":report.checked,"skipped":report.skipped,
            "issues":count,"ignored":report.ignored.iter().take(8).collect::<Vec<_>>(),"examples":report.findings})
    }).collect();
    Ok(json!(reports))
}

pub fn execute(input: &[u8]) -> Result<Value, String> {
    let Request { document, action } =
        serde_json::from_slice(input).map_err(|e| format!("Invalid canvas input. {e}"))?;
    if let Action::Brand {
        name,
        assets,
        brief,
    } = action
    {
        return Ok(json!({"document":canvas_core::brand::project(&name,assets,&brief)?}));
    }
    if let Action::Markdown { text } = action {
        return Ok(json!({"blocks": canvas_core::markdown::parse(&text)}));
    }
    if let Action::Models = action {
        return Ok(json!({"models": canvas_core::hosted_models()}));
    }
    if let Action::New { sample } = action {
        let mut doc = if sample {
            canvas_core::example::festival()
        } else {
            Document::new("Untitled")
        };
        doc.add_agent("Pip".into(), false, 8);
        return Ok(json!({"document":doc}));
    }
    let mut doc = document.ok_or("Missing canvas.")?;
    doc.validate()?;
    let mut result = json!({});
    match action {
        Action::New { .. } | Action::Models | Action::Brand { .. } | Action::Markdown { .. } => {
            unreachable!()
        }
        Action::Studio {
            page,
            selection,
            commands,
        } => return studio::update(doc, page, selection, commands),
        Action::Preview { root, edge, crop } => {
            return Ok(json!({"svg":canvas_core::export::preview_svg(&doc,root,edge,crop)?}));
        }
        Action::InspectVector { id, offset } => {
            return Ok(json!({"result":paths::inspect(&doc,id,offset)?}));
        }
        Action::EditVector { id, edits, convert } => {
            result = paths::edit(&mut doc, id, edits, convert)?
        }
        Action::View { page } => return studio::view(&doc, page),
        Action::Hit {
            page,
            point,
            tolerance,
            deep,
        } => {
            let root = doc
                .pages
                .iter()
                .find(|p| p.id == page)
                .ok_or("Unknown page.")?;
            return Ok(
                json!({"id":root.hit(point,tolerance,deep),"parent":root.container_at(point,&[])}),
            );
        }
        Action::Export {
            page,
            selection,
            scale,
        } => return studio::export(doc, page, selection, scale),
        Action::Validate => {
            let mut assets = Vec::new();
            for page in &doc.pages {
                page.visit(&mut |node| {
                    if let Kind::Image { data_uri, pdf } = &node.kind {
                        for uri in std::iter::once(data_uri).chain(pdf.iter()) {
                            if let Some((_, parts)) = uri.split_once(",~") {
                                assets.extend(parts.split('.').map(str::to_owned));
                            }
                        }
                    }
                });
            }
            return Ok(json!({"name":doc.name,"assets":assets,"document":doc}));
        }
        Action::Diff { updated } => {
            updated.validate()?;
            return Ok(json!({"changes":changes::diff(&doc,&updated)?}));
        }
        Action::Apply { changes } => {
            if changes.len() > 10_000 {
                return Err("Split this edit into smaller batches.".into());
            }
            doc = changes::apply(&doc, &changes)?;
        }
        Action::Lint { root } => return Ok(json!({"reports":assess(&doc,root)?})),
        Action::Surfaces { root, edits } => {
            if !(1..=64).contains(&edits.len()) {
                return Err("Choose 1–64 surface edits.".into());
            }
            let mut ids = vec![];
            for edit in edits {
                ids.push(doc.edit_surface(root, edit)?);
            }
            let frames: Vec<_> = doc.get(root).unwrap().surfaces().map(|f| f.id).collect();
            result = json!({"edited":ids,"surfaces":frames});
        }
        Action::Product { page, mut design } => {
            let p = doc
                .pages
                .iter()
                .find(|p| p.id == page && !p.locked)
                .ok_or("Choose an unlocked page.")?;
            let origin = p
                .content_bounds()
                .map_or(Point::ZERO, |r| Point::new(r.right() + 96., r.y));
            let product = design.product;
            let name = design.name.clone();
            let panels = std::mem::take(&mut design.surfaces);
            let frame = if panels.is_empty() {
                let first = design.frame(&doc, origin)?;
                if product.multiple() {
                    let mut c = product.start(first);
                    c.name = name;
                    c
                } else {
                    first
                }
            } else {
                if !product.multiple() || panels.len() > 64 || !design.layers.is_empty() {
                    return Err("Use up to 64 surfaces on a multi-surface product and leave top-level layers empty.".into());
                }
                let mut frames = vec![];
                for p in panels {
                    let mut f = Design {
                        product,
                        name: p.name,
                        background: p.background,
                        layers: p.layers,
                        surfaces: vec![],
                    }
                    .frame(&doc, Point::ZERO)?;
                    f.surface.notes = p.notes;
                    f.surface.section = p.section;
                    f.surface.transition = p.transition;
                    frames.push(f);
                }
                product.collect(origin, &name, frames)
            };
            let id = doc.insert(page, frame)?;
            let ids: Vec<_> = doc.get(id).unwrap().surfaces().map(|f| f.id).collect();
            result = json!({"id":id,"surfaces":ids,"reports":assess(&doc,Some(id))?});
        }
        Action::Edit { edits } => {
            if !(1..=100).contains(&edits.len()) {
                return Err("Submit between 1 and 100 edits.".into());
            }
            let mut editor = Editor::new(doc);
            editor.edit("Agent edit", |scene| {
                edits.into_iter().try_for_each(|e| e.apply(&mut scene.doc))
            })?;
            doc = editor.scene.doc;
            result = json!({"reports":assess(&doc,None)?});
        }
        Action::Ignore {
            rule,
            layer,
            reason,
        } => {
            doc.ignore_here(rule, layer, reason)?;
            result = json!({"ignored":true});
        }
        Action::Restore { rule, layer } => {
            doc.restore_check(rule, layer);
            result = json!({"restored":true});
        }
        Action::Guide { guide, colors } => {
            canvas_core::brand::add_colors(&mut doc, colors)?;
            doc.design_md = guide;
            result = json!({"updated":true});
        }
        Action::SwitchLogo { id, source } => {
            doc.switch_variant(id, source)?;
            result = json!({"id":id});
        }
        Action::Rule { rule } => {
            let id = doc.add_rule(rule)?;
            result = json!({"id":id});
        }
        Action::Avatar { agent, seed } => {
            doc.agent_mut(agent)?.avatar = seed;
        }
        Action::Lesson {
            example,
            guide,
            rule,
        } => {
            let product = doc
                .get(example)
                .and_then(|p| p.product)
                .ok_or("Choose a product frame as the example.")?;
            if guide.trim().is_empty() {
                return Err("Include the project guide.".into());
            }
            let id = if let Some(r) = doc.rules.iter_mut().find(|r| r.spec == rule) {
                r.enabled = true;
                r.id
            } else {
                doc.add_rule(rule)?
            };
            let target = doc.rules.iter().find(|r| r.id == id).unwrap();
            let report = doc.evaluate_raw(target, Some(example));
            doc.design_md = guide;
            result =
                json!({"regression":id,"originalIssues":report.findings.len(),"product":product});
        }
        Action::Trial { lesson, design } => {
            let attempt = Attempt {
                guide: doc.design_md.clone(),
                design: design.frame(&doc, Point::ZERO)?,
            };
            let mut editor = Editor::new(doc);
            let outcome = editor.replay(&lesson, vec![attempt])?;
            doc = editor.scene.doc;
            let evaluation = outcome.attempts.last().ok_or("Missing evaluation.")?;
            result = json!({"id":outcome.accepted.or(outcome.review),"passed":evaluation.passed,
                "reproduced":outcome.reproduced,"checked":evaluation.target.checked,"skipped":evaluation.target.skipped,
                "issues":evaluation.target.findings.iter().chain(evaluation.other_rules.iter().flat_map(|r|&r.findings)).take(12).collect::<Vec<_>>()});
        }
    }
    doc.validate()?;
    Ok(json!({"document":doc,"result":result}))
}

// Each call gets its own Wasm instance and buffer. JS never owns or frees Rust
// allocations. It writes into the returned slice, then reads back the result.
#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::cell::RefCell;
    thread_local! {static BUFFER:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};}

    #[unsafe(no_mangle)]
    pub extern "C" fn reserve(len: usize) -> *mut u8 {
        BUFFER.with_borrow_mut(|buf| {
            buf.resize(len, 0);
            buf.as_mut_ptr()
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn run() -> *const u8 {
        BUFFER.with_borrow_mut(|buf| {
            let value =
                super::execute(buf).unwrap_or_else(|error| serde_json::json!({"error":error}));
            *buf = serde_json::to_vec(&value).expect("serializable output");
            buf.as_ptr()
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn length() -> usize {
        BUFFER.with_borrow(Vec::len)
    }
}
