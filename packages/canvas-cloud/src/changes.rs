//! A journal entry contains only changed properties. The previous values
//! guard concurrent writes. Stable identities let independent edits commute,
//! even when another editor has moved siblings in the layer stack.
use canvas_core::Document;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Key {
    Field(String),
    Item { id: u64 },
    Variant { source: u64 },
    Exception { rule: u64, layer: u64 },
    Index { index: usize },
}

impl Key {
    fn of(value: &Value) -> Option<Self> {
        if let Some(id) = value.get("id").and_then(Value::as_u64) {
            return Some(Self::Item { id });
        }
        if let Some(source) = value.get("source").and_then(Value::as_u64) {
            return Some(Self::Variant { source });
        }
        Some(Self::Exception {
            rule: value.get("rule")?.as_u64()?,
            layer: value.get("layer")?.as_u64()?,
        })
    }
    fn offset(&self, items: &[Value]) -> Option<usize> {
        if let Self::Index { index } = self {
            return (*index < items.len()).then_some(*index);
        }
        items
            .iter()
            .position(|item| Self::of(item).as_ref() == Some(self))
    }
    fn list(&self) -> bool {
        matches!(self,Self::Field(s) if matches!(s.as_str(),"pages"|"children"|"agents"|"logos"|"rules"|"swatches"|"variants"|"notes"|"replies"|"exceptions"))
    }
}

// Missing and null are distinct. An absent field deletes a property, while a
// JSON null clears an optional value such as a fill.
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    path: Vec<Key>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    before: Option<Value>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    after: Option<Value>,
}

pub fn diff(base: &Document, edited: &Document) -> Result<Vec<Change>, String> {
    let a = serde_json::to_value(base).map_err(|e| e.to_string())?;
    let b = serde_json::to_value(edited).map_err(|e| e.to_string())?;
    let mut out = vec![];
    walk(&mut out, &mut vec![], Some(&a), Some(&b));
    Ok(out)
}

fn walk(out: &mut Vec<Change>, path: &mut Vec<Key>, a: Option<&Value>, b: Option<&Value>) {
    if a == b {
        return;
    }
    if let (Some(Value::Object(left)), Some(Value::Object(right))) = (a, b) {
        // A changed kind is one operation. Retaining properties from a
        // different shape or fill representation would make an invalid node.
        if left.get("type") == right.get("type") {
            let keys: BTreeSet<_> = left.keys().chain(right.keys()).collect();
            for key in keys {
                path.push(Key::Field(key.clone()));
                walk(out, path, left.get(key), right.get(key));
                path.pop();
            }
            return;
        }
    }
    if path.last().is_some_and(Key::list) {
        let left = a.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let right = b.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        // Notes are append-only. A reply can be applied to an earlier
        // message while a second message is being written.
        if matches!(path.last(),Some(Key::Field(s)) if matches!(s.as_str(),"notes"|"replies")) {
            if left.len() <= right.len() {
                for (index, item) in right.iter().enumerate() {
                    path.push(Key::Index { index });
                    walk(out, path, left.get(index), Some(item));
                    path.pop();
                }
                return;
            }
        } else {
            let old: BTreeMap<_, _> = left.iter().filter_map(|v| Some((Key::of(v)?, v))).collect();
            let new: BTreeMap<_, _> = right
                .iter()
                .filter_map(|v| Some((Key::of(v)?, v)))
                .collect();
            // Keep order changes atomic. A changed z-order cannot retarget
            // a later write to a different layer.
            let retained = left
                .iter()
                .filter_map(Key::of)
                .filter(|id| new.contains_key(id));
            let inserted = right
                .iter()
                .filter_map(Key::of)
                .filter(|id| !old.contains_key(id));
            if old.len() == left.len()
                && new.len() == right.len()
                && retained
                    .chain(inserted)
                    .eq(right.iter().filter_map(Key::of))
            {
                for (id, item) in &old {
                    path.push(id.clone());
                    walk(out, path, Some(item), new.get(id).copied());
                    path.pop();
                }
                for item in right {
                    let id = Key::of(item).unwrap();
                    if !old.contains_key(&id) {
                        path.push(id);
                        walk(out, path, None, Some(item));
                        path.pop();
                    }
                }
                return;
            }
        }
    }
    out.push(Change {
        path: path.clone(),
        before: a.cloned(),
        after: b.cloned(),
    });
}

fn same(a: &Value, b: &Value) -> bool {
    // A JS JSON roundtrip can turn the number 1.0 into the number 1.
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            // Scene geometry is f32. A trip through JavaScript's decimal
            // formatting can change an f64 by one bit. Integer identities
            // still compare exactly, including above the f32 precision limit.
            if x.is_f64() && y.is_f64() {
                x.as_f64().map(|n| n as f32) == y.as_f64().map(|n| n as f32)
            } else {
                x.as_f64() == y.as_f64()
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|y| same(v, y)))
        }
        _ => a == b,
    }
}
fn matches_value(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => same(x, y),
        _ => false,
    }
}

const CONFLICT: &str = "Another editor changed the same property.";
const INVALID: &str = "Invalid canvas change.";
fn apply_one(doc: &mut Value, op: &Change) -> Result<(), String> {
    let (key, parents) = op.path.split_last().ok_or(INVALID)?;
    if op.path.len() > 110 || op.before.is_none() && op.after.is_none() {
        return Err(INVALID.into());
    }
    let mut node = doc;
    for (i, part) in parents.iter().enumerate() {
        node = match part {
            Key::Field(k) => {
                let object = node.as_object_mut().ok_or(CONFLICT)?;
                if part.list() && i + 1 == parents.len() && op.before.is_none() {
                    object.entry(k).or_insert_with(|| Value::Array(vec![]));
                }
                object.get_mut(k).ok_or(CONFLICT)?
            }
            id => {
                let items = node.as_array_mut().ok_or(CONFLICT)?;
                let index = id.offset(items).ok_or(CONFLICT)?;
                &mut items[index]
            }
        };
    }
    let allowed = |current: Option<&Value>| {
        if matches_value(current, op.after.as_ref()) {
            Ok(false)
        } else if matches_value(current, op.before.as_ref()) {
            Ok(true)
        } else {
            Err(CONFLICT.to_string())
        }
    };
    if let Key::Field(k) = key {
        let map = node.as_object_mut().ok_or(CONFLICT)?;
        if parents.is_empty() && k == "next_id" {
            let next = op.after.as_ref().and_then(Value::as_u64).ok_or(INVALID)?;
            let previous = map.get(k).and_then(Value::as_u64).ok_or(INVALID)?;
            map.insert(k.clone(), Value::from(previous.max(next)));
        } else if allowed(map.get(k))? {
            if let Some(value) = &op.after {
                map.insert(k.clone(), value.clone());
            } else {
                map.remove(k);
            }
        }
    } else {
        let items = node.as_array_mut().ok_or(CONFLICT)?;
        let position = key.offset(items);
        if !allowed(position.map(|i| &items[i]))? {
            return Ok(());
        }
        match (&op.after, position) {
            (None, Some(i)) => {
                items.remove(i);
            }
            (Some(item), Some(i)) => items[i] = item.clone(),
            (Some(item), None) => {
                if let Key::Index { index } = key {
                    if *index != items.len() {
                        return Err(CONFLICT.into());
                    }
                } else if Key::of(item).as_ref() != Some(key) {
                    return Err(INVALID.into());
                }
                items.push(item.clone());
            }
            _ => return Err(INVALID.into()),
        }
    }
    Ok(())
}

/// Apply the complete batch or report a conflict without changing the input.
pub fn apply(base: &Document, changes: &[Change]) -> Result<Document, String> {
    let mut value = serde_json::to_value(base).map_err(|e| e.to_string())?;
    for op in changes {
        apply_one(&mut value, op)?;
    }
    let doc: Document = serde_json::from_value(value).map_err(|_| INVALID.to_string())?;
    doc.validate()?;
    Ok(doc)
}
pub fn merge(base: &Document, edited: &Document, current: &Document) -> Result<Document, String> {
    apply(current, &diff(base, edited)?)
}
#[cfg(test)]
mod tests {
    use super::*;
    use canvas_core::{Anchor, Document, Ink, Kind, Layer, Point, Rect, example};

    #[test]
    fn moving_a_logo_and_swapping_its_variant_commute() {
        let mut base = example::festival();
        let family = &base.logos[0];
        let (source, alternate) = (family.variants[0].source, family.variants[1].source);
        let id = base
            .insert(
                20,
                base.logo_instance(source, Point::new(80., 60.), 210.)
                    .unwrap(),
            )
            .unwrap();
        let mut mine = base.clone();
        mine.get_mut(id).unwrap().bounds.x += 42.;
        let mut agent = base.clone();
        agent.switch_variant(id, alternate).unwrap();
        let a = merge(&base, &mine, &agent).unwrap();
        let b = merge(&base, &agent, &mine).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.get(id).unwrap().bounds.x, 122.);
        assert_eq!(a.logo_source(a.get(id).unwrap()), Some(alternate));
    }

    #[test]
    fn two_writers_to_the_same_field_keep_both_originals() {
        let base = example::festival();
        let mut mine = base.clone();
        let mut agent = base.clone();
        mine.get_mut(21).unwrap().name = "Mine".into();
        agent.get_mut(21).unwrap().name = "Theirs".into();
        agent.get_mut(21).unwrap().opacity = 0.5;
        assert_eq!(merge(&base, &agent, &mine).unwrap_err(), CONFLICT);
        assert_eq!(mine.get(21).unwrap().opacity, base.get(21).unwrap().opacity);
        assert_eq!(agent.get(21).unwrap().name, "Theirs");
    }

    #[test]
    fn wire_round_trip_covers_create_delete_null_reorder_and_replay() {
        let mut base = Document::new("Changes");
        for i in 0..3 {
            let mut next = base.clone();
            next.insert(
                1,
                Layer::new(Kind::Rectangle, Rect::new(20. * i as f32, 20., 20., 20.)),
            )
            .unwrap();
            let changes = diff(&base, &next).unwrap();
            let value = serde_json::to_string(&changes).unwrap();
            let from_wire: Vec<Change> = serde_json::from_str(&value).unwrap();
            assert_eq!(apply(&base, &from_wire).unwrap(), next);
            assert_eq!(apply(&next, &from_wire).unwrap(), next);
            assert_eq!(
                merge(&next, &base, &next).unwrap(),
                base_with_counter(&base, &next)
            );
            base = next;
        }
        let mut updated = base.clone();
        updated.pages[0].children.swap(0, 1);
        updated.get_mut(2).unwrap().fill = None;
        assert_eq!(merge(&base, &updated, &base).unwrap(), updated);
        let mut current = base.clone();
        current.get_mut(2).unwrap().fill = None;
        let wire = serde_json::to_vec(&diff(&base, &current).unwrap()).unwrap();
        let batch: Vec<Change> = serde_json::from_slice(&wire).unwrap();
        assert_eq!(apply(&base, &batch).unwrap(), current);
        let mut reordered = base.clone();
        reordered.pages[0].children.reverse();
        let result = apply(&reordered, &batch).unwrap();
        assert_eq!(result.get(2).unwrap().fill, None);
        assert_ne!(result.get(4).unwrap().fill, None);
    }

    fn base_with_counter(base: &Document, newer: &Document) -> Document {
        let mut value = serde_json::to_value(base).unwrap();
        value["next_id"] = serde_json::to_value(newer).unwrap()["next_id"].clone();
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn agent_reply_and_follow_up_can_arrive_out_of_order() {
        let mut base = example::festival();
        let bot = base.add_agent("Pip".to_owned(), false, 7);
        let anchor = Anchor::at(&base.pages[0], Point::new(207., 460.), 0.);
        let pin = base.comment(bot, anchor, "Please adjust".into()).unwrap();
        let mut answer = base.clone();
        answer
            .comment_mut(pin)
            .unwrap()
            .replies
            .push(canvas_core::Reply {
                text: "Done.".into(),
                from_agent: true,
            });
        answer.get_mut(20).unwrap().fill = Some(Ink::Rgb(0x0000ff));
        let mut mine = base.clone();
        mine.comment(bot, anchor, "Another request.".into())
            .unwrap();
        let merged = merge(&base, &answer, &mine).unwrap();
        assert_eq!(merged.agent(bot).unwrap().notes.len(), 2);
        assert_eq!(
            merged.agent(bot).unwrap().notes[0]
                .pin
                .as_ref()
                .unwrap()
                .replies
                .len(),
            1
        );
        assert_eq!(merged.get(20).unwrap().fill, Some(Ink::Rgb(0x0000ff)));
        assert_eq!(merged, merge(&base, &mine, &answer).unwrap());
    }
}
