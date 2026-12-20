use crate::{Align, Document, Id, Ink, Kind, Layer, Layout, Point, Rect, Scene};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

impl Document {
    /// Assign new identities to a copied subtree, including references within the copy.
    fn assign(&mut self, nodes: &mut [Layer]) {
        let mut ids = BTreeMap::new();
        for n in nodes.iter_mut() {
            n.visit_mut(&mut |n| {
                let id = self.reserve_id();
                if n.id != 0 {
                    ids.insert(n.id, id);
                }
                n.id = id;
            });
        }
        for n in nodes {
            n.visit_mut(&mut |n| {
                if let Kind::Instance { source, overrides } = &mut n.kind {
                    *source = ids.get(source).copied().unwrap_or(*source);
                    *overrides = std::mem::take(overrides)
                        .into_iter()
                        .map(|(id, t)| (ids.get(&id).copied().unwrap_or(id), t))
                        .collect();
                }
            });
        }
    }
    pub fn insert(&mut self, parent: Id, mut layer: Layer) -> Result<Id, String> {
        self.assign(std::slice::from_mut(&mut layer));
        let id = layer.id;
        self.attach(parent, layer)?;
        Ok(id)
    }
    fn attach(&mut self, parent: Id, n: Layer) -> Result<(), String> {
        let p = self.get_mut(parent).ok_or("Missing parent.")?;
        if !p.kind.container() || matches!(n.kind, Kind::Page) {
            return Err("Expected a container.".into());
        }
        p.children.push(n);
        Ok(())
    }
    fn remove(&mut self, id: Id) -> Option<Layer> {
        let parent = self.parent(id)?.id;
        let children = &mut self.get_mut(parent)?.children;
        let i = children.iter().position(|n| n.id == id)?;
        Some(children.remove(i))
    }
    pub fn resolved_instance(&self, n: &Layer) -> Option<Layer> {
        let Kind::Instance { source, overrides } = &n.kind else {
            return None;
        };
        let mut master = self.get(*source)?.clone();
        master.kind = Kind::Frame;
        master.hidden = n.hidden;
        master.locked = n.locked;
        master.id = n.id;
        master.name = n.name.clone();
        master.opacity *= n.opacity;
        master.resize(n.bounds, true);
        master.rotation = n.rotation;
        for (id, value) in overrides {
            if let Some(Layer {
                kind: Kind::Text(t),
                ..
            }) = master.get_mut(*id)
            {
                t.text = value.clone();
            }
        }
        Some(master)
    }
    pub fn detach(&mut self, id: Id) -> Result<(), String> {
        let source = self.get(id).ok_or("Missing instance.")?;
        let mut layer = self
            .resolved_instance(source)
            .ok_or("Select an instance.")?;
        self.assign(&mut layer.children);
        *self.get_mut(id).unwrap() = layer;
        Ok(())
    }
    fn detach_dependents(&mut self, id: Id) -> Result<(), String> {
        let Some(target) = self.get(id) else {
            return Ok(());
        };
        let mut instances = Vec::new();
        for p in &self.pages {
            p.visit(&mut |n| {
                if let Kind::Instance { source, .. } = n.kind
                    && target.get(source).is_some()
                    && target.get(n.id).is_none()
                {
                    instances.push(n.id);
                }
            });
        }
        for k in instances {
            self.detach(k)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    Front,
    Forward,
    Backward,
    Back,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub parent: Id,
    pub origin: Point,
    pub nodes: Vec<Layer>,
}

impl Scene {
    pub fn add_page(&mut self, copy: bool) {
        let mut page = if copy {
            self.page().clone()
        } else {
            Layer::page(format!("Page {}", self.doc.pages.len() + 1))
        };
        if copy {
            page.name.push_str(" copy");
        }
        self.doc.assign(std::slice::from_mut(&mut page));
        self.page = page.id;
        self.doc.pages.push(page);
        self.selection.clear();
    }
    pub fn remove_page(&mut self) -> Result<(), String> {
        if self.doc.pages.len() == 1 {
            return Err("Keep at least one page.".into());
        }
        self.doc.detach_dependents(self.page)?;
        self.doc.pages.retain(|p| p.id != self.page);
        self.go_to(self.doc.pages[0].id);
        Ok(())
    }
    pub fn add(&mut self, parent: Id, layer: Layer) -> Result<Id, String> {
        if !self.page().editable(parent) {
            return Err("This container is locked or hidden.".into());
        }
        let id = self.doc.insert(parent, layer)?;
        self.select(id, false);
        Ok(id)
    }
    pub fn instance(&mut self, source: Id, parent: Id, center: Point) -> Result<Id, String> {
        let master = self.doc.get(source).ok_or("Missing component.")?;
        let instance = Layer::new(
            Kind::Instance {
                source,
                overrides: BTreeMap::new(),
            },
            Rect::centered(center, master.bounds.size()),
        )
        .named(&master.name);
        self.add(parent, instance)
    }
    pub fn delete(&mut self) -> Result<(), String> {
        for id in std::mem::take(&mut self.selection) {
            if self.page().editable(id) && id != self.page {
                self.doc.detach_dependents(id)?;
                self.doc.remove(id);
            }
        }
        Ok(())
    }
    pub fn common_parent(&self) -> Option<Id> {
        let parent = self.page().parent(*self.selection.first()?)?;
        self.selection
            .iter()
            .all(|id| parent.children.iter().any(|n| n.id == *id))
            .then_some(parent.id)
    }
    pub fn copy(&self) -> Option<Clip> {
        let parent = self.common_parent().unwrap_or(self.page);
        let origin = self.page().position(parent)?;
        let mut nodes = vec![];
        self.page().visit(&mut |n| {
            if self.selection.contains(&n.id) {
                let mut copy = n.clone();
                copy.bounds = self
                    .page()
                    .world(n.id)
                    .unwrap()
                    .translated(Point::ZERO - origin);
                nodes.push(copy);
            }
        });
        (!nodes.is_empty()).then_some(Clip {
            parent,
            origin,
            nodes,
        })
    }
    pub fn paste(&mut self, clip: &Clip, delta: Point) -> Result<(), String> {
        let parent = if self.page().editable(clip.parent) {
            clip.parent
        } else {
            self.page
        };
        let offset = clip.origin - self.page().position(parent).unwrap() + delta;
        let mut nodes = clip.nodes.clone();
        self.doc.assign(&mut nodes);
        self.selection.clear();
        for mut n in nodes {
            n.bounds = n.bounds.translated(offset);
            self.selection.push(n.id);
            self.doc.attach(parent, n)?;
        }
        Ok(())
    }
    pub fn duplicate(&mut self, delta: Point) -> Result<(), String> {
        let clip = self.copy().ok_or("Select a layer.")?;
        self.paste(&clip, delta)
    }
    pub fn modify(&mut self, mut f: impl FnMut(&mut Layer)) {
        for id in self.selection.clone() {
            if self.page().editable(id)
                && let Some(n) = self.doc.get_mut(id)
            {
                f(n);
            }
        }
    }
    pub fn translate(&mut self, by: Point) {
        self.modify(|n| n.bounds = n.bounds.translated(by));
    }
    pub fn resize(&mut self, to: Rect, scale: bool) {
        let Some(from) = self.bounds() else {
            return;
        };
        for id in self.selection.clone() {
            if !self.page().editable(id) {
                continue;
            }
            let world = self.page().world(id).unwrap();
            let n = self.doc.get_mut(id).unwrap();
            let pos = world
                .map(from, to)
                .translated(n.bounds.origin() - world.origin());
            n.resize(pos, scale);
        }
    }
    pub fn reparent(&mut self, id: Id, new_parent: Id) -> Result<(), String> {
        let page = self.page();
        let Some(n) = page.get(id) else {
            return Err("Unknown layer.".into());
        };
        if !page.editable(id) || !page.editable(new_parent) || n.get(new_parent).is_some() {
            return Err("Invalid move.".into());
        }
        let r = page
            .world(id)
            .unwrap()
            .translated(Point::ZERO - page.position(new_parent).unwrap());
        let mut layer = self
            .doc
            .remove(id)
            .ok_or("Cannot move a page.".to_string())?;
        layer.bounds = r;
        self.doc.attach(new_parent, layer)
    }
    pub fn group(&mut self, kind: Kind) -> Result<Id, String> {
        if !self.editable() {
            return Err("Select unlocked layers.".into());
        }
        let parent = self
            .common_parent()
            .ok_or("Select layers in the same frame.")?;
        let id = self.doc.reserve_id();
        let siblings = &mut self.doc.get_mut(parent).unwrap().children;
        let mut picked = Vec::new();
        let mut kept = Vec::new();
        let mut index = 0;
        for n in std::mem::take(siblings) {
            if self.selection.contains(&n.id) {
                picked.push(n);
                index = kept.len();
            } else {
                kept.push(n);
            }
        }
        let r = picked
            .iter()
            .map(|n| n.bounds.rotated(n.rotation))
            .reduce(Rect::union)
            .unwrap();
        for n in &mut picked {
            n.bounds = n.bounds.translated(Point::ZERO - r.origin());
        }
        let mut group = Layer::new(kind, r);
        group.id = id;
        group.children = picked;
        group.fill = None;
        kept.insert(index, group);
        *siblings = kept;
        self.selection = vec![id];
        Ok(id)
    }
    pub fn ungroup(&mut self) -> Result<(), String> {
        let id = self.primary().ok_or("Select a group.")?.id;
        if !self.page().editable(id) || !self.primary().unwrap().kind.container() {
            return Err("Select an unlocked group.".into());
        }
        self.doc.detach_dependents(id)?;
        let parent = self.doc.parent(id).ok_or("Cannot ungroup the page.")?.id;
        let siblings = &mut self.doc.get_mut(parent).unwrap().children;
        let index = siblings.iter().position(|n| n.id == id).unwrap();
        let mut group = siblings.remove(index);
        self.selection.clear();
        for n in &mut group.children {
            n.bounds = n.bounds.translated(group.bounds.origin());
            self.selection.push(n.id);
        }
        siblings.splice(index..index, group.children);
        Ok(())
    }
    pub fn reorder(&mut self, order: Order) {
        let ids = self.selection.clone();
        self.page_mut().visit_mut(&mut |parent| {
            let nodes = &mut parent.children;
            let picked = |n: &Layer| ids.contains(&n.id) && !n.locked;
            match order {
                Order::Front => nodes.sort_by_key(&picked),
                Order::Back => nodes.sort_by_key(|n| !picked(n)),
                Order::Forward => {
                    for i in (1..nodes.len()).rev() {
                        if picked(&nodes[i - 1]) && !picked(&nodes[i]) {
                            nodes.swap(i - 1, i);
                        }
                    }
                }
                Order::Backward => {
                    for i in 1..nodes.len() {
                        if picked(&nodes[i]) && !picked(&nodes[i - 1]) {
                            nodes.swap(i - 1, i);
                        }
                    }
                }
            }
        });
    }
    pub fn align(&mut self, horizontal: bool, align: Align) {
        let Some(mut target) = self.bounds() else {
            return;
        };
        if self.selection.len() == 1 {
            let Some(id) = self.common_parent().filter(|&id| id != self.page) else {
                return;
            };
            target = self.page().world(id).unwrap();
        }
        let index = match align {
            Align::Start => 0,
            Align::Center => 1,
            Align::End => 2,
        };
        for id in self.selection.clone() {
            if !self.page().editable(id) {
                continue;
            }
            let b = self.page().world(id).unwrap();
            let n = self.doc.get_mut(id).unwrap();
            let delta = target.anchors(horizontal)[index]
                - b.rotated(n.rotation).anchors(horizontal)[index];
            if horizontal {
                n.bounds.x += delta;
            } else {
                n.bounds.y += delta;
            }
        }
    }
    pub fn distribute(&mut self, horizontal: bool) {
        if self.selection.len() < 3 || !self.editable() {
            return;
        }
        let mut items: Vec<_> = self
            .selection
            .iter()
            .map(|&id| (id, self.page().world(id).unwrap().anchors(horizontal)))
            .collect();
        items.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        let sum = items.iter().map(|(_, a)| a[2] - a[0]).sum::<f32>();
        let mut at = items[0].1[0];
        let gap = (items.last().unwrap().1[2] - at - sum) / (items.len() - 1) as f32;
        for (id, a) in items {
            let r = &mut self.doc.get_mut(id).unwrap().bounds;
            if horizontal {
                r.x += at - a[0];
            } else {
                r.y += at - a[0];
            }
            at += a[2] - a[0] + gap;
        }
    }
    pub fn auto_layout(&mut self) -> Result<(), String> {
        if !self.editable() {
            return Err("Select unlocked layers.".into());
        }
        if self.selection.len() != 1 || !self.primary().unwrap().kind.container() {
            self.group(Kind::Frame)?;
        }
        self.modify(|n| {
            if n.layout.is_some() {
                n.layout = None;
            } else {
                if matches!(n.kind, Kind::Group) {
                    n.kind = Kind::Frame;
                }
                n.layout = Some(Layout::default());
            }
        });
        Ok(())
    }
}
/// Typed, replayable inputs shared by the inspector and headless clients. No UI
/// coordinates, filesystem paths, scripts, or network calls enter the document.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    Insert {
        parent: Id,
        layer: Box<Layer>,
    },
    SetBounds {
        id: Id,
        bounds: Rect,
        #[serde(default)]
        scale: bool,
    },
    SetFill {
        id: Id,
        fill: Option<Ink>,
    },
    SetText {
        id: Id,
        text: String,
    },
    Rename {
        id: Id,
        name: String,
    },
    SetSwatch {
        id: Id,
        rgb: u32,
    },
    Remove {
        id: Id,
    },
    SetDesignGuide {
        markdown: String,
    },
    SetAvatar {
        id: Id,
        seed: u32,
    },
    Comment {
        agent: Id,
        page: Id,
        point: Point,
        text: String,
    },
    Reply {
        id: Id,
        text: String,
    },
    ResolveComment {
        id: Id,
        resolved: bool,
    },
    AddRule {
        spec: crate::lint::RuleSpec,
    },
    UpdateRule {
        id: Id,
        spec: crate::lint::RuleSpec,
    },
    EnableRule {
        id: Id,
        enabled: bool,
    },
    IgnoreHere {
        rule: Id,
        layer: Id,
        reason: String,
    },
    RestoreCheck {
        rule: Id,
        layer: Id,
    },
    RemoveRule {
        id: Id,
    },
    AddProduct {
        page: Id,
        product: crate::Product,
        origin: Point,
    },
    MakeInstance {
        source: Id,
        parent: Id,
        center: Point,
    },
}

impl Scene {
    pub fn apply(&mut self, edit: Edit) -> Result<(), String> {
        let node = |doc: &mut Document, id| doc.page_of(id).is_some_and(|p| p.editable(id));
        match edit {
            Edit::SetDesignGuide { markdown } => self.doc.design_md = markdown,
            Edit::Comment {
                agent,
                page,
                point,
                text,
            } => {
                let root = self
                    .doc
                    .pages
                    .iter()
                    .find(|p| p.id == page)
                    .ok_or("Unknown page.")?;
                let anchor = crate::Anchor::at(root, point, 0.);
                self.doc.comment(agent, anchor, text)?;
            }
            Edit::Reply { id, text } => self.doc.comment_mut(id)?.replies.push(crate::Reply {
                text,
                from_agent: true,
            }),
            Edit::ResolveComment { id, resolved } => self.doc.comment_mut(id)?.resolved = resolved,
            Edit::SetAvatar { id, seed } => self.doc.agent_mut(id)?.avatar = seed,
            Edit::AddRule { spec } => {
                self.doc.add_rule(spec)?;
            }
            Edit::UpdateRule { id, spec } => {
                let old = self
                    .doc
                    .rules
                    .iter_mut()
                    .find(|r| r.id == id)
                    .ok_or("Unknown rule.")?;
                if old.spec.check != spec.check
                    || old.spec.layer != spec.layer
                    || old.spec.product != spec.product
                {
                    self.doc.exceptions.retain(|x| x.rule != id);
                }
                old.spec = spec;
            }
            Edit::IgnoreHere {
                rule,
                layer,
                reason,
            } => self.doc.ignore_here(rule, layer, reason)?,
            Edit::RestoreCheck { rule, layer } => self.doc.restore_check(rule, layer),
            Edit::EnableRule { id, enabled } => {
                self.doc
                    .rules
                    .iter_mut()
                    .find(|r| r.id == id)
                    .ok_or("Unknown rule.")?
                    .enabled = enabled
            }
            Edit::RemoveRule { id } => {
                let index = self
                    .doc
                    .rules
                    .iter()
                    .position(|r| r.id == id)
                    .ok_or("Unknown rule.")?;
                self.doc.rules.remove(index);
            }
            Edit::AddProduct {
                page,
                product,
                origin,
            } => {
                if !self.doc.pages.iter().any(|p| p.id == page) {
                    return Err("Expected a page.".into());
                }
                self.doc.insert(page, product.frame(origin))?;
            }
            Edit::SetSwatch { id, rgb } => {
                self.doc
                    .swatches
                    .iter_mut()
                    .find(|c| c.id == id)
                    .ok_or("Unknown swatch.")?
                    .rgb = rgb;
            }
            Edit::Insert { parent, layer } => {
                if !node(&mut self.doc, parent) {
                    return Err("Unknown or locked parent.".into());
                }
                self.doc.insert(parent, *layer)?;
            }
            Edit::MakeInstance {
                source,
                parent,
                center,
            } => {
                self.instance(source, parent, center)?;
            }
            Edit::Remove { id } => {
                if !node(&mut self.doc, id) {
                    return Err("Unknown or locked layer.".into());
                }
                self.doc.detach_dependents(id)?;
                self.doc
                    .remove(id)
                    .ok_or("Cannot remove a page this way.")?;
            }
            Edit::Rename { id, name } => self.doc.get_mut(id).ok_or("Unknown layer.")?.name = name,
            change => {
                let id = match change {
                    Edit::SetBounds { id, .. }
                    | Edit::SetText { id, .. }
                    | Edit::SetFill { id, .. } => id,
                    _ => unreachable!(),
                };
                if !node(&mut self.doc, id) {
                    return Err("Unknown or locked layer.".into());
                }
                let n = self.doc.get_mut(id).unwrap();
                match change {
                    Edit::SetBounds { bounds, scale, .. } if bounds.is_valid() => {
                        n.resize(bounds, scale)
                    }
                    Edit::SetText { text, .. } => {
                        let Kind::Text(t) = &mut n.kind else {
                            return Err("Expected a text layer.".into());
                        };
                        t.text = text;
                    }
                    Edit::SetFill { fill, .. } if n.kind.can_fill() => {
                        n.fill = fill;
                        n.gradient = None;
                    }
                    _ => return Err("This change is invalid for the layer.".into()),
                }
            }
        }
        Ok(())
    }
}

impl crate::Editor {
    pub fn apply_batch(
        &mut self,
        label: &'static str,
        edits: impl IntoIterator<Item = Edit>,
    ) -> Result<(), String> {
        self.edit(label, |s| edits.into_iter().try_for_each(|op| s.apply(op)))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Above,
    Inside,
    Below,
}

impl Scene {
    /// Move a layer in the hierarchy without changing its position on the page.
    /// Children are stored in paint order, the reverse of the layer panel.
    pub fn move_relative(&mut self, id: Id, target: Id, where_to: Placement) -> Result<(), String> {
        if id == target {
            return Ok(());
        }
        let parent = if where_to == Placement::Inside {
            target
        } else {
            self.page().parent(target).ok_or("Missing target.")?.id
        };
        if !self.page().get(parent).is_some_and(|n| n.kind.container()) {
            return Err("Choose a group or frame.".into());
        }
        self.reparent(id, parent)?;
        if where_to != Placement::Inside {
            let children = &mut self.doc.get_mut(parent).unwrap().children;
            let moved = children.pop().unwrap();
            let index = children
                .iter()
                .position(|n| n.id == target)
                .ok_or("Can't move a layer inside itself.")?;
            children.insert(index + usize::from(where_to == Placement::Above), moved);
        }
        self.select(id, false);
        Ok(())
    }
}
