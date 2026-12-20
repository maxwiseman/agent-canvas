use crate::{camera::Camera, paint::Images};
use crate::{
    fields::{ColorTarget, Editing},
    files::Request,
    interaction::{Gesture, Guide, NodeHandle},
};
use canvas_core::{Clip, Rect, Vertex};
use canvas_core::{Document, Editor, Id, Layer, Point, Scene};
use rune::{TextEdit, Tx};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tool {
    #[default]
    Select,
    Frame,
    Section,
    Rectangle,
    Ellipse,
    Polygon,
    Star,
    Line,
    Arrow,
    Pen,
    Pencil,
    Text,
    Hand,
    Comment,
}

pub struct Bot {
    pub id: Id,
    pub brief: TextEdit,
}

pub struct Studio {
    pub library: crate::library::Library,
    pub trace_expansion: std::collections::HashMap<(Id, usize, usize), bool>,
    pub editor: Editor,
    pub cloud: crate::cloud::Cloud,
    pub handle: Option<rune::AppHandle<Studio>>,
    pub opening: Option<PathBuf>,
    pub exporting: bool,
    pub pinned: Option<Id>,
    pub summary: bool,
    pub gaze: crate::avatar::Gaze,
    pub camera: Option<Camera>,
    pub images: Images,
    pub tool: Tool,
    pub comment: Option<crate::comments::Composer>,
    pub recent_agent: Option<Id>,
    pub hide_comments: bool,
    pub collapsed: BTreeSet<Id>,
    pub layers: bool,
    pub inspector: bool,
    pub assets: bool,
    pub grid: bool,
    pub flat: bool,
    pub folds: bool,
    pub checks: bool,
    pub rule: Option<crate::checks::Draft>,
    pub logo: Option<crate::logos::Draft>,
    pub exception: Option<crate::checks::ExceptionDraft>,
    pub snap: bool,
    pub bots: Vec<Bot>,
    pub active: Option<Id>,
    pub error: Option<String>,
    pub file: Option<PathBuf>,
    pub confirm: Option<Request>,
    pub stage: Rect,
    pub hover: Option<Id>,
    pub hover_row: Option<Id>,
    pub layer_drop: Option<(Id, canvas_core::Placement)>,
    pub pointer: Option<Point>,
    pub space: bool,
    pub drag: Option<Gesture>,
    pub guides: Vec<Guide>,
    pub path: Vec<Vertex>,
    pub nodes: Option<Id>,
    pub node: Option<NodeHandle>,
    pub field: Option<Editing>,
    pub picker: Option<ColorTarget>,
    pub hue: f32,
    pub find: Option<TextEdit>,
    pub clipboard: Option<Clip>,
    pub clipboard_text: String,
    pub show_guide: bool,
    pub constrain: bool,
    pub show_shortcuts: bool,
    pub last_shape: Tool,
    pub last_draw: Tool,
    pub last_frame: Tool,
    pub new_color: u32,
    pub export_scale: f32,
    pub export_format: crate::files::Format,
    pub eyedrop: Option<ColorTarget>,
}

impl Default for Studio {
    fn default() -> Self {
        Self::new(canvas_core::example::festival())
    }
}

impl Studio {
    pub fn new(doc: Document) -> Self {
        let collapsed = doc.pages[0]
            .children
            .iter()
            .rev()
            .skip(1)
            .map(|n| n.id)
            .collect();
        Self {
            library: Default::default(),
            trace_expansion: Default::default(),
            cloud: Default::default(),
            editor: Editor::new(doc),
            handle: None,
            opening: None,
            exporting: false,
            pinned: None,
            summary: true,
            gaze: Default::default(),
            camera: None,
            images: Images::new(),
            tool: Tool::Select,
            comment: None,
            recent_agent: None,
            hide_comments: false,
            collapsed,
            layers: true,
            inspector: true,
            assets: false,
            grid: true,
            flat: false,
            folds: true,
            checks: false,
            rule: None,
            logo: None,
            exception: None,
            snap: true,
            bots: vec![],
            active: None,
            error: None,
            file: None,
            confirm: None,
            stage: crate::camera::Metrics::new((1360., 860.), true, true).stage,
            hover: None,
            hover_row: None,
            layer_drop: None,
            pointer: None,
            space: false,
            drag: None,
            guides: vec![],
            path: vec![],
            nodes: None,
            node: None,
            field: None,
            picker: None,
            hue: 213.,
            find: None,
            clipboard: None,
            clipboard_text: String::new(),
            show_guide: false,
            constrain: false,
            show_shortcuts: false,
            last_shape: Tool::Rectangle,
            last_draw: Tool::Pen,
            last_frame: Tool::Frame,
            new_color: 0x1877F2,
            export_scale: 1.,
            export_format: crate::files::Format::Png,
            eyedrop: None,
        }
    }
    pub fn scene(&self) -> &Scene {
        &self.editor.scene
    }
    pub fn doc(&self) -> &Document {
        &self.scene().doc
    }
    pub fn page(&self) -> &Layer {
        self.scene().page()
    }
    pub fn camera(&self, size: Point) -> Camera {
        self.camera
            .unwrap_or_else(|| Camera::fit(self.page().content_bounds(), size))
    }
}
impl Studio {
    pub fn freeze(&mut self) {
        self.camera = Some(self.camera(self.stage.size()));
    }
    pub fn edit(&mut self, label: &'static str, op: impl FnOnce(&mut Scene) -> Result<(), String>) {
        self.freeze();
        if let Err(message) = self.editor.edit(label, op) {
            self.error = Some(message);
        }
        self.reconcile();
    }
    pub fn change(&mut self, label: &'static str, mut f: impl FnMut(&mut Layer)) {
        self.edit(label, |s| {
            s.modify(&mut f);
            Ok(())
        });
    }
    pub fn reconcile(&mut self) {
        self.bots
            .retain(|b| self.editor.scene.doc.agent(b.id).is_some());
        if self.active.is_some_and(|id| self.doc().agent(id).is_none()) {
            self.active = None;
        }
        if self.pinned.is_some_and(|id| self.doc().agent(id).is_none()) {
            self.pinned = None;
        }
        if self
            .recent_agent
            .is_some_and(|id| self.doc().agent(id).is_none())
        {
            self.recent_agent = None;
        }
        if self.nodes.is_some_and(|id| {
            self.scene().selection != [id]
                || !matches!(
                    self.page().get(id).map(|n| &n.kind),
                    Some(canvas_core::Kind::Vector { .. })
                )
        }) {
            self.nodes = None;
            self.node = None;
        }
        self.refresh_images();
        self.cloud_changed();
    }
    pub fn select(&mut self, id: Id, extend: bool) {
        self.editor.scene.select(id, extend);
        self.nodes = None;
        self.node = None;
        self.reveal();
    }
    pub fn reveal(&mut self) {
        for mut id in self.scene().selection.clone() {
            while let Some(p) = self.page().parent(id) {
                id = p.id;
                self.collapsed.remove(&id);
            }
        }
    }
    pub fn fit(&mut self, selection: bool) {
        self.camera = if selection {
            self.scene()
                .bounds()
                .map(|b| Camera::fit(Some(b), self.stage.size()))
        } else {
            None
        };
        self.hover = None;
    }
    pub fn zoom(&mut self, factor: f32, at: Option<Point>) {
        let size = self.stage.size();
        let mut c = self.camera(size);
        c.zoom_at(at.unwrap_or(size * 0.5), size, factor);
        self.camera = Some(c);
        self.hover = None;
    }
    pub fn switch_page(&mut self, id: Id) {
        self.cancel_tool();
        self.editor.scene.go_to(id);
        self.camera = None;
        self.hover = None;
        self.find = None;
    }
    pub fn undo(&mut self, redo: bool) {
        self.finish_field(true);
        self.cancel_tool();
        let page = self.scene().page;
        if redo {
            self.editor.redo();
        } else {
            self.editor.undo();
        }
        if self.scene().page != page {
            self.camera = None;
        }
        self.hover = None;
        self.reconcile();
        self.reveal();
    }
    pub fn cancel_tool(&mut self) {
        self.drag = None;
        self.comment = None;
        self.editor.cancel();
        self.guides.clear();
        self.path.clear();
        self.node = None;
        self.nodes = None;
        self.tool = Tool::Select;
        self.eyedrop = None;
        self.picker = None;
    }
    pub fn choose(&mut self, tool: Tool) {
        self.finish_field(true);
        self.cancel_tool();
        self.hover = None;
        self.tool = tool;
        match tool {
            Tool::Rectangle
            | Tool::Ellipse
            | Tool::Line
            | Tool::Arrow
            | Tool::Polygon
            | Tool::Star => self.last_shape = tool,
            Tool::Pen | Tool::Pencil => self.last_draw = tool,
            Tool::Frame | Tool::Section => self.last_frame = tool,
            _ => {}
        }
    }
    pub fn set_tab(&mut self, id: Option<Id>, tx: &mut Tx) {
        self.finish_field(true);
        self.cancel_tool();
        self.space = false;
        self.hover = None;
        self.active = id;
        if id.is_some() {
            self.recent_agent = id;
        }
        if self.pinned == id && id.is_some() {
            self.pinned = None;
        }
        tx.blur();
        tx.instant();
    }
    pub fn new_bot(&mut self, tx: &mut Tx) {
        self.finish_field(true);
        let index = self.doc().agents.len();
        let mut id = 0;
        self.edit("New agent", |s| {
            let name = ["Pip", "Milo", "Suki", "Otto", "Cleo", "Finn"]
                .get(index)
                .map_or_else(|| format!("Agent {}", index + 1), |s| s.to_string());
            id = s.doc.add_agent(name, false, index as u32);
            Ok(())
        });
        self.open_bot(id, tx);
    }
    pub fn open_bot(&mut self, id: Id, tx: &mut Tx) {
        if self.doc().agent(id).is_none() {
            return;
        }
        if !self.bots.iter().any(|b| b.id == id) {
            self.bots.push(Bot {
                id,
                brief: TextEdit::new(""),
            });
        }
        self.set_tab(Some(id), tx);
        tx.focus_when_shown("agent-brief", false);
    }
    pub fn close_bot(&mut self, id: Id, tx: &mut Tx) {
        if let Some(index) = self.bots.iter().position(|b| b.id == id) {
            self.bots.remove(index);
            if self.pinned == Some(id) {
                self.pinned = None;
            }
            if self.active == Some(id) {
                self.set_tab(self.bots.get(index.saturating_sub(1)).map(|b| b.id), tx);
            }
        }
    }
}
