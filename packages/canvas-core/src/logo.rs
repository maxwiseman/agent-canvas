//! Logos are named families of live component sources. A placement is an
//! ordinary instance, so editing a source updates every product and export.
use crate::{Document, Id, Kind, Layer, Point, Rect, Scene};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Logo {
    pub id: Id,
    pub name: String,
    pub variants: Vec<LogoVariant>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogoVariant {
    pub source: Id,
    pub name: String,
}

impl Document {
    pub fn logo(&self, id: Id) -> Option<&Logo> {
        self.logos.iter().find(|l| l.id == id)
    }
    pub fn logo_variant(&self, source: Id) -> Option<(&Logo, &LogoVariant)> {
        self.logos.iter().find_map(|logo| {
            logo.variants
                .iter()
                .find(|v| v.source == source)
                .map(|v| (logo, v))
        })
    }
    pub fn logo_source(&self, node: &Layer) -> Option<Id> {
        let id = match node.kind {
            Kind::Component => node.id,
            Kind::Instance { source, .. } => source,
            _ => return None,
        };
        self.logo_variant(id).map(|_| id)
    }
    pub fn register_logo(&mut self, source: Id, family: &str, variant: &str) -> Result<Id, String> {
        let (family, variant) = (family.trim(), variant.trim());
        if family.is_empty() || variant.is_empty() || family.len() > 160 || variant.len() > 160 {
            return Err("Give the logo and its variant a short name.".into());
        }
        if !self
            .get(source)
            .is_some_and(|n| matches!(n.kind, Kind::Component))
        {
            return Err("Choose a component as the logo source.".into());
        }
        let existing = self
            .logos
            .iter()
            .find(|l| l.name.eq_ignore_ascii_case(family));
        if let Some(logo) = existing
            && logo
                .variants
                .iter()
                .any(|v| v.source != source && v.name.eq_ignore_ascii_case(variant))
        {
            return Err("Use a distinct variant name for this logo.".into());
        }
        let target = existing.map(|l| l.id);
        for l in &mut self.logos {
            l.variants.retain(|v| v.source != source);
        }
        let id = target.unwrap_or_else(|| {
            let id = self.reserve_id();
            self.logos.push(Logo {
                id,
                name: family.into(),
                variants: vec![],
            });
            id
        });
        self.logos
            .iter_mut()
            .find(|l| l.id == id)
            .unwrap()
            .variants
            .push(LogoVariant {
                source,
                name: variant.into(),
            });
        self.logos.retain(|l| !l.variants.is_empty());
        Ok(id)
    }
    pub fn remove_logo_variant(&mut self, source: Id) {
        for l in &mut self.logos {
            l.variants.retain(|v| v.source != source);
        }
        self.logos.retain(|l| !l.variants.is_empty());
    }
    pub fn logo_instance(&self, source: Id, origin: Point, width: f32) -> Result<Layer, String> {
        let (logo, variant) = self
            .logo_variant(source)
            .ok_or("Choose a registered logo variant.")?;
        let bounds = self.get(source).ok_or("Missing logo component.")?.bounds;
        let r = Rect::new(origin.x, origin.y, width, width * bounds.h / bounds.w);
        if !r.is_valid() {
            return Err("Expected a positive logo size.".into());
        }
        Ok(Layer::new(
            Kind::Instance {
                source,
                overrides: Default::default(),
            },
            r,
        )
        .named(format!("{} / {}", logo.name, variant.name)))
    }
    pub fn switch_variant(&mut self, id: Id, source: Id) -> Result<(), String> {
        let node = self.get(id).ok_or("Missing instance.")?;
        let Kind::Instance {
            source: previous, ..
        } = node.kind
        else {
            return Err("Select a logo instance.".into());
        };
        let family = self.logo_variant(previous).ok_or("Not a logo.")?.0;
        if !family.variants.iter().any(|v| v.source == source) {
            return Err("Choose a variant in the same logo family.".into());
        }
        if !self.page_of(id).is_some_and(|p| p.editable(id)) {
            return Err("Unlock the logo first.".into());
        }
        let variant = self.logo_instance(source, Point::ZERO, node.bounds.w)?;
        let node = self.get_mut(id).unwrap();
        node.bounds = Rect::centered(node.bounds.center(), variant.bounds.size());
        node.name = variant.name;
        node.kind = variant.kind;
        Ok(())
    }
    pub(crate) fn validate_logos(
        &self,
        ids: &mut BTreeSet<Id>,
        components: &BTreeSet<Id>,
    ) -> Result<(), String> {
        let mut names = BTreeSet::new();
        let mut sources = BTreeSet::new();
        for logo in &self.logos {
            if !ids.insert(logo.id)
                || logo.name.trim().is_empty()
                || logo.name.len() > 160
                || logo.variants.is_empty()
                || !names.insert(logo.name.to_ascii_lowercase())
            {
                return Err("Each logo needs a unique name and at least one variant.".into());
            }
            let mut labels = BTreeSet::new();
            for v in &logo.variants {
                if !components.contains(&v.source) {
                    return Err(
                        "Remove this logo variant from Assets before deleting its component."
                            .into(),
                    );
                }
                if !sources.insert(v.source)
                    || v.name.trim().is_empty()
                    || v.name.len() > 160
                    || !labels.insert(v.name.to_ascii_lowercase())
                {
                    return Err("Logo variants need distinct names and component sources.".into());
                }
            }
        }
        for r in &self.rules {
            if let Some(id) = r.spec.check.logo()
                && self.logo(id).is_none()
            {
                return Err("A brand rule refers to this logo. Update that rule before removing its last variant.".into());
            }
        }
        Ok(())
    }
}

impl Scene {
    pub fn make_logo(&mut self, family: &str, variant: &str) -> Result<Id, String> {
        let node = self.primary().ok_or("Select the logo artwork.")?;
        let source = if self.selection.len() == 1 && matches!(node.kind, Kind::Component) {
            node.id
        } else {
            let id = self.group(Kind::Component)?;
            self.doc.get_mut(id).unwrap().name = format!("{} / {}", family.trim(), variant.trim());
            id
        };
        self.doc.register_logo(source, family, variant)
    }
}
