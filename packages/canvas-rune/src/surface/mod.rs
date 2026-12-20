//! Shared Rune viewport. Compiled in each host so Rune's typed callbacks can
//! update that host's Studio directly without forwarding pointer events.
mod camera;
pub mod interaction;
mod viewport;
use crate::{fields::Field, paint, state::Studio};
pub use camera::Camera;
use canvas_core::{Document, Id, Kind, Layer, Point, Scene};
use paint::rgb;
use rune::{Color, El, TextStyle, text};
pub use viewport::surface;

#[cfg_attr(
    any(target_arch = "wasm32", target_os = "ios"),
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "snake_case")
)]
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

pub fn number(n: f32) -> String {
    let s = format!("{n:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub fn label(s: impl Into<String>, size: f32, weight: f32, c: Color) -> El {
    text(s.into()).font(TextStyle::new(size, weight)).color(c)
}
#[derive(Clone, Copy)]
#[cfg_attr(any(target_arch = "wasm32", target_os = "ios"), allow(dead_code))] // Desktop chrome uses the full palette.
pub struct Theme {
    pub dark: bool,
    pub motion: bool,
    pub material: Color,
    pub edge: Color,
    pub panel: Color,
    pub canvas: Color,
    pub grid: Color,
    pub field: Color,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub line: Color,
    pub accent: Color,
    pub highlight: Color,
    pub hover: Color,
    pub down: Color,
    pub component: Color,
    pub danger: Color,
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        let color = |light, darker| rgb(if dark { darker } else { light });
        let ink = if dark { Color::WHITE } else { Color::BLACK };
        Self {
            dark,
            motion: true,
            material: color(0xE3E4E7, 0x29292B),
            edge: color(0xC9CACE, 0x444447),
            panel: color(0xFCFCFD, 0x252527),
            canvas: color(0xEDEEF0, 0x19191B),
            grid: color(0xCFD1D6, 0x343437),
            field: color(0xF0F0F2, 0x323235),
            text: color(0x1C1C20, 0xF1F1F3),
            dim: color(0x595B64, 0xBFC0C5),
            faint: color(0x747680, 0x999BA2),
            line: color(0xDFE0E4, 0x39393B),
            accent: color(0x0079F9, 0x0A84FF),
            highlight: color(0xE0EDFF, 0x203E61),
            hover: ink.alpha(if dark { 0.075 } else { 0.055 }),
            down: ink.alpha(0.13),
            component: color(0x8042CC, 0xCA98FF),
            danger: color(0xC62628, 0xFF6A68),
        }
    }
}
impl Studio {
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

    pub fn commit_text(&mut self, id: Id, value: String) {
        self.edit("Edit text", |s| {
            let n = s.doc.get_mut(id).ok_or("Unknown text.")?;
            if let Kind::Text(t) = &mut n.kind {
                if n.name == "Text"
                    || n.name == t.text.replace('\n', " ")
                    || n.name.starts_with("Text ")
                {
                    let name = value.trim().replace('\n', " ");
                    if !name.is_empty() {
                        n.name = name.chars().take(56).collect();
                    }
                }
                t.text = value.clone();
                n.bounds.h = n
                    .bounds
                    .h
                    .max(t.size * t.line_height * t.text.lines().count() as f32);
            }
            Ok(())
        })
    }
}
