use crate::{Contour, Layout, Pin, Point, Rect, Vertex};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub type Id = u64;
pub const FORMAT_VERSION: u32 = 1;
pub const MAX_DOCUMENT_BYTES: usize = 128 * 1024 * 1024;

/// Color references stay linked when a brand swatch changes or is renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ink {
    Rgb(u32),
    Swatch(Id),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Swatch {
    pub id: Id,
    pub name: String,
    pub rgb: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub ink: Ink,
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    pub end: Ink,
    pub angle: f32,
    pub radial: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub offset: Point,
    pub blur: f32,
    pub ink: Ink,
    pub opacity: f32,
}

impl Default for Shadow {
    fn default() -> Self {
        Self {
            offset: Point::new(0., 4.),
            blur: 12.,
            ink: Ink::Rgb(0x000000),
            opacity: 0.2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Typography {
    pub text: String,
    pub family: String,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub tracking: f32,
    pub line_height: f32,
    pub align: Align,
}

impl Typography {
    pub fn new(content: impl Into<String>, size: f32) -> Self {
        Self {
            text: content.into(),
            family: "Helvetica Neue".into(),
            size,
            weight: 500,
            italic: false,
            tracking: 0.,
            line_height: 1.2,
            align: Align::Start,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    Page,
    Frame,
    Section,
    Group,
    Component,
    Instance {
        source: Id,
        #[serde(default)]
        overrides: BTreeMap<Id, String>,
    },
    Rectangle,
    Ellipse,
    Polygon {
        sides: u8,
        inner: Option<f32>,
    },
    Line {
        reverse: bool,
        arrow: bool,
    },
    Vector {
        paths: Arc<Vec<Contour>>,
    },
    Text(Typography),
    Image {
        data_uri: Arc<str>,
        /// Optional original document for a placed PDF. data_uri is the cover.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pdf: Option<Arc<str>>,
    },
}

impl Kind {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Page => "Page",
            Self::Frame => "Frame",
            Self::Section => "Section",
            Self::Group => "Group",
            Self::Component => "Component",
            Self::Instance { .. } => "Instance",
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Polygon { inner: Some(_), .. } => "Star",
            Self::Polygon { .. } => "Polygon",
            Self::Line { arrow: true, .. } => "Arrow",
            Self::Line { .. } => "Line",
            Self::Vector { .. } => "Vector",
            Self::Text(_) => "Text",
            Self::Image { .. } => "Image",
        }
    }
    pub fn container(&self) -> bool {
        matches!(
            self,
            Self::Page | Self::Frame | Self::Section | Self::Group | Self::Component
        )
    }
    pub fn frame(&self) -> bool {
        matches!(self, Self::Frame | Self::Component | Self::Section)
    }
    pub fn can_fill(&self) -> bool {
        !matches!(
            self,
            Self::Image { .. } | Self::Instance { .. } | Self::Line { .. } | Self::Page
        )
    }
    pub fn is_path(&self) -> bool {
        matches!(
            self,
            Self::Line { .. } | Self::Vector { .. } | Self::Polygon { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub id: Id,
    pub name: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<crate::Product>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<crate::Product>,
    #[serde(default, skip_serializing_if = "crate::Surface::empty")]
    pub surface: crate::Surface,
    pub bounds: Rect,
    pub fill: Option<Ink>,
    pub gradient: Option<Gradient>,
    pub stroke: Option<Stroke>,
    pub shadow: Option<Shadow>,
    pub opacity: f32,
    pub radius: f32,
    pub rotation: f32,
    pub clip: bool,
    pub hidden: bool,
    pub locked: bool,
    pub horizontal: Pin,
    pub vertical: Pin,
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Layer>,
}

impl Layer {
    pub fn new(kind: Kind, bounds: Rect) -> Self {
        let clip = matches!(kind, Kind::Frame);
        let fill = match kind {
            Kind::Frame => Some(Ink::Rgb(0xffffff)),
            Kind::Section => Some(Ink::Rgb(0xdde1ed)),
            Kind::Text(_) => Some(Ink::Rgb(0x19191b)),
            Kind::Page
            | Kind::Group
            | Kind::Component
            | Kind::Instance { .. }
            | Kind::Line { .. }
            | Kind::Image { .. } => None,
            _ => Some(Ink::Rgb(0xc0c4cc)),
        };
        let stroke = matches!(kind, Kind::Line { .. }).then_some(Stroke {
            ink: Ink::Rgb(0x222226),
            width: 2.,
        });
        Self {
            id: 0,
            name: kind.name().to_owned(),
            kind,
            bounds,
            fill,
            stroke,
            clip,
            product: None,
            collection: None,
            surface: Default::default(),
            gradient: None,
            shadow: None,
            opacity: 1.,
            radius: 0.,
            rotation: 0.,
            locked: false,
            hidden: false,
            horizontal: Pin::Start,
            vertical: Pin::Start,
            layout: None,
            children: Vec::new(),
        }
    }
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
    pub fn painted(mut self, ink: Ink) -> Self {
        self.fill = Some(ink);
        self
    }
    pub fn page(name: impl Into<String>) -> Self {
        Self::new(Kind::Page, Rect::new(0., 0., 1., 1.)).named(name)
    }
    pub fn get(&self, id: Id) -> Option<&Self> {
        if self.id == id {
            Some(self)
        } else {
            self.children.iter().find_map(|n| n.get(id))
        }
    }
    pub fn get_mut(&mut self, id: Id) -> Option<&mut Self> {
        if self.id == id {
            Some(self)
        } else {
            self.children.iter_mut().find_map(|n| n.get_mut(id))
        }
    }
    pub fn visit(&self, f: &mut impl FnMut(&Self)) {
        f(self);
        for child in &self.children {
            child.visit(f);
        }
    }
    pub fn visit_mut(&mut self, f: &mut impl FnMut(&mut Self)) {
        f(self);
        for child in &mut self.children {
            child.visit_mut(f);
        }
    }
    pub fn parent(&self, id: Id) -> Option<&Self> {
        if self.children.iter().any(|n| n.id == id) {
            return Some(self);
        }
        self.children.iter().find_map(|n| n.parent(id))
    }
    pub fn position(&self, id: Id) -> Option<Point> {
        if self.id == id {
            return Some(self.bounds.origin());
        }
        self.children
            .iter()
            .find_map(|n| n.position(id))
            .map(|p| p + self.bounds.origin())
    }
    pub fn world(&self, id: Id) -> Option<Rect> {
        let p = self.position(id)?;
        let b = self.get(id)?.bounds;
        Some(Rect::new(p.x, p.y, b.w, b.h))
    }
    pub fn editable(&self, id: Id) -> bool {
        !self.locked
            && !self.hidden
            && (id == self.id || self.children.iter().any(|n| n.editable(id)))
    }
    pub fn content_bounds(&self) -> Option<Rect> {
        self.children
            .iter()
            .filter(|n| !n.hidden)
            .map(|n| n.visual_bounds())
            .reduce(Rect::union)
    }
    pub fn visual_bounds(&self) -> Rect {
        let r = self.bounds.rotated(self.rotation);
        if !self.clip
            && let Some(children) = self.content_bounds()
        {
            return r.union(children.translated(self.bounds.origin()));
        }
        r
    }
    pub fn contours(&self) -> Vec<Contour> {
        let p = Point::new;
        match &self.kind {
            Kind::Vector { paths } => paths.as_ref().clone(),
            Kind::Polygon { sides, inner } => vec![Contour::regular(
                *sides as usize,
                inner.is_some(),
                inner.unwrap_or(1.),
            )],
            Kind::Ellipse => vec![Contour::ellipse()],
            Kind::Line { reverse, arrow } => {
                let (a, b) = if *reverse {
                    (p(0., 1.), p(1., 0.))
                } else {
                    (p(0., 0.), p(1., 1.))
                };
                let mut cs = vec![Contour::polygon([a, b], false)];
                if *arrow {
                    let end = b.placed_in(self.bounds);
                    let v = a.placed_in(self.bounds) - end;
                    let arm = v
                        * (self.stroke.map_or(10., |s| (s.width * 4.).max(10.)) / v.len())
                            .min(0.45);
                    cs.push(Contour::polygon(
                        [
                            (end + arm.rotate(0.48)).normalized_in(self.bounds),
                            b,
                            (end + arm.rotate(-0.48)).normalized_in(self.bounds),
                        ],
                        false,
                    ));
                }
                cs
            }
            _ if self.radius > 0. => {
                let r = self.corner();
                let (x, y) = (r / self.bounds.w, r / self.bounds.h);
                let mut c = Contour::polygon(
                    [
                        p(x, 0.),
                        p(1. - x, 0.),
                        p(1., y),
                        p(1., 1. - y),
                        p(1. - x, 1.),
                        p(x, 1.),
                        p(0., 1. - y),
                        p(0., y),
                    ],
                    true,
                );
                for (i, corner) in [
                    (1, p(1., 0.)),
                    (3, p(1., 1.)),
                    (5, p(0., 1.)),
                    (7, p(0., 0.)),
                ] {
                    let bend = |a: Vertex| a.at + (corner - a.at) * 0.5522848;
                    c.vertices[i].outgoing = bend(c.vertices[i]);
                    let j = (i + 1) % 8;
                    c.vertices[j].incoming = bend(c.vertices[j]);
                }
                vec![c]
            }
            _ => vec![Contour::polygon(
                [p(0., 0.), p(1., 0.), p(1., 1.), p(0., 1.)],
                true,
            )],
        }
    }
    pub fn corner(&self) -> f32 {
        self.radius.min(self.bounds.w.min(self.bounds.h) * 0.5)
    }
    pub fn contains(&self, p: Point, tolerance: f32) -> bool {
        let b = self.bounds;
        let p = p.at(b.center(), -self.rotation);
        let t = tolerance + self.stroke.map_or(0., |s| s.width * 0.5);
        if !b.outset(t).contains(p) {
            return false;
        }
        if self.kind.is_path() {
            let mut inside = false;
            let check = |c: &Contour| c.hit(b, p, t);
            let cs;
            let paths = if let Kind::Vector { paths } = &self.kind {
                paths.as_ref()
            } else {
                cs = self.contours();
                &cs
            };
            for contour in paths {
                let (filled, edge) = check(contour);
                if edge {
                    return true;
                }
                inside ^= filled;
            }
            return inside && self.fill.is_some();
        }
        if matches!(self.kind, Kind::Ellipse) {
            let d = (p - b.center()).scaled(1. / (b.w * 0.5 + t), 1. / (b.h * 0.5 + t));
            if d.len() > 1. {
                return false;
            }
        }
        if self.fill.is_none() && matches!(self.kind, Kind::Rectangle | Kind::Ellipse) {
            if matches!(self.kind, Kind::Ellipse) && b.w > 2. * t && b.h > 2. * t {
                return (p - b.center())
                    .scaled(1. / (b.w * 0.5 - t), 1. / (b.h * 0.5 - t))
                    .len()
                    >= 1.;
            }
            return !b.outset(-t).contains(p);
        }
        true
    }
    /// Hit in back-to-front paint order. Frames clip descendants, groups do not.
    pub fn hit(&self, p: Point, tolerance: f32, deep: bool) -> Option<Id> {
        for n in self
            .children
            .iter()
            .rev()
            .filter(|n| !n.hidden && !n.locked)
        {
            let contains = n.contains(p, tolerance);
            if n.kind.container()
                && (!n.clip || contains)
                && let Some(child) = n.hit(p - n.bounds.origin(), tolerance, deep)
            {
                return Some(if !deep && matches!(n.kind, Kind::Group) {
                    n.id
                } else {
                    child
                });
            }
            if contains && !matches!(n.kind, Kind::Group) {
                return Some(n.id);
            }
        }
        None
    }
    pub fn container_at(&self, p: Point, excluding: &[Id]) -> Id {
        for n in self.children.iter().rev() {
            if n.kind.frame()
                && !n.hidden
                && !n.locked
                && n.bounds.contains(p)
                && !excluding.contains(&n.id)
            {
                return n.container_at(p - n.bounds.origin(), excluding);
            }
        }
        self.id
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub version: u32,
    pub name: String,
    pub swatches: Vec<Swatch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logos: Vec<crate::Logo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<crate::Agent>,
    #[serde(default)]
    pub design_md: String,
    #[serde(default)]
    pub rules: Vec<crate::lint::Rule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<crate::lint::Exception>,
    pub pages: Vec<Layer>,
    next_id: Id,
}

impl Document {
    pub fn new(name: impl Into<String>) -> Self {
        let mut page = Layer::page("Page 1");
        page.id = 1;
        Self {
            version: FORMAT_VERSION,
            name: name.into(),
            pages: vec![page],
            swatches: vec![],
            logos: vec![],
            agents: vec![],
            next_id: 2,
            design_md: String::new(),
            rules: vec![],
            exceptions: vec![],
        }
    }
    pub fn reserve_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    pub fn get(&self, id: Id) -> Option<&Layer> {
        self.pages.iter().find_map(|n| n.get(id))
    }
    pub fn get_mut(&mut self, id: Id) -> Option<&mut Layer> {
        self.pages.iter_mut().find_map(|n| n.get_mut(id))
    }
    pub fn parent(&self, id: Id) -> Option<&Layer> {
        self.pages.iter().find_map(|n| n.parent(id))
    }
    pub fn page_of(&self, id: Id) -> Option<&Layer> {
        self.pages.iter().find(|p| p.get(id).is_some())
    }
    pub fn components(&self) -> Vec<&Layer> {
        fn gather<'a>(n: &'a Layer, into: &mut Vec<&'a Layer>) {
            if matches!(n.kind, Kind::Component) {
                into.push(n);
            }
            for child in &n.children {
                gather(child, into);
            }
        }
        let mut list = Vec::new();
        for p in &self.pages {
            gather(p, &mut list);
        }
        list
    }
    pub fn rgb(&self, ink: Ink) -> u32 {
        match ink {
            Ink::Rgb(c) => c,
            Ink::Swatch(id) => self
                .swatches
                .iter()
                .find(|c| c.id == id)
                .map_or(0, |c| c.rgb),
        }
    }
    pub fn add_color(&mut self, name: impl Into<String>, rgb: u32) -> Ink {
        let id = self.reserve_id();
        self.swatches.push(Swatch {
            id,
            name: name.into(),
            rgb,
        });
        Ink::Swatch(id)
    }
    pub fn visit_inks(&mut self, mut f: impl FnMut(&mut Ink)) {
        for p in &mut self.pages {
            p.visit_mut(&mut |n| {
                if let Some(ink) = &mut n.fill {
                    f(ink);
                }
                if let Some(ref mut g) = n.gradient {
                    f(&mut g.end);
                }
                if let Some(ref mut s) = n.stroke {
                    f(&mut s.ink);
                }
                if let Some(ref mut s) = n.shadow {
                    f(&mut s.ink);
                }
            });
        }
    }
    pub fn remove_color(&mut self, id: Id) {
        let rgb = self.rgb(Ink::Swatch(id));
        self.visit_inks(|ink| {
            if *ink == Ink::Swatch(id) {
                *ink = Ink::Rgb(rgb)
            }
        });
        self.swatches.retain(|s| s.id != id);
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_DOCUMENT_BYTES {
            return Err("This file exceeds the 128 MB document limit.".into());
        }
        let doc: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("Invalid canvas file. {e}"))?;
        doc.validate()?;
        Ok(doc)
    }
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_DOCUMENT_BYTES {
            return Err("This file exceeds the 128 MB document limit.".into());
        }
        Ok(bytes)
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.version != FORMAT_VERSION {
            return Err(format!("Unsupported canvas version {}.", self.version));
        }
        if self.pages.is_empty() || self.name.trim().is_empty() || self.next_id > i64::MAX as u64 {
            return Err("Expected a named document with at least one page.".into());
        }
        let mut ids = BTreeSet::new();
        for agent in &self.agents {
            if !agent.model.valid()
                || !ids.insert(agent.id)
                || agent.name.trim().is_empty()
                || agent.name.len() > 256
                || agent.notes.iter().any(|n| {
                    n.text.trim().is_empty()
                        || n.text.len() > 100_000
                        || n.answer.as_ref().is_some_and(|s| s.len() > 100_000)
                        || n.pause.as_ref().is_some_and(|p| {
                            p.key.len() != 36
                                || !p.key.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
                                || n.answer.is_some()
                        })
                        || n.trace.len() > 128
                        || n.trace.iter().any(|item| {
                            item.tool.len() > 64
                                || item.title.len() > 160
                                || item.detail.len() > 160
                                || !item
                                    .tool
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        })
                })
            {
                return Err("Agents need a name and notes of at most 100,000 bytes.".into());
            }
        }
        for (_, _, comment) in self.comments() {
            if !ids.insert(comment.id)
                || !comment.anchor.valid()
                || comment
                    .replies
                    .iter()
                    .any(|r| r.text.trim().is_empty() || r.text.len() > 100_000)
            {
                return Err("Invalid comment.".into());
            }
        }
        for c in &self.swatches {
            if c.rgb > 0xFFFFFF || c.name.trim().is_empty() || !ids.insert(c.id) {
                return Err("Invalid brand swatch.".into());
            }
        }
        for rule in &self.rules {
            if !ids.insert(rule.id) || !rule.spec.valid() {
                return Err("Invalid project rule.".into());
            }
        }
        let valid_ink = |ink| match ink {
            Ink::Rgb(c) => c <= 0xffffff,
            Ink::Swatch(id) => self.swatches.iter().any(|c| c.id == id),
        };
        let mut stack: Vec<_> = self.pages.iter().map(|p| (p, 0)).collect();
        let mut definitions = BTreeSet::new();
        let mut sources = BTreeSet::new();
        while let Some((n, depth)) = stack.pop() {
            if depth > 30 || ids.len() >= 50000 {
                return Err("Document exceeds 50,000 items or 30 levels.".into());
            }
            if !ids.insert(n.id)
                || n.name.trim().is_empty()
                || !n.bounds.is_valid()
                || n.product.is_some() && !n.kind.frame()
                || n.collection
                    .is_some_and(|p| !p.multiple() || !matches!(n.kind, Kind::Section))
                || n.surface.notes.len() > 32_768
                || n.surface.section.len() > 256
                || matches!(n.kind, Kind::Page) != (depth == 0)
                || (depth == 0 && n.bounds.origin() != Point::ZERO)
                || (!n.kind.container() && (!n.children.is_empty() || n.layout.is_some()))
                || (n.kind.container() && n.rotation != 0.)
                || !n.rotation.is_finite()
                || !(0.0..=1.).contains(&n.opacity)
                || !(0.0..=1e6).contains(&n.radius)
                || n.fill.is_some_and(|c| !valid_ink(c))
                || n.gradient
                    .is_some_and(|g| !valid_ink(g.end) || !g.angle.is_finite() || n.fill.is_none())
                || n.stroke
                    .is_some_and(|s| !valid_ink(s.ink) || !(0.01..=1e4).contains(&s.width))
                || n.shadow.is_some_and(|s| {
                    !valid_ink(s.ink)
                        || !(0.0..=1.).contains(&s.opacity)
                        || !(0.0..=1000.).contains(&s.blur)
                        || s.offset.len() > 1e5
                })
                || n.layout.is_some_and(|l| !l.valid())
            {
                return Err(format!("Invalid layer {}.", n.id));
            }
            match &n.kind {
                Kind::Component => {
                    definitions.insert(n.id);
                }
                Kind::Instance { source, .. } => {
                    sources.insert(*source);
                }
                Kind::Text(t)
                    if !(1.0..=4096.).contains(&t.size)
                        || !(1..=1000).contains(&t.weight)
                        || !(0.5..=6.).contains(&t.line_height)
                        || !(-4096.0..=4096.).contains(&t.tracking)
                        || t.family.is_empty()
                        || t.family.len() > 256
                        || t.text.len() > 1_000_000 =>
                {
                    return Err("Invalid typography.".into());
                }
                Kind::Polygon { sides, inner }
                    if !(3..=100).contains(sides)
                        || inner.is_some_and(|i| !(0.01..=1.).contains(&i)) =>
                {
                    return Err("Invalid polygon.".into());
                }
                Kind::Image { data_uri, pdf }
                    if !valid_image_data(data_uri)
                        || pdf.as_deref().is_some_and(|uri| !valid_pdf(uri)) =>
                {
                    return Err("Invalid embedded image or PDF.".into());
                }
                Kind::Vector { paths }
                    if paths.is_empty()
                        || paths.iter().any(|c| {
                            c.vertices.len() < 2
                                || c.vertices.iter().any(|v| {
                                    [v.at, v.incoming, v.outgoing]
                                        .iter()
                                        .any(|p| !p.len().is_finite() || p.len() > 1e6)
                                })
                        }) =>
                {
                    return Err("Invalid path.".into());
                }
                _ => {}
            }
            stack.extend(n.children.iter().map(|c| (c, depth + 1)));
        }
        self.validate_logos(&mut ids, &definitions)?;
        self.validate_exceptions()?;
        if ids.contains(&0) || ids.last().is_some_and(|v| *v >= self.next_id) {
            return Err("Invalid layer identifiers.".into());
        }
        if !sources.is_subset(&definitions) {
            return Err("Missing component.".into());
        }
        // Instances are live references. Bound both nesting and total expansion before drawing.
        if !sources.is_empty() {
            let mut count = 0usize;
            let refs: BTreeMap<_, _> = self.components().into_iter().map(|c| (c.id, c)).collect();
            let mut stack: Vec<_> = self.pages.iter().map(|p| (p, 0)).collect();
            while let Some((layer, d)) = stack.pop() {
                count += 1;
                if d > 48 || count > 150_000 {
                    return Err("Recursive or oversized component tree.".into());
                }
                if let Kind::Instance { source, .. } = layer.kind {
                    stack.push((refs[&source], d + 1));
                }
                stack.extend(layer.children.iter().map(|c| (c, d + 1)));
            }
        }
        Ok(())
    }
}

pub const MAX_PDF_BYTES: usize = 20 * 1024 * 1024;
fn valid_pdf(data: &str) -> bool {
    let Some(data) = data.strip_prefix("data:application/pdf;base64,") else {
        return false;
    };
    #[cfg(all(feature = "cloud", any(target_arch = "wasm32", target_os = "ios")))]
    if let Some(hashes) = data.strip_prefix('~') {
        return hashes.split('.').count() <= 14
            && hashes.split('.').all(|h| {
                h.len() == 64
                    && h.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            });
    }
    data.len() <= MAX_PDF_BYTES.div_ceil(3) * 4
        && data.starts_with("JVBERi0")
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'+' | b'='))
}

pub fn valid_image_data(data: &str) -> bool {
    let Some((header, bytes)) = data.split_once(',') else {
        return false;
    };
    // A cloud manifest must be hydrated and checked before a native client opens it.
    #[cfg(all(feature = "cloud", any(target_arch = "wasm32", target_os = "ios")))]
    if let Some(chunks) = bytes.strip_prefix('~') {
        return matches!(
            header,
            "data:image/png;base64" | "data:image/jpeg;base64" | "data:image/webp;base64"
        ) && chunks.split('.').all(|h| {
            h.len() == 64
                && h.bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        });
    }
    matches!(
        header,
        "data:image/png;base64" | "data:image/jpeg;base64" | "data:image/webp;base64"
    ) && !bytes.is_empty()
        && bytes
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'+' | b'='))
}

pub fn parse_rgb(hex: &str) -> Option<u32> {
    let s = hex.trim().trim_start_matches('#');
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match s.len() {
        6 => u32::from_str_radix(s, 16).ok(),
        3 => u32::from_str_radix(&s.chars().flat_map(|ch| [ch, ch]).collect::<String>(), 16).ok(),
        _ => None,
    }
}
