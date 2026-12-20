use super::*;
use crate::surface::{
    self, Camera, Theme, Tool,
    interaction::{Gesture, Guide, NodeHandle},
};
use canvas_core::{Editor, Vertex};
use fields::{Editing, Field};
#[cfg(target_arch = "wasm32")]
use rune::IslandHandle;
use rune::{App, AppHandle, AppSpec, Cx, Key, KeyEvent, TextEdit, Tx};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_os = "ios")]
pub mod ios;

pub(crate) mod state {
    pub(crate) use super::Studio;
}

pub(crate) mod fields {
    use super::*;
    #[derive(Clone, Copy, PartialEq)]
    pub enum Field {
        Text(Id),
    }
    pub struct Editing {
        pub field: Field,
        pub buffer: TextEdit,
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(inline_js = "
export function publish(json) {
    const target = document.getElementById('rune-art');
    if (target) queueMicrotask(() => target.dispatchEvent(new CustomEvent('canvas-change', {detail:json})));
}
")]
extern "C" {
    fn publish(json: &str);
}

#[derive(serde::Deserialize)]
struct Chrome {
    page: Id,
    selection: Vec<Id>,
    tool: Tool,
    flat: bool,
    grid: bool,
    dark: bool,
    fit: u32,
    focus: bool,
    constrain: bool,
    generation: u32,
    hover: Option<Id>,
    blocked: bool,
}
#[derive(PartialEq)]
struct Snapshot {
    revision: u64,
    page: Id,
    selection: Vec<Id>,
    tool: Tool,
    origin: Point,
    zoom: f32,
    editing: bool,
    nodes: Option<Id>,
}

pub(crate) struct Studio {
    pub editor: Editor,
    pub camera: Option<Camera>,
    pub images: Images,
    pub tool: Tool,
    pub stage: Rect,
    pub hover: Option<Id>,
    pub hover_row: Option<Id>,
    pub pointer: Option<Point>,
    pub space: bool,
    pub drag: Option<Gesture>,
    pub guides: Vec<Guide>,
    pub path: Vec<Vertex>,
    pub nodes: Option<Id>,
    pub node: Option<NodeHandle>,
    pub field: Option<Editing>,
    pub flat: bool,
    pub grid: bool,
    pub snap: bool,
    pub folds: bool,
    pub constrain: bool,
    pub collapsed: BTreeSet<Id>,
    pub error: Option<String>,
    #[cfg(target_arch = "wasm32")]
    reference: Option<Id>,
    comment: Cell<Option<Point>>,
    dark: bool,
    sent: RefCell<Option<Snapshot>>,
    generation: u32,
    fit_token: Option<u32>,
    blocked: bool,
    #[cfg(target_os = "ios")]
    sink: Option<ios::Sink>,
}
impl Default for Studio {
    fn default() -> Self {
        Self {
            editor: Editor::new(Document::new("Untitled")),
            camera: None,
            images: Images::new(),
            tool: Tool::Select,
            stage: Rect::new(0., 0., 800., 600.),
            hover: None,
            hover_row: None,
            pointer: None,
            space: false,
            drag: None,
            guides: vec![],
            path: vec![],
            nodes: None,
            node: None,
            field: None,
            flat: false,
            grid: true,
            snap: true,
            folds: true,
            constrain: false,
            collapsed: BTreeSet::new(),
            error: None,
            #[cfg(target_arch = "wasm32")]
            reference: None,
            comment: Cell::new(None),
            dark: true,
            sent: RefCell::new(None),
            generation: 0,
            fit_token: None,
            blocked: false,
            #[cfg(target_os = "ios")]
            sink: None,
        }
    }
}
impl Studio {
    pub fn reconcile(&mut self) {
        if self.nodes.is_some_and(|id| {
            self.scene().selection != [id]
                || !matches!(
                    self.doc().get(id).map(|n| &n.kind),
                    Some(Kind::Vector { .. })
                )
        }) {
            self.nodes = None;
            self.node = None;
        }
    }
    fn cancel(&mut self) {
        self.editor.cancel();
        self.path.clear();
        self.guides.clear();
        self.drag = None;
        self.node = None;
        self.nodes = None;
        self.hover = None;
        self.space = false;
    }
    pub fn choose(&mut self, tool: Tool) {
        self.finish_field(true);
        self.cancel();
        self.tool = tool;
    }
    pub fn switch_page(&mut self, id: Id) {
        self.choose(Tool::Select);
        self.editor.scene.go_to(id);
        self.fit(false);
    }
    pub fn start_comment(&mut self, world: Point, _: &mut Tx) {
        self.tool = Tool::Select;
        self.comment.set(Some(world));
    }
    pub fn start_field(&mut self, field: Field, tx: &mut Tx) {
        let Field::Text(id) = field;
        if !self.scene().editable() {
            return;
        }
        let Some(Kind::Text(t)) = self.doc().get(id).map(|n| &n.kind) else {
            return;
        };
        let mut buffer = TextEdit::new(t.text.clone());
        buffer.set_selection(0, buffer.text.len());
        self.field = Some(Editing { field, buffer });
        tx.focus_when_shown("active-input", false);
        tx.instant();
    }
    pub fn finish_field(&mut self, commit: bool) {
        if let Some(Editing {
            field: Field::Text(id),
            buffer,
        }) = self.field.take()
            && commit
            && matches!(self.doc().get(id).map(|n|&n.kind),Some(Kind::Text(t)) if t.text!=buffer.text)
        {
            self.commit_text(id, buffer.text.clone());
        }
    }
    fn command(&mut self, key: &str, tx: &mut Tx) {
        match key {
            "blur" => {
                self.space = false;
                self.finish_field(true);
                tx.blur();
            }
            "escape" if self.field.is_some() => {
                self.finish_field(false);
                tx.blur();
            }
            "escape" => {
                if self.drag.is_none() && self.nodes.is_none() && self.tool == Tool::Select {
                    self.editor.scene.selection.clear();
                }
                self.choose(Tool::Select);
            }
            "space" => self.space = true,
            "release" => self.space = false,
            _ if self.field.is_some() => return,
            "enter" if !self.path.is_empty() => self.finish_path(false),
            "enter" => {
                if self.nodes.take().is_none()
                    && let Some(n) = self.scene().primary()
                {
                    match n.kind {
                        Kind::Text(_) => self.start_field(Field::Text(n.id), tx),
                        Kind::Vector { .. } if self.scene().editable() => self.nodes = Some(n.id),
                        _ => {
                            if let Some(child) = n.children.last() {
                                self.select(child.id, false)
                            }
                        }
                    }
                }
            }
            "delete" if self.nodes.is_some() => self.delete_point(),
            "delete" if self.scene().editable() => self.edit("Delete", |s| s.delete()),
            _ => return,
        }
        tx.instant();
    }
    // Only completed transactions cross the boundary. A drag is one undo step.
    fn notify(&self, size: Point) {
        if self.generation == 0 || self.editor.editing() || self.drag.is_some() {
            return;
        }
        let camera = self.camera(size);
        let now = Snapshot {
            revision: self.editor.revision(),
            page: self.scene().page,
            selection: self.scene().selection.clone(),
            tool: self.tool,
            origin: camera.origin(size),
            zoom: camera.zoom,
            editing: self.field.is_some(),
            nodes: self.nodes,
        };
        let comment = self.comment.take();
        let mut sent = self.sent.borrow_mut();
        if comment.is_none() && sent.as_ref() == Some(&now) {
            return;
        }
        let changed = sent.as_ref().map_or(0, |s| s.revision) != now.revision;
        let event = serde_json::json!({
            "generation": self.generation,
            "page": now.page,
            "selection": now.selection,
            "tool": now.tool,
            "camera": {"x":now.origin.x,"y":now.origin.y,"zoom":now.zoom},
            "comment": comment,
            "editing": now.editing,
            "document": changed.then(|| self.doc()),
            "error": self.error
        });
        *sent = Some(now);
        #[cfg(target_arch = "wasm32")]
        publish(&event.to_string());
        #[cfg(target_os = "ios")]
        if let Some(sink) = self.sink {
            sink.send(&event.to_string());
        }
    }
}

fn view(s: &Studio, cx: &mut Cx<Studio>) -> El {
    let (w, h) = cx.window_size();
    #[cfg(target_arch = "wasm32")]
    if let Some(id) = s.reference {
        return reference(s, id, w, h);
    }
    s.notify(Point::new(w, h));
    surface::surface(s, Rect::new(0., 0., w, h), Theme::new(s.dark))
}

#[cfg(target_arch = "wasm32")]
fn reference(state: &Studio, id: Id, w: f32, h: f32) -> El {
    let mut root = el().size(w, h).clip_rounded(0.);
    let Some(target) = state.scene().doc.get(id) else {
        return root;
    };
    let nodes = if matches!(target.kind, Kind::Page) {
        &target.children
    } else {
        std::slice::from_ref(target)
    };
    let Some(bounds) = nodes
        .iter()
        .filter(|n| !n.hidden)
        .map(Layer::visual_bounds)
        .reduce(Rect::union)
    else {
        return root;
    };
    let zoom = (w / bounds.w.max(1.)).min(h / bounds.h.max(1.));
    let origin = Point::new(w / 2., h / 2.) - bounds.center() * zoom;
    let painter = Painter {
        doc: &state.scene().doc,
        images: &state.images,
        zoom,
        editing: None,
        artboard_shadows: state.reference.is_none(),
        flat: state.flat,
        folds: true,
    };
    let viewport = Rect::new(0., 0., w, h).outset(60.);
    for n in nodes {
        if !n.hidden
            && n.visual_bounds()
                .scaled(zoom)
                .translated(origin)
                .intersects(viewport)
        {
            root = root.child(painter.layer(n, origin, true));
        }
    }
    root
}

fn application(passive: bool) -> App<Studio> {
    let spec = AppSpec::new("Design canvas", (800., 600.), Studio::default, view);
    App::new(spec)
        .transparent(true)
        .preserve_host_focus(passive)
        .on_key_capture(|s, e: &KeyEvent, tx| {
            if s.field.is_some()
                && (e.key == Key::Escape || (e.key == Key::Enter && (e.mods.cmd || e.mods.ctrl)))
            {
                s.command(
                    if e.key == Key::Escape {
                        "escape"
                    } else {
                        "blur"
                    },
                    tx,
                );
                return true;
            }
            false
        })
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Board {
    handle: AppHandle<Studio>,
    #[cfg(target_arch = "wasm32")]
    island: IslandHandle,
}

#[cfg(target_arch = "wasm32")]
impl Drop for Board {
    fn drop(&mut self) {
        self.island.unmount();
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Board {
    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: &str) -> Result<Board, String> {
        let app = application(canvas != "rune-art");
        let (handle, island) = rune::web::mount_island(canvas, app)?;
        Ok(Board { handle, island })
    }
    pub fn sync(&self, state: &str, json: Option<String>) -> Result<(), String> {
        let input = serde_json::from_str::<Chrome>(state).map_err(|e| e.to_string())?;
        let doc = json
            .map(|s| Document::from_bytes(s.as_bytes()))
            .transpose()?;
        self.handle.update(move |s, tx| {
            if let Some(doc) = doc {
                // Incoming history, sidebar or remote changes supersede drag previews.
                // Retain an inline edit when its layer has not been changed remotely.
                s.cancel();
                let old = &s.editor.scene.doc;
                s.images.retain(|id, _| {
                    matches!((old.get(*id).map(|n|&n.kind),doc.get(*id).map(|n|&n.kind)),
                        (Some(Kind::Image{data_uri:a,..}),Some(Kind::Image{data_uri:b,..})) if a==b)
                });
                if let Some(edit) = &s.field {
                    let Field::Text(id) = edit.field;
                    if doc.get(id) != old.get(id) {
                        s.finish_field(false);
                        tx.blur();
                    }
                }
                let page = s.scene().page;
                s.editor = Editor::new(doc);
                if page == input.page {
                    s.editor.scene.go_to(page);
                }
                s.sent.replace(None);
                s.error = None;
            }
            s.generation = input.generation;
            if s.scene().page != input.page {
                s.switch_page(input.page);
            }
            if s.tool != input.tool {
                s.choose(input.tool);
            }
            if s.scene().selection != input.selection && s.drag.is_none() {
                s.finish_field(true);
                s.editor.scene.selection = input.selection;
                s.reconcile();
            }
            if s.fit_token != Some(input.fit) {
                s.fit_token = Some(input.fit);
                s.fit(input.focus);
            }
            if input.blocked && !s.blocked {
                s.command("blur", tx);
            }
            s.blocked = input.blocked;
            s.grid = input.grid;
            s.constrain = input.constrain;
            s.flat = input.flat;
            s.dark = input.dark;
            s.hover_row = input.hover;
            tx.instant();
        });
        Ok(())
    }
    #[cfg(target_arch = "wasm32")]
    pub fn command(&self, key: String, value: f32) {
        self.handle.update(move |s, tx| {
            if key == "zoom" && value.is_finite() && value > 0. {
                s.zoom(value / s.camera(s.stage.size()).zoom, None);
                tx.instant();
            } else {
                s.command(&key, tx);
            }
        });
    }
    #[cfg(target_arch = "wasm32")]
    pub fn fabric(&self, hoodie: bool, w: u32, h: u32, data: Vec<u8>) -> Result<(), String> {
        let pixels = rgba(w, h, data)?;
        let _ = fabric(hoodie).set(pixels);
        self.handle.update(|_, tx| tx.instant());
        Ok(())
    }
    pub fn image(&self, id: f64, w: u32, h: u32, data: Vec<u8>) -> Result<(), String> {
        let pixels = rgba(w, h, data)?;
        self.handle.update(move |s, tx| {
            s.images.insert(id as Id, pixels);
            tx.instant();
        });
        Ok(())
    }
    #[cfg(target_arch = "wasm32")]
    pub fn reference(&self, id: f64, flat: bool) {
        self.handle.update(move |s, tx| {
            s.reference = Some(id as Id);
            s.flat = flat;
            tx.instant();
        });
    }
}
fn rgba(w: u32, h: u32, data: Vec<u8>) -> Result<Pixels, String> {
    if w == 0 || h == 0 || w > 8192 || h > 8192 || data.len() != w as usize * h as usize * 4 {
        return Err("Invalid artwork dimensions".into());
    }
    Ok(Pixels::from_rgba(w, h, data))
}
