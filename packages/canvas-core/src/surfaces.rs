//! A collection is a section of ordinary product frames. Child order is the
//! reading order. Dragging artwork never changes playback order or stable IDs.
use crate::{Document, Id, Kind, Layer, Point, Product, Rect};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Surface {
    pub notes: String,
    pub section: String,
    pub skipped: bool,
    pub transition: Transition,
}
impl Surface {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transition {
    #[default]
    Cut,
    Fade,
    Push,
}

impl Product {
    pub fn multiple(self) -> bool {
        matches!(
            self,
            Self::Deck
                | Self::Pdf
                | Self::Carousel
                | Self::Brochure
                | Self::Website
                | Self::Mobile
                | Self::TShirt
                | Self::Hoodie
        )
    }
    pub fn unit(self) -> &'static str {
        match self {
            Self::Deck => "Slide",
            Self::Mobile | Self::Website => "Screen",
            Self::TShirt | Self::Hoodie => "Side",
            Self::Carousel => "Card",
            _ => "Page",
        }
    }
    pub fn start(self, mut first: Layer) -> Layer {
        if !self.multiple() {
            return first;
        }
        let origin = first.bounds.origin();
        first.name = if self.garment() {
            "Front".into()
        } else {
            format!("{} 1", self.unit())
        };
        let mut frames = vec![first];
        if self.garment() {
            let mut back = self.frame(Point::ZERO).named("Back");
            back.fill = frames[0].fill;
            frames.push(back)
        }
        self.collect(origin, self.name(), frames)
    }
    pub fn collect(self, origin: Point, name: &str, children: Vec<Layer>) -> Layer {
        let mut root = Layer::new(Kind::Section, Rect::new(origin.x, origin.y, 1., 1.)).named(name);
        root.collection = Some(self);
        root.children = children;
        root.fill = None;
        root.arrange_surfaces();
        root
    }
}

impl Layer {
    pub fn surfaces(&self) -> impl Iterator<Item = &Layer> {
        self.children
            .iter()
            .filter(|f| self.collection.is_some() && f.product == self.collection)
    }
    pub fn playback(&self) -> impl Iterator<Item = &Layer> {
        self.surfaces().filter(|f| !f.hidden && !f.surface.skipped)
    }
    pub fn arrange_surfaces(&mut self) {
        let mut x: f32 = 0.;
        let mut y: f32 = 0.;
        let mut row: f32 = 0.;
        let mut w: f32 = 1.;
        let mut col = 0;
        for f in &mut self.children {
            if f.product != self.collection {
                continue;
            }
            if col == 4 || col > 0 && !f.surface.section.is_empty() {
                y += row + 96.;
                x = 0.;
                row = 0.;
                col = 0
            }
            f.bounds.x = x;
            f.bounds.y = y;
            row = row.max(f.bounds.h);
            x += f.bounds.w;
            w = w.max(x);
            x += 64.;
            col += 1;
        }
        self.bounds.w = w;
        self.bounds.h = (y + row).max(1.);
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum SurfaceEdit {
    Add {
        after: Option<Id>,
        template: Option<Id>,
    },
    Duplicate {
        id: Id,
    },
    Move {
        id: Id,
        index: usize,
    },
    Update {
        id: Id,
        name: Option<String>,
        notes: Option<String>,
        section: Option<String>,
        skipped: Option<bool>,
        transition: Option<Transition>,
    },
    Remove {
        id: Id,
    },
    Arrange,
}
impl Document {
    pub fn collection_for(&self, mut id: Id) -> Option<(&Layer, Option<&Layer>)> {
        let mut child = None;
        loop {
            let n = self.get(id)?;
            if n.collection.is_some() {
                return Some((n, child.filter(|c: &&Layer| c.product == n.collection)));
            }
            child = Some(n);
            id = self.parent(id)?.id;
        }
    }
    pub fn edit_surface(&mut self, root: Id, edit: SurfaceEdit) -> Result<Id, String> {
        let parent = self.get(root).ok_or("Unknown collection.")?;
        let product = parent.collection.ok_or("Choose a multi-surface product.")?;
        let page = self.page_of(root).ok_or("Unknown page.")?;
        if !page.editable(root) {
            return Err("Unlock this product first.".into());
        }
        let frames: Vec<_> = parent.surfaces().collect();
        let position = |id| {
            frames
                .iter()
                .position(|f| f.id == id)
                .ok_or("Choose a surface in this product.")
        };
        let check = |id| {
            let index = position(id)?;
            if frames[index].locked {
                return Err("Unlock this surface first.");
            }
            Ok(index)
        };
        let mut selected = root;
        match edit {
            SurfaceEdit::Update {
                id,
                name,
                notes,
                section,
                skipped,
                transition,
            } => {
                check(id)?;
                let n = self.get_mut(id).unwrap();
                if let Some(v) = name {
                    n.name = v
                }
                if let Some(v) = notes {
                    n.surface.notes = v
                }
                if let Some(v) = section {
                    n.surface.section = v
                }
                if let Some(v) = skipped {
                    n.surface.skipped = v
                }
                if let Some(v) = transition {
                    n.surface.transition = v
                }
                return Ok(id);
            }
            SurfaceEdit::Remove { id } => {
                let i = check(id)?;
                if frames.len() < 2 {
                    return Err("Keep at least one surface.".into());
                }
                selected = frames[if i == 0 { 1 } else { i - 1 }].id;
                self.get_mut(root).unwrap().children.retain(|n| n.id != id);
            }
            SurfaceEdit::Move { id, index } => {
                check(id)?;
                let target = frames.get(index).ok_or("Invalid destination.")?.id;
                let children = &mut self.get_mut(root).unwrap().children;
                let from = children.iter().position(|n| n.id == id).unwrap();
                let to = children.iter().position(|n| n.id == target).unwrap();
                let n = children.remove(from);
                children.insert(to, n);
                selected = id;
            }
            SurfaceEdit::Add { .. } | SurfaceEdit::Duplicate { .. } => {
                let (after, template, copy) = match edit {
                    SurfaceEdit::Add { after, template } => (after, template, false),
                    SurfaceEdit::Duplicate { id } => (Some(id), Some(id), true),
                    _ => unreachable!(),
                };
                let at = after.map(position).transpose()?;
                let mut f = if let Some(id) = template {
                    frames[position(id)?].clone()
                } else {
                    let mut blank = product.frame(Point::ZERO);
                    if let Some(prev) = at.map(|i| frames[i]).or_else(|| frames.last().copied()) {
                        blank.bounds = prev.bounds;
                        blank.fill = prev.fill;
                    }
                    blank
                };
                if copy {
                    f.name.push_str(" copy")
                } else {
                    f.name = format!("{} {}", product.unit(), frames.len() + 1);
                    f.surface = Surface::default()
                }
                f.locked = false;
                f.hidden = false;
                selected = self.insert(root, f)?;
                if let Some(id) = after {
                    let list = &mut self.get_mut(root).unwrap().children;
                    let item = list.pop().unwrap();
                    let i = list.iter().position(|n| n.id == id).unwrap();
                    list.insert(i + 1, item);
                }
            }
            SurfaceEdit::Arrange => {}
        }
        self.get_mut(root).unwrap().arrange_surfaces();
        Ok(selected)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sequence_survives_movement_and_serialization() {
        let mut doc = Document::new("Festival");
        let mut first = Product::Deck.frame(Point::ZERO);
        first.children.push(Product::Poster.frame(Point::ZERO));
        first.surface.notes = "Start".into();
        let root = doc.insert(1, Product::Deck.start(first)).unwrap();
        let a = doc.get(root).unwrap().children[0].id;
        assert!(
            doc.edit_surface(root, SurfaceEdit::Remove { id: a })
                .is_err()
        );
        let b = doc
            .edit_surface(
                root,
                SurfaceEdit::Add {
                    after: Some(a),
                    template: Some(a),
                },
            )
            .unwrap();
        let child = doc.get(b).unwrap().children[0].id;
        assert_ne!(doc.get(a).unwrap().children[0].id, child);
        assert!(doc.get(b).unwrap().surface.empty());
        assert_eq!(doc.collection_for(child).unwrap().1.unwrap().id, b);
        let c = doc
            .edit_surface(root, SurfaceEdit::Duplicate { id: a })
            .unwrap();
        assert_eq!(doc.get(c).unwrap().surface.notes, "Start");
        doc.edit_surface(root, SurfaceEdit::Move { id: b, index: 0 })
            .unwrap();
        doc.get_mut(a).unwrap().surface.skipped = true;
        doc.get_mut(b).unwrap().bounds.x = 5000.;
        let doc: Document = serde_json::from_slice(&serde_json::to_vec(&doc).unwrap()).unwrap();
        doc.validate().unwrap();
        assert_eq!(
            doc.get(root)
                .unwrap()
                .playback()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            [b, c]
        );
    }
    #[test]
    fn apparel_has_two_sides_and_posters_stay_single() {
        let shirt = Product::TShirt.start(Product::TShirt.frame(Point::ZERO));
        assert_eq!(
            shirt
                .surfaces()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            ["Front", "Back"]
        );
        assert!(
            Product::Poster
                .start(Product::Poster.frame(Point::ZERO))
                .collection
                .is_none()
        );
    }
}
