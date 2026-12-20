use crate::{Document, Id, Layer, Rect};
use std::collections::VecDeque;

/// Selection is client state. Restore it with history without dirtying the file on navigation.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub doc: Document,
    pub page: Id,
    pub selection: Vec<Id>,
}

impl Scene {
    pub fn new(doc: Document) -> Self {
        Self {
            page: doc.pages[0].id,
            doc,
            selection: vec![],
        }
    }
    pub fn page(&self) -> &Layer {
        self.doc.get(self.page).expect("active page")
    }
    pub fn page_mut(&mut self) -> &mut Layer {
        self.doc.get_mut(self.page).expect("active page")
    }
    pub fn primary(&self) -> Option<&Layer> {
        self.selection.last().and_then(|id| self.page().get(*id))
    }
    pub fn bounds(&self) -> Option<Rect> {
        self.selection
            .iter()
            .filter_map(|&id| {
                let r = self.page().world(id)?;
                let n = self.page().get(id)?;
                Some(if self.selection.len() > 1 {
                    r.rotated(n.rotation)
                } else {
                    r
                })
            })
            .reduce(Rect::union)
    }
    pub fn select(&mut self, id: Id, extend: bool) {
        if !extend {
            self.selection.clear();
        }
        if extend && self.selection.contains(&id) {
            self.selection.retain(|k| *k != id);
            return;
        }
        if id == self.page {
            return;
        }
        let page = self.doc.get(self.page).unwrap();
        if let Some(n) = page.get(id) {
            // A transform must never apply twice to an ancestor and one of its children.
            self.selection.retain(|&k| {
                n.get(k).is_none() && page.get(k).is_some_and(|a| a.get(id).is_none())
            });
            self.selection.push(id);
        }
    }
    pub fn select_all(&mut self) {
        let parent = self
            .primary()
            .and_then(|n| self.page().parent(n.id))
            .unwrap_or_else(|| self.page());
        self.selection = parent
            .children
            .iter()
            .filter(|n| !n.hidden && !n.locked)
            .map(|n| n.id)
            .collect();
    }
    pub fn go_to(&mut self, page: Id) {
        if self.doc.pages.iter().any(|p| p.id == page) {
            self.page = page;
            self.selection.clear();
        }
    }
    pub fn editable(&self) -> bool {
        !self.selection.is_empty() && self.selection.iter().all(|&id| self.page().editable(id))
    }
    fn finish(&mut self) -> Result<(), String> {
        if !self.doc.pages.iter().any(|p| p.id == self.page) {
            return Err("Page is missing.".into());
        }
        for p in &mut self.doc.pages {
            p.reflow();
        }
        self.doc.refresh_anchors();
        self.doc.exceptions.retain(|x| {
            self.doc.rules.iter().any(|r| r.id == x.rule)
                && self
                    .doc
                    .pages
                    .iter()
                    .any(|page| page.get(x.layer).is_some())
        });
        self.doc.validate()?;
        let page = self.doc.get(self.page).unwrap();
        self.selection.retain(|&id| page.get(id).is_some());
        Ok(())
    }
}

struct Entry {
    scene: Scene,
    revision: u64,
    label: &'static str,
}

/// A gesture and a batch submitted by a tool use the same atomic commit.
/// Large immutable image and vector payloads are shared across revisions.
pub struct Editor {
    pub scene: Scene,
    undo: VecDeque<Entry>,
    redo: Vec<Entry>,
    pending: Option<Entry>,
    revision: u64,
    serial: u64,
    saved: u64,
}

impl Editor {
    pub fn new(doc: Document) -> Self {
        Self {
            scene: Scene::new(doc),
            undo: VecDeque::new(),
            redo: Vec::new(),
            pending: None,
            revision: 0,
            serial: 0,
            saved: 0,
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn dirty(&self) -> bool {
        self.revision != self.saved
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.revision;
    }
    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.back().map(|e| e.label)
    }
    pub fn redo_label(&self) -> Option<&'static str> {
        self.redo.last().map(|e| e.label)
    }
    pub fn editing(&self) -> bool {
        self.pending.is_some()
    }
    pub fn begin(&mut self, label: &'static str) {
        if !self.editing() {
            self.pending = Some(Entry {
                scene: self.scene.clone(),
                revision: self.revision,
                label,
            });
        }
    }
    pub fn before(&self) -> &Scene {
        self.pending.as_ref().map_or(&self.scene, |e| &e.scene)
    }
    pub fn reset_preview(&mut self) {
        if let Some(e) = &self.pending {
            self.scene.clone_from(&e.scene);
        }
    }
    pub fn cancel(&mut self) {
        if let Some(e) = self.pending.take() {
            self.scene = e.scene;
        }
    }
    pub fn commit(&mut self) -> Result<(), String> {
        let Some(e) = self.pending.take() else {
            return Ok(());
        };
        if let Err(err) = self.scene.finish() {
            self.scene = e.scene;
            return Err(err);
        }
        if e.scene.doc != self.scene.doc {
            self.serial += 1;
            self.revision = self.serial;
            self.undo.push_back(e);
            if self.undo.len() > 100 {
                self.undo.pop_front();
            }
            self.redo.clear();
        }
        Ok(())
    }
    pub fn edit(
        &mut self,
        label: &'static str,
        op: impl FnOnce(&mut Scene) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.editing() {
            return Err("Finish the current edit first.".into());
        }
        self.begin(label);
        if let Err(err) = op(&mut self.scene) {
            self.cancel();
            return Err(err);
        }
        self.commit()
    }
    fn swap(&mut self, mut entry: Entry) -> Entry {
        std::mem::swap(&mut self.scene, &mut entry.scene);
        std::mem::swap(&mut self.revision, &mut entry.revision);
        entry
    }
    pub fn undo(&mut self) {
        self.cancel();
        if let Some(e) = self.undo.pop_back() {
            let e = self.swap(e);
            self.redo.push(e);
        }
    }
    pub fn redo(&mut self) {
        self.cancel();
        if let Some(e) = self.redo.pop() {
            let e = self.swap(e);
            self.undo.push_back(e);
        }
    }
}
