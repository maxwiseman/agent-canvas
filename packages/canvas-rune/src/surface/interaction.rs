use super::{Camera, Field, Studio, Tool};
use canvas_core::{
    Contour, Id, Ink, Kind, Layer, Point, Rect, Stroke, Typography, Vertex, fit_contours,
};
use rune::{Cursor, Drag, Phase, PointerButton, Tx};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeHandle {
    pub contour: usize,
    pub index: usize,
    /// -1 is the incoming control, 0 is the anchor and 1 is outgoing.
    pub arm: i8,
}

#[derive(Clone, Copy)]
pub struct Guide {
    pub a: Point,
    pub b: Point,
}

#[derive(Clone, Copy, Debug)]
pub struct Handle {
    pub x: i8,
    pub y: i8,
}

pub const HANDLES: [Handle; 8] = [
    Handle { x: -1, y: -1 },
    Handle { x: 1, y: -1 },
    Handle { x: 1, y: 1 },
    Handle { x: -1, y: 1 },
    Handle { x: 0, y: -1 },
    Handle { x: 1, y: 0 },
    Handle { x: 0, y: 1 },
    Handle { x: -1, y: 0 },
];

impl Handle {
    pub fn point(self, b: Rect) -> Point {
        b.center() + b.size().scaled(self.x as f32 * 0.5, self.y as f32 * 0.5)
    }
    pub fn cursor(self) -> Cursor {
        match (self.x, self.y) {
            (0, _) => Cursor::ResizeNs,
            (_, 0) => Cursor::ResizeEw,
            (a, b) if a == b => Cursor::ResizeNwse,
            _ => Cursor::ResizeNesw,
        }
    }
    fn resized(self, b: Rect, delta: Point, angle: f32, lock: bool, alt: bool) -> Rect {
        let delta = delta.rotate(-angle.to_radians());
        let factor = if alt { 2. } else { 1. };
        let mut w = (b.w + factor * delta.x * self.x as f32).max(1.);
        let mut h = (b.h + factor * delta.y * self.y as f32).max(1.);
        if lock {
            if self.x == 0 || self.y != 0 && (h / b.h - 1.).abs() > (w / b.w - 1.).abs() {
                w = h * b.w / b.h;
            } else {
                h = w * b.h / b.w;
            }
        }
        let size = Point::new(w.round().max(1.), h.round().max(1.));
        let shift = (size - b.size())
            .scaled(self.x as f32 * 0.5, self.y as f32 * 0.5)
            .rotate(angle.to_radians());
        Rect::centered(b.center() + if alt { Point::ZERO } else { shift }, size)
    }
}

// Normalize Rune pointer input and UIKit's coalesced touch stream once.
pub(crate) struct StrokeInput {
    pub phase: Phase,
    pub point: Point,
    pub start: Point,
    pub delta: Point,
    pub clicks: u32,
    pub mods: rune::Mods,
    pub cancelled: bool,
}

pub enum Gesture {
    Pan(Camera),
    Move {
        base: Rect,
        duplicate: bool,
        targets: Vec<Rect>,
        pivot: Option<Id>,
    },
    Resize {
        base: Rect,
        handle: Handle,
        angle: f32,
        targets: Vec<Rect>,
    },
    Rotate {
        base: Rect,
        start: f32,
    },
    Marquee {
        initial: Vec<Id>,
        rect: Rect,
        parent: Id,
    },
    Create {
        parent: Id,
        id: Id,
    },
    Pencil {
        points: Vec<Point>,
    },
    Pen,
    Node {
        id: Id,
        handle: NodeHandle,
    },
}

fn heading(v: Point) -> f32 {
    v.y.atan2(v.x).to_degrees()
}
fn axis_locked(mut delta: Point) -> Point {
    if delta.x.abs() >= delta.y.abs() {
        delta.y = 0.;
    } else {
        delta.x = 0.;
    }
    delta
}

impl Tool {
    fn layer(self, zoom: f32) -> Layer {
        let (kind, w, h) = match self {
            Tool::Frame => (Kind::Frame, 360., 480.),
            Tool::Section => (Kind::Section, 560., 420.),
            Tool::Ellipse => (Kind::Ellipse, 100., 100.),
            Tool::Polygon => (
                Kind::Polygon {
                    sides: 6,
                    inner: None,
                },
                100.,
                100.,
            ),
            Tool::Star => (
                Kind::Polygon {
                    sides: 5,
                    inner: Some(0.46),
                },
                100.,
                100.,
            ),
            Tool::Line | Tool::Arrow => (
                Kind::Line {
                    reverse: false,
                    arrow: self == Tool::Arrow,
                },
                128.,
                1.,
            ),
            Tool::Text => {
                let size = (22. / zoom).round().clamp(8., 256.);
                (
                    Kind::Text(Typography::new("Text", size)),
                    size * 6.,
                    (size * 1.4).ceil(),
                )
            }
            _ => (Kind::Rectangle, 100., 100.),
        };
        Layer::new(kind, Rect::new(0., 0., w, h))
    }
}

impl Studio {
    pub fn angle(&self) -> f32 {
        if self.scene().selection.len() == 1 {
            self.scene().primary().map_or(0., |n| n.rotation)
        } else {
            0.
        }
    }
    pub fn rotatable(&self) -> bool {
        self.scene().selection.len() == 1
            && self
                .scene()
                .primary()
                .is_some_and(|n| !n.kind.container() && !matches!(n.kind, Kind::Instance { .. }))
    }
    pub fn handle_at(&self, p: Point) -> Option<Handle> {
        let c = self.camera(self.stage.size());
        let b = c.rect(self.scene().bounds()?, self.stage.size());
        let p = p.at(b.center(), -self.angle());
        HANDLES.into_iter().find(|h| {
            (h.x != 0 || b.w > 28.)
                && (h.y != 0 || b.h > 28.)
                && (h.point(b) - p).len() < if cfg!(target_os = "ios") { 13. } else { 6. }
        })
    }
    pub fn rotation_at(&self, p: Point) -> bool {
        let Some(b) = self.scene().bounds() else {
            return false;
        };
        if !self.rotatable() {
            return false;
        }
        let b = self.camera(self.stage.size()).rect(b, self.stage.size());
        let p = p.at(b.center(), -self.angle());
        (p - Point::new(b.center().x, b.y - 22.)).len()
            <= if cfg!(target_os = "ios") { 10. } else { 7. }
    }
    pub fn hit(&self, p: Point, deep: bool) -> Option<Id> {
        let c = self.camera(self.stage.size());
        for n in self
            .page()
            .children
            .iter()
            .rev()
            .filter(|n| n.kind.frame() && !n.hidden && !n.locked)
        {
            let b = c.rect(n.bounds, self.stage.size());
            if Rect::new(
                b.x,
                b.y - 24.,
                b.w.min(n.name.chars().count() as f32 * 8. + 20.),
                23.,
            )
            .contains(p)
            {
                return Some(n.id);
            }
        }
        self.page()
            .hit(c.world(p, self.stage.size()), 2. / c.zoom, deep)
    }
    pub fn stage_cursor(&self) -> Cursor {
        if matches!(self.drag, Some(Gesture::Pan(_))) {
            return Cursor::Grabbing;
        }
        if self.space || self.tool == Tool::Hand {
            return Cursor::Grab;
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
        if self.eyedrop.is_some() {
            return Cursor::Crosshair;
        }
        if self.tool == Tool::Text {
            return Cursor::Text;
        }
        if self.tool != Tool::Select || self.nodes.is_some() {
            return Cursor::Crosshair;
        }
        if let Some(p) = self.pointer
            && self.scene().editable()
        {
            if let Some(handle) = self.handle_at(p) {
                return handle.cursor();
            }
            if self.rotation_at(p) {
                return Cursor::Move;
            }
        }
        Cursor::Default
    }
    fn targets(&self) -> Vec<Rect> {
        if !self.snap {
            return Vec::new();
        }
        let mut rects = Vec::new();
        let parent = self.scene().common_parent().unwrap_or(self.scene().page);
        let container = self.page().get(parent).unwrap();
        let offset = self.page().position(parent).unwrap();
        if parent != self.scene().page {
            rects.push(self.page().world(parent).unwrap());
        }
        for n in &container.children {
            if !n.hidden && !self.scene().selection.contains(&n.id) {
                rects.push(n.bounds.rotated(n.rotation).translated(offset));
            }
        }
        rects
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    pub fn add_preset(&mut self, name: &str, w: f32, h: f32) {
        let origin = if let Some(r) = self.page().content_bounds() {
            Point::new(r.right() + 80., r.y)
        } else {
            self.camera(self.stage.size()).center - Point::new(w, h) * 0.5
        };
        let n = Layer::new(
            Kind::Frame,
            Rect::new(origin.x.round(), origin.y.round(), w, h),
        )
        .named(name);
        self.edit("Add frame", |s| s.add(s.page, n).map(|_| ()));
        self.choose(Tool::Select);
        self.fit(false);
    }
    pub fn drag_canvas(&mut self, d: &mut Drag, tx: &mut Tx) {
        self.stroke(
            &StrokeInput {
                phase: d.phase,
                point: Point::new(d.x, d.y),
                start: Point::new(d.start_x, d.start_y),
                delta: Point::new(d.dx, d.dy),
                clicks: d.clicks,
                mods: d.press_mods(),
                cancelled: d.cancelled(),
            },
            tx,
        );
    }
    pub(crate) fn stroke(&mut self, d: &StrokeInput, tx: &mut Tx) {
        tx.instant();
        let p = d.point;
        if d.phase == Phase::Down {
            self.finish_field(true);
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            {
                self.picker = None;
            }
            self.guides.clear();
            self.hover = None;
            self.freeze();
            tx.blur();
        }
        self.pointer = Some(p);
        let c = self.camera(self.stage.size());
        let world = c.world(p, self.stage.size());
        let start = c.world(d.start, self.stage.size());
        if d.phase == Phase::Down {
            self.down(d, p, world, c, tx);
            return;
        }
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let screen_delta = d.delta;
        let moved = screen_delta.len() >= 2.;
        let delta = screen_delta / c.zoom;
        let mods = tx.mods();
        if d.cancelled {
            match drag {
                Gesture::Pan(cam) => self.camera = Some(cam),
                Gesture::Marquee { initial, .. } => self.editor.scene.selection = initial,
                Gesture::Pen => {
                    self.path.pop();
                }
                _ => self.editor.cancel(),
            }
            self.guides.clear();
            return;
        }
        let up = d.phase == Phase::Up;
        self.guides.clear();
        let mut edit_text = None;
        match &mut drag {
            Gesture::Pan(cam) => {
                if cfg!(target_os = "ios") && up && !moved && self.tool == Tool::Select {
                    self.editor.scene.selection.clear();
                }
                self.camera = Some(Camera {
                    center: cam.center - delta,
                    ..*cam
                })
            }
            Gesture::Move {
                base,
                duplicate,
                targets,
                pivot,
            } => {
                self.editor.reset_preview();
                if moved {
                    let mut diff = if mods.shift {
                        axis_locked(delta)
                    } else {
                        delta
                    };
                    diff = diff.round();
                    if !mods.cmd {
                        let snap = snap_rect(
                            base.translated(diff),
                            targets,
                            None,
                            5. / c.zoom,
                            &mut self.guides,
                        );
                        diff = diff
                            + if mods.shift {
                                if diff.x == 0. {
                                    Point::new(0., snap.y)
                                } else {
                                    Point::new(snap.x, 0.)
                                }
                            } else {
                                snap
                            };
                    }
                    if *duplicate {
                        if let Err(err) = self.editor.scene.duplicate(diff) {
                            self.error = Some(err);
                        }
                    } else {
                        self.editor.scene.translate(diff);
                    }
                    if up {
                        self.drop_in_frame(world);
                    }
                } else if up && let Some(id) = *pivot {
                    self.select(id, false);
                }
            }
            Gesture::Resize {
                base,
                handle,
                angle,
                targets,
            } => {
                self.editor.reset_preview();
                if moved {
                    let lock = mods.shift || self.constrain;
                    let mut b = handle.resized(*base, delta, *angle, lock, mods.alt);
                    if !mods.cmd && *angle == 0. && !lock && !mods.alt {
                        let snap =
                            snap_rect(b, targets, Some(*handle), 5. / c.zoom, &mut self.guides);
                        b = handle.resized(*base, delta.round() + snap, *angle, false, false);
                    }
                    self.editor.scene.resize(b, false);
                }
            }
            Gesture::Rotate { base, start: from } => {
                let degrees = heading(world - base.center()) - *from;
                let step = if mods.shift { 15. } else { 0.1 };
                let snapped = (degrees / step).round() * step;
                self.editor
                    .scene
                    .modify(|n| n.rotation = (snapped + 180.).rem_euclid(360.) - 180.);
            }
            Gesture::Marquee {
                initial,
                rect,
                parent,
            } => {
                *rect = Rect::between(start, world);
                let offset = self.page().position(*parent).unwrap_or_default();
                let mut ids = initial.clone();
                if !d.mods.shift {
                    ids.clear();
                }
                if moved && let Some(group) = self.page().get(*parent) {
                    for n in &group.children {
                        let b = n.bounds.rotated(n.rotation).translated(offset);
                        if n.hidden || n.locked || !rect.intersects(b) {
                            continue;
                        }
                        if !n.kind.frame() || (rect.contains(b.origin()) && rect.contains(b.end()))
                        {
                            if !ids.contains(&n.id) {
                                ids.push(n.id);
                            }
                        } else {
                            select_children(n, b.origin(), *rect, &mut ids);
                        }
                    }
                }
                self.editor.scene.selection.clear();
                for id in ids {
                    self.editor.scene.select(id, true);
                }
            }
            Gesture::Create { parent, id } => {
                let origin = self.page().position(*parent).unwrap();
                let n = self.editor.scene.doc.get_mut(*id).unwrap();
                if moved {
                    let mut offset = delta;
                    if mods.shift {
                        if matches!(n.kind, Kind::Line { .. }) {
                            let angle = (heading(offset) / 45.).round() * 45.;
                            offset = Point::new(offset.len(), 0.).rotate(angle.to_radians());
                        } else {
                            let k = offset.x.abs().max(offset.y.abs());
                            offset = Point::new(k * offset.x.signum(), k * offset.y.signum());
                        }
                    }
                    if let Kind::Line { reverse, .. } = &mut n.kind {
                        *reverse = offset.x * offset.y < 0.;
                    }
                    let a = if mods.alt { start - offset } else { start };
                    n.bounds =
                        Rect::between((a - origin).round(), (start + offset - origin).round())
                            .with_min_size();
                }
                if up {
                    if matches!(n.kind, Kind::Text(_)) {
                        edit_text = Some(n.id);
                    }
                    if matches!(n.kind, Kind::Frame | Kind::Section) {
                        self.enclose(*parent, *id);
                    }
                    self.tool = Tool::Select;
                }
            }
            Gesture::Pencil { points } => {
                if (world - *points.last().unwrap()).len() * c.zoom >= 1.5 {
                    points.push(world);
                }
                if up {
                    self.path = points.iter().copied().map(Vertex::corner).collect();
                    self.finish_path(false);
                }
            }
            Gesture::Pen => {
                if let Some(last) = self.path.last_mut() {
                    *last = Vertex::smooth(last.at, if moved { delta } else { Point::ZERO });
                }
            }
            Gesture::Node { id, handle } => {
                self.editor.reset_preview();
                if moved {
                    self.move_node(*id, *handle, delta, mods.alt);
                }
            }
        }
        if up {
            self.guides.clear();
            if let Err(err) = self.editor.commit() {
                self.error = Some(err);
            }
            self.reconcile();
            self.reveal();
            if let Some(id) = edit_text {
                self.start_field(Field::Text(id), tx);
            }
        } else {
            self.drag = Some(drag);
        }
    }
    fn down(&mut self, d: &StrokeInput, p: Point, world: Point, c: Camera, tx: &mut Tx) {
        let mods = d.mods;
        if self.space || self.tool == Tool::Hand || tx.button() == PointerButton::Middle {
            self.drag = Some(Gesture::Pan(c));
            return;
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
        if let Some(target) = self.eyedrop.take() {
            if let Some(id) = self.hit(p, true)
                && let Some(fill) = self.page().get(id).and_then(|n| n.fill)
            {
                self.set_color(target, fill);
            }
            return;
        }
        match self.tool {
            Tool::Comment => {
                self.start_comment(world, tx);
                return;
            }
            Tool::Select => {}
            Tool::Pencil => {
                self.drag = Some(Gesture::Pencil {
                    points: vec![world],
                });
                return;
            }
            Tool::Pen => {
                if self.path.len() >= 3 && (self.path[0].at - world).len() * c.zoom < 8. {
                    self.finish_path(true);
                    return;
                }
                if d.clicks >= 2 && self.path.len() >= 2 {
                    self.finish_path(false);
                    return;
                }
                let at = if mods.shift
                    && let Some(n) = self.path.last()
                {
                    let v = world - n.at;
                    n.at + Point::new(v.len(), 0.)
                        .rotate(((heading(v) / 45.).round() * 45.).to_radians())
                } else {
                    world
                };
                self.path.push(Vertex::corner(at));
                self.drag = Some(Gesture::Pen);
                return;
            }
            _ => {
                if self.tool == Tool::Text
                    && let Some(id) = self.hit(p, true)
                    && matches!(self.page().get(id).map(|n| &n.kind), Some(Kind::Text(_)))
                {
                    self.select(id, false);
                    self.tool = Tool::Select;
                    self.start_field(Field::Text(id), tx);
                    return;
                }
                let parent = if self.tool == Tool::Section {
                    self.scene().page
                } else {
                    self.page().container_at(world, &[])
                };
                let mut layer = self.tool.layer(c.zoom);
                let local = (world - self.page().position(parent).unwrap()).round();
                layer.bounds = layer.bounds.translated(local);
                let number = self
                    .page()
                    .get(parent)
                    .unwrap()
                    .children
                    .iter()
                    .filter(|n| n.kind.name() == layer.kind.name())
                    .count()
                    + 1;
                layer.name = format!("{} {number}", layer.name);
                self.editor.begin("Draw layer");
                match self.editor.scene.add(parent, layer) {
                    Ok(id) => self.drag = Some(Gesture::Create { parent, id }),
                    Err(msg) => {
                        self.editor.cancel();
                        self.error = Some(msg);
                    }
                }
                self.collapsed.remove(&parent);
                return;
            }
        }
        if let Some(id) = self.nodes {
            if let Some(handle) = self.node_at(world, 6. / c.zoom) {
                self.node = Some(handle);
                self.editor.begin("Move point");
                self.drag = Some(Gesture::Node { id, handle });
                return;
            }
            if d.clicks >= 2 && self.insert_point(id, world, 7. / c.zoom) {
                return;
            }
            if self.hit(p, true) == Some(id) {
                self.node = None;
                return;
            }
            self.nodes = None;
            self.node = None;
        }
        if self.scene().editable()
            && let Some(base) = self.scene().bounds()
        {
            if self.rotation_at(p) {
                self.editor.begin("Rotate");
                self.drag = Some(Gesture::Rotate {
                    base,
                    start: heading(world - base.center()) - self.angle(),
                });
                return;
            }
            if let Some(handle) = self.handle_at(p) {
                self.editor.begin("Resize");
                self.drag = Some(Gesture::Resize {
                    base,
                    handle,
                    angle: self.angle(),
                    targets: self.targets(),
                });
                return;
            }
        }
        let hit = self.hit(p, mods.cmd || d.clicks >= 2);
        if let Some(id) = hit {
            if d.clicks >= 2
                && let Some(n) = self.page().get(id)
            {
                match &n.kind {
                    Kind::Text(_) => {
                        self.select(id, false);
                        self.start_field(Field::Text(id), tx);
                        return;
                    }
                    Kind::Vector { .. } => {
                        self.select(id, false);
                        self.nodes = Some(id);
                        return;
                    }
                    Kind::Instance { source, .. } => {
                        self.go_to_layer(*source);
                        return;
                    }
                    _ => {}
                }
            }
            let mut pivot = None;
            if !self.scene().selection.contains(&id) || mods.shift {
                self.select(id, mods.shift);
                if !self.scene().selection.contains(&id) {
                    return;
                }
            } else if self.scene().selection.len() > 1 {
                pivot = Some(id);
            }
            if !self.scene().editable() {
                return;
            }
            let Some(base) = self.scene().bounds() else {
                return;
            };
            self.editor
                .begin(if mods.alt { "Duplicate" } else { "Move" });
            self.drag = Some(Gesture::Move {
                base,
                duplicate: mods.alt,
                targets: self.targets(),
                pivot,
            });
        } else {
            if cfg!(target_os = "ios") {
                self.drag = Some(Gesture::Pan(c));
                return;
            }
            let initial = self.scene().selection.clone();
            if !mods.shift {
                self.editor.scene.selection.clear();
            }
            self.drag = Some(Gesture::Marquee {
                initial,
                rect: Rect::between(world, world),
                parent: self.scene().page,
            });
        }
    }

    fn drop_in_frame(&mut self, world: Point) {
        let ids = self.scene().selection.clone();
        let parent = self.page().container_at(world, &ids);
        for id in ids {
            let Some(n) = self.page().get(id) else {
                continue;
            };
            if n.kind.frame() {
                continue;
            }
            let Some(old) = self.page().parent(id) else {
                continue;
            };
            if old.id == parent || matches!(old.kind, Kind::Group | Kind::Component) {
                continue;
            }
            if let Err(e) = self.editor.scene.reparent(id, parent) {
                self.error = Some(e);
            }
        }
    }
    fn enclose(&mut self, parent: Id, id: Id) {
        let rect = self.page().get(id).unwrap().bounds;
        let ids = self
            .page()
            .get(parent)
            .unwrap()
            .children
            .iter()
            .filter_map(|n| {
                let b = n.bounds.rotated(n.rotation);
                (n.id != id
                    && !n.locked
                    && !n.hidden
                    && rect.contains(b.origin())
                    && rect.contains(b.end()))
                .then_some(n.id)
            })
            .collect::<Vec<_>>();
        for child in ids {
            let _ = self.editor.scene.reparent(child, id);
        }
    }
    pub fn go_to_layer(&mut self, id: Id) {
        if let Some(p) = self.doc().page_of(id) {
            let page = p.id;
            self.switch_page(page);
            self.select(id, false);
            self.fit(true);
        }
    }
    pub fn finish_path(&mut self, closed: bool) {
        let points = std::mem::take(&mut self.path);
        if points.len() < 2 {
            return;
        }
        let mut paths = vec![Contour {
            vertices: points,
            closed,
        }];
        let bounds = fit_contours(&mut paths);
        let parent = self.page().container_at(bounds.center(), &[]);
        let r = bounds.translated(Point::ZERO - self.page().position(parent).unwrap());
        let mut layer = Layer::new(
            Kind::Vector {
                paths: paths.into(),
            },
            r,
        );
        let ink = Ink::Rgb(0x222226);
        layer.fill = closed.then_some(ink);
        layer.stroke = (!closed).then_some(Stroke {
            ink,
            width: (2. / self.camera(self.stage.size()).zoom).max(1.),
        });
        self.edit("Draw path", |s| s.add(parent, layer).map(|_| ()));
        self.tool = Tool::Select;
        self.reveal();
    }
    pub fn node_at(&self, world: Point, tolerance: f32) -> Option<NodeHandle> {
        let id = self.nodes?;
        let n = self.page().get(id)?;
        let rect = self.page().world(id)?;
        let p = world.at(rect.center(), -n.rotation);
        let Kind::Vector { paths } = &n.kind else {
            return None;
        };
        let mut nearest = None;
        let mut dist = tolerance;
        for (contour, path) in paths.iter().enumerate() {
            for (index, v) in path.vertices.iter().enumerate() {
                let selected = self
                    .node
                    .is_some_and(|h| h.index == index && h.contour == contour);
                for (arm, at) in [(0, v.at), (-1, v.incoming), (1, v.outgoing)] {
                    if arm != 0 && (!selected || at == v.at) {
                        continue;
                    }
                    let d = (at.placed_in(rect) - p).len();
                    if d < dist {
                        dist = d;
                        nearest = Some(NodeHandle {
                            contour,
                            index,
                            arm,
                        });
                    }
                }
            }
        }
        nearest
    }
    fn move_node(&mut self, id: Id, h: NodeHandle, delta: Point, alt: bool) {
        self.editor.scene.modify(|n| {
            if n.id != id {
                return;
            }
            let r = n.bounds;
            let d = delta
                .rotate(-n.rotation.to_radians())
                .scaled(1. / r.w, 1. / r.h);
            let Kind::Vector { paths } = &mut n.kind else {
                return;
            };
            let paths = Arc::make_mut(paths);
            let v = &mut paths[h.contour].vertices[h.index];
            match h.arm {
                0 if alt => *v = Vertex::smooth(v.at, d),
                0 => *v = v.map(|p| p + d),
                -1 => {
                    v.incoming = v.incoming + d;
                    if !alt {
                        v.outgoing = v.at * 2. - v.incoming;
                    }
                }
                _ => {
                    v.outgoing = v.outgoing + d;
                    if !alt {
                        v.incoming = v.at * 2. - v.outgoing;
                    }
                }
            }
            for path in paths.iter_mut() {
                path.map(|p| p.placed_in(r));
            }
            let b = fit_contours(paths);
            n.bounds = b.translated(b.center().at(r.center(), n.rotation) - b.center());
        });
    }
    fn insert_point(&mut self, id: Id, p: Point, tol: f32) -> bool {
        let n = self.page().get(id).unwrap();
        let r = self.page().world(id).unwrap();
        let p = p.at(r.center(), -n.rotation);
        let Kind::Vector { paths } = &n.kind else {
            return false;
        };
        let mut target = None;
        let mut min = tol;
        for (i, path) in paths.iter().enumerate() {
            for (j, (a, b)) in path.segments().enumerate() {
                let segment = Contour {
                    vertices: vec![a, b],
                    closed: false,
                };
                let pts = segment.flatten(r, 32);
                for (k, pair) in pts.windows(2).enumerate() {
                    let dist = p.distance_to_segment(pair[0], pair[1]);
                    if dist < min {
                        min = dist;
                        let along = ((p - pair[0]).len() / (pair[1] - pair[0]).len().max(1e-6))
                            .clamp(0., 1.);
                        target = Some((i, j, (k as f32 + along) / (pts.len() - 1) as f32));
                    }
                }
            }
        }
        if let Some((i, j, t)) = target {
            self.change("Insert point", |n| {
                if let Kind::Vector { paths } = &mut n.kind {
                    let v = &mut Arc::make_mut(paths)[i].vertices;
                    let k = (j + 1) % v.len();
                    let mut end = v[k];
                    let mid = v[j].split(&mut end, t);
                    v[k] = end;
                    v.insert(j + 1, mid);
                }
            });
            self.node = Some(NodeHandle {
                contour: i,
                index: j + 1,
                arm: 0,
            });
            true
        } else {
            false
        }
    }
    pub fn delete_point(&mut self) {
        let Some(h) = self.node.take() else {
            return;
        };
        self.change("Delete point", |n| {
            if let Kind::Vector { paths } = &mut n.kind {
                let paths = Arc::make_mut(paths);
                if paths[h.contour].vertices.len() > 2 {
                    paths[h.contour].vertices.remove(h.index);
                } else if paths.len() > 1 {
                    paths.remove(h.contour);
                }
            }
        });
    }
}

fn select_children(parent: &Layer, origin: Point, r: Rect, ids: &mut Vec<Id>) {
    for child in &parent.children {
        if child.hidden || child.locked {
            continue;
        }
        let b = child.bounds.rotated(child.rotation).translated(origin);
        if r.intersects(b) && !ids.contains(&child.id) {
            ids.push(child.id);
        }
    }
}

fn snap_rect(
    b: Rect,
    others: &[Rect],
    handle: Option<Handle>,
    tol: f32,
    guides: &mut Vec<Guide>,
) -> Point {
    let mut diff = Point::ZERO;
    for horizontal in [true, false] {
        let side = handle.map(|h| if horizontal { h.x } else { h.y });
        if side == Some(0) {
            continue;
        }
        let mut best = tol;
        let mut guide = None;
        for other in others {
            for (index, source) in b.anchors(horizontal).into_iter().enumerate() {
                if side.is_some_and(|s| index != (s + 1) as usize) {
                    continue;
                }
                for dest in other.anchors(horizontal) {
                    let offset = dest - source;
                    if offset.abs() < best.abs() {
                        best = offset;
                        guide = Some(if horizontal {
                            Guide {
                                a: Point::new(dest, b.y.min(other.y)),
                                b: Point::new(dest, b.bottom().max(other.bottom())),
                            }
                        } else {
                            Guide {
                                a: Point::new(b.x.min(other.x), dest),
                                b: Point::new(b.right().max(other.right()), dest),
                            }
                        });
                    }
                }
            }
        }
        if let Some(g) = guide {
            guides.push(g);
            if horizontal {
                diff.x = best;
            } else {
                diff.y = best;
            }
        }
    }
    diff
}
