//! Platform-independent editor commands. A single commit has the same layout,
//! component, comment-anchor and validation rules on every client. Coordinates
//! from tools are in page space. Inspector fields use parent-relative bounds.
use canvas_core::{
    AgentModel, Align, Anchor, Contour, Document, Edit, Editor, Gradient, Id, Ink, Kind, Layer,
    Layout, Note, Order, Pin, Point, Product, Rect, Scene, Shadow, Stroke, Typography,
    fit_contours,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Command {
    AddPage {
        #[serde(default)]
        copy: bool,
    },
    DeletePage,
    Name {
        name: String,
    },
    AddColor {
        name: String,
        rgb: u32,
    },
    RemoveColor {
        id: Id,
    },
    Surface {
        root: Id,
        edit: canvas_core::SurfaceEdit,
    },
    ImportPdf {
        asset: canvas_core::brand::Asset,
    },
    AddProduct {
        product: Product,
        origin: Option<Point>,
    },
    Draw {
        kind: Kind,
        bounds: Rect,
        parent: Option<Id>,
        name: Option<String>,
    },
    Path {
        points: Vec<Point>,
        #[serde(default)]
        closed: bool,
        parent: Option<Id>,
    },
    Translate {
        by: Point,
    },
    Resize {
        bounds: Rect,
        #[serde(default)]
        scale: bool,
    },
    Delete,
    Duplicate {
        offset: Option<Point>,
    },
    Wrap {
        kind: Kind,
    },
    Ungroup,
    AutoLayout,
    Order {
        direction: Order,
    },
    Align {
        horizontal: bool,
        alignment: Align,
    },
    Distribute {
        horizontal: bool,
    },
    Reparent {
        id: Id,
        parent: Id,
    },
    Set {
        id: Id,
        property: Property,
    },
    MakeLogo {
        family: String,
        variant: String,
    },
    Place {
        source: Id,
        parent: Id,
        center: Point,
        width: Option<f32>,
    },
    SwitchLogo {
        id: Id,
        source: Id,
    },
    Detach {
        id: Id,
    },
    Agent {
        name: String,
        trainer: bool,
        avatar: u32,
    },
    Configure {
        agent: Id,
        name: Option<String>,
        model: Option<AgentModel>,
        trainer: Option<bool>,
    },
    Prompt {
        agent: Id,
        text: String,
        point: Option<Point>,
    },
    Reply {
        id: Id,
        text: String,
    },
    Apply {
        edit: Box<Edit>,
    },
}

#[derive(Deserialize)]
#[serde(
    tag = "field",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub(crate) enum Property {
    Name(String),
    Hidden(bool),
    Locked(bool),
    Bounds(Rect),
    Fill(Option<Ink>),
    Stroke(Option<Stroke>),
    Gradient(Option<Gradient>),
    Shadow(Option<Shadow>),
    Radius(f32),
    Rotation(f32),
    Opacity(f32),
    Clip(bool),
    Layout(Option<Layout>),
    Type(Typography),
    Horizontal(Pin),
    Vertical(Pin),
}

fn set(scene: &mut Scene, id: Id, p: Property) -> Result<(), String> {
    if !matches!(
        p,
        Property::Locked(_) | Property::Hidden(_) | Property::Name(_)
    ) && !scene.page().editable(id)
    {
        return Err("Select an unlocked layer.".into());
    }
    let layer = scene.page_mut().get_mut(id).ok_or("Missing layer.")?;
    match p {
        Property::Name(name) if !name.trim().is_empty() => layer.name = name,
        Property::Hidden(on) => layer.hidden = on,
        Property::Locked(on) => layer.locked = on,
        Property::Bounds(bounds) if bounds.is_valid() => layer.resize(bounds, false),
        Property::Fill(fill) if layer.kind.can_fill() => {
            layer.fill = fill;
            if fill.is_none() {
                layer.gradient = None;
            }
        }
        Property::Stroke(stroke) => layer.stroke = stroke,
        Property::Gradient(g) if layer.kind.can_fill() => {
            if g.is_some() && layer.fill.is_none() {
                layer.fill = Some(Ink::Rgb(0xFFFFFF));
            }
            layer.gradient = g;
        }
        Property::Shadow(shadow) => layer.shadow = shadow,
        Property::Radius(radius) => layer.radius = radius,
        Property::Opacity(opacity) => layer.opacity = opacity,
        Property::Rotation(angle) => layer.rotation = angle,
        Property::Clip(clip) if layer.kind.container() => layer.clip = clip,
        Property::Layout(layout) if layer.kind.container() => layer.layout = layout,
        Property::Type(style) if matches!(layer.kind, Kind::Text(_)) => {
            layer.kind = Kind::Text(style)
        }
        Property::Horizontal(pin) => layer.horizontal = pin,
        Property::Vertical(pin) => layer.vertical = pin,
        _ => return Err("This property is not available for this layer.".into()),
    }
    Ok(())
}

fn draw(s: &mut Scene, parent: Option<Id>, mut layer: Layer) -> Result<(), String> {
    let parent = parent.unwrap_or_else(|| s.page().container_at(layer.bounds.center(), &[]));
    if !layer.bounds.is_valid() {
        return Err("Choose a valid size.".into());
    }
    let origin = s.page().position(parent).ok_or("Missing parent.")?;
    layer.bounds = layer.bounds.translated(Point::ZERO - origin);
    s.add(parent, layer)?;
    Ok(())
}

impl Command {
    fn perform(self, s: &mut Scene, out: &mut Value) -> Result<(), String> {
        match self {
            Self::AddPage { copy } => s.add_page(copy),
            Self::DeletePage => s.remove_page()?,
            Self::Name { name } => s.doc.name = name.trim().into(),
            Self::AddColor { name, rgb } => {
                out["ink"] = json!(s.doc.add_color(name, rgb));
            }
            Self::RemoveColor { id } => s.doc.remove_color(id),
            Self::Surface { root, edit } => {
                if s.page().get(root).is_none() {
                    return Err("Choose a collection on this page.".into());
                }
                let id = s.doc.edit_surface(root, edit)?;
                s.select(id, false);
            }
            Self::ImportPdf { asset } => {
                let mut n = asset.artwork()?;
                if n.collection != Some(Product::Pdf) {
                    return Err("Choose a PDF.".into());
                }
                if let Some(b) = s.page().content_bounds() {
                    n.bounds.x = b.right() + 96.;
                    n.bounds.y = b.y;
                }
                s.add(s.page, n)?;
            }
            Self::AddProduct { product, origin } => {
                let at = origin.unwrap_or_else(|| {
                    s.page()
                        .content_bounds()
                        .map_or(Point::ZERO, |b| Point::new(b.right() + 96., b.y))
                });
                let mut layer = product.frame(at.round());
                if product.garment()
                    && let Some(paper) = s.doc.swatches.iter().max_by_key(|c| c.rgb.count_ones())
                {
                    layer.fill = Some(Ink::Swatch(paper.id));
                }
                let id = s.add(s.page, product.start(layer))?;
                if let Some(first) = s.doc.get(id).and_then(|root| root.surfaces().next()) {
                    s.select(first.id, false);
                }
            }
            Self::Draw {
                kind,
                bounds,
                parent,
                name,
            } => {
                if matches!(kind, Kind::Page | Kind::Instance { .. }) {
                    return Err("Use a page or component command.".into());
                }
                let mut layer = Layer::new(kind, bounds);
                if let Some(name) = name {
                    layer.name = name;
                }
                draw(s, parent, layer)?;
            }
            Self::Path {
                points,
                closed,
                parent,
            } => {
                if points.len() < 2 || points.len() > 65_536 {
                    return Err("Draw a path with at least two points.".into());
                }
                let mut paths = vec![Contour::polygon(points, closed)];
                let bounds = fit_contours(&mut paths);
                let mut layer = Layer::new(
                    Kind::Vector {
                        paths: Arc::new(paths),
                    },
                    bounds,
                );
                if !closed {
                    layer.fill = None;
                    layer.stroke = Some(Stroke {
                        ink: Ink::Rgb(0x202025),
                        width: 3.,
                    });
                }
                draw(s, parent, layer)?;
            }
            Self::Translate { by } => s.translate(by),
            Self::Resize { bounds, scale } => {
                if !bounds.is_valid() {
                    return Err("Choose a valid size.".into());
                }
                s.resize(bounds, scale);
            }
            Self::Delete => s.delete()?,
            Self::Duplicate { offset } => s.duplicate(offset.unwrap_or(Point::new(20., 20.)))?,
            Self::Wrap { kind } if matches!(kind, Kind::Group | Kind::Frame | Kind::Component) => {
                s.group(kind)?;
            }
            Self::Wrap { .. } => return Err("Choose a frame, group or component.".into()),
            Self::Ungroup => s.ungroup()?,
            Self::AutoLayout => s.auto_layout()?,
            Self::Order { direction } => s.reorder(direction),
            Self::Align {
                horizontal,
                alignment,
            } => s.align(horizontal, alignment),
            Self::Distribute { horizontal } => s.distribute(horizontal),
            Self::Reparent { id, parent } => s.reparent(id, parent)?,
            Self::Set { id, property } => set(s, id, property)?,
            Self::MakeLogo { family, variant } => {
                out["logo"] = json!(s.make_logo(&family, &variant)?);
            }
            Self::Place {
                source,
                parent,
                center,
                width,
            } => {
                let at = center - s.page().position(parent).ok_or("Missing frame.")?;
                let id = s.instance(source, parent, at)?;
                if let Some(w) = width {
                    let n = s.doc.get_mut(id).unwrap();
                    let size = n.bounds.size() * (w / n.bounds.w);
                    n.bounds = Rect::centered(at, size);
                }
            }
            Self::SwitchLogo { id, source } => s.doc.switch_variant(id, source)?,
            Self::Detach { id } => s.doc.detach(id)?,
            Self::Agent {
                name,
                trainer,
                avatar,
            } => {
                out["agent"] = json!(s.doc.add_agent(name, trainer, avatar));
            }
            Self::Configure {
                agent,
                name,
                model,
                trainer,
            } => {
                let profile = s.doc.agent_mut(agent)?;
                if let Some(name) = name {
                    profile.name = name.trim().into();
                }
                if let Some(model) = model {
                    profile.model = model;
                }
                if let Some(trainer) = trainer {
                    profile.trainer = trainer;
                }
            }
            Self::Prompt { agent, text, point } => {
                let text = text.trim().to_string();
                if let Some(point) = point {
                    let anchor = Anchor::at(s.page(), point, 0.);
                    out["pin"] = json!(s.doc.comment(agent, anchor, text)?);
                } else {
                    let layer = s.primary().map(|n| n.id).unwrap_or(s.page);
                    let context = s
                        .primary()
                        .map(|n| format!("{} / {}", s.page().name, n.name))
                        .unwrap_or_else(|| s.page().name.clone());
                    let profile = s.doc.agent_mut(agent)?;
                    profile.notes.push(Note {
                        text,
                        context,
                        feedback: profile.trainer,
                        answer: None,
                        trace: vec![],
                        pause: None,
                        pin: None,
                        layer: Some(layer),
                    });
                }
                out["note"] = json!(s.doc.agent(agent).unwrap().notes.len() - 1);
            }
            Self::Reply { id, text } => {
                let thread = s.doc.comment_mut(id)?;
                thread.replies.push(canvas_core::Reply {
                    text: text.trim().into(),
                    from_agent: false,
                });
                thread.resolved = false;
            }
            Self::Apply { edit } => s.apply(*edit)?,
        }
        Ok(())
    }
}
fn editor(doc: Document, page: Id, selection: &[Id]) -> Result<Editor, String> {
    let mut e = Editor::new(doc);
    if !e.scene.doc.pages.iter().any(|n| n.id == page) {
        return Err("Unknown page.".into());
    }
    e.scene.go_to(page);
    for id in selection {
        if !e.scene.selection.contains(id) {
            e.scene.select(*id, true);
        }
    }
    Ok(e)
}

pub(crate) fn update(
    doc: Document,
    page: Id,
    selection: Vec<Id>,
    commands: Vec<Command>,
) -> Result<Value, String> {
    if commands.is_empty() || commands.len() > 512 {
        return Err("Use between one and 512 commands.".into());
    }
    let mut editor = editor(doc, page, &selection)?;
    let mut out = json!({});
    editor.edit("Canvas edit", |s| {
        commands
            .into_iter()
            .try_for_each(|c| c.perform(s, &mut out))
    })?;
    let Scene {
        doc,
        page,
        selection,
    } = editor.scene;
    out["page"] = page.into();
    out["selection"] = json!(selection);
    Ok(json!({"document":doc,"result":out}))
}

pub(crate) fn export(
    doc: Document,
    page: Id,
    selection: Vec<Id>,
    scale: f32,
) -> Result<Value, String> {
    if !(0.01..=32.).contains(&scale) {
        return Err("Choose a valid scale.".into());
    }
    let state = editor(doc, page, &selection)?.scene;
    let art = state.artwork()?;
    Ok(json!({"name":art.name,"size":art.size,"svg":art.svg(&state.doc,scale)}))
}

pub(crate) fn view(doc: &Document, page: Id) -> Result<Value, String> {
    // Keep the original tree for editing. Only expand visible instances for
    // rendering, and keep normalized vector geometry the same on each target.
    fn paint(doc: &Document, n: &mut Layer) {
        if n.hidden {
            n.children.clear();
            return;
        }
        if let Some(master) = doc.resolved_instance(n) {
            *n = master;
        }
        if matches!(n.kind, Kind::Line { .. } | Kind::Polygon { .. }) {
            n.kind = Kind::Vector {
                paths: Arc::new(n.contours()),
            };
        }
        for child in &mut n.children {
            paint(doc, child);
        }
    }
    let page = doc
        .pages
        .iter()
        .find(|n| n.id == page)
        .ok_or("Unknown page.")?;
    let mut render = page.clone();
    paint(doc, &mut render);
    let pins:Vec<_>=doc.comments().filter_map(|(agent,n,c)|{
        let point=c.anchor.position(page)?;
        Some(json!({"agent":agent.id,"id":c.id,"point":point,"resolved":c.resolved,"text":n.text}))
    }).collect();
    Ok(json!({"page":render,"pins":pins,"bounds":page.content_bounds()}))
}
