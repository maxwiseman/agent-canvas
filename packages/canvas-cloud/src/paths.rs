//! Path editing uses layer-local pixels at the API boundary and normalized
//! coordinates in the file. Moving an anchor translates both handles by default.
use canvas_core::{Document, Id, Kind, Layer, Point, Vertex};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

fn check(layer: &Layer) -> Result<(), String> {
    match layer.kind {
        Kind::Vector { .. }
        | Kind::Ellipse
        | Kind::Rectangle
        | Kind::Polygon { .. }
        | Kind::Line { .. } => Ok(()),
        _ => Err("Choose a vector or shape layer. For an instance, inspect its source.".into()),
    }
}
pub fn inspect(doc: &Document, id: Id, offset: usize) -> Result<Value, String> {
    let layer = doc.get(id).ok_or("Missing layer.")?;
    check(layer)?;
    let bounds = layer.bounds;
    let paths = layer.contours();
    let total: usize = paths.iter().map(|p| p.vertices.len()).sum();
    let mut points = Vec::new();
    let mut index = 0;
    for (path, p) in paths.iter().enumerate() {
        for (i, v) in p.vertices.iter().enumerate() {
            if index >= offset && points.len() < 64 {
                let v = v.map(|v| v.scaled(bounds.w, bounds.h));
                let next = p
                    .vertices
                    .get(i + 1)
                    .or_else(|| p.closed.then(|| &p.vertices[0]));
                let command = match next {
                    None => "end",
                    Some(n) if p.vertices[i].straight_to(*n) => "L",
                    _ => "C",
                };
                points.push(
                    json!({"path":path,"index":i,"closed":p.closed,"count":p.vertices.len(),
                    "at":v.at,"incoming":v.incoming,"outgoing":v.outgoing,"toNext":command}),
                );
            }
            index += 1;
        }
    }
    Ok(
        json!({"id":id,"bounds":bounds,"rotation":layer.rotation,"total":total,
      "coordinates":"Pixels from the unrotated layer origin. Handles are absolute. Each contour starts at M. C uses outgoing then the next incoming. Closed contours return to index 0.",
      "points":points,"nextOffset":(offset.saturating_add(64)<total).then(||offset+64)}),
    )
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    Move {
        path: usize,
        index: usize,
        at: Option<Point>,
        incoming: Option<Point>,
        outgoing: Option<Point>,
    },
    Insert {
        path: usize,
        index: usize,
        at: Point,
        incoming: Option<Point>,
        outgoing: Option<Point>,
    },
    Remove {
        path: usize,
        index: usize,
    },
    Split {
        path: usize,
        index: usize,
        t: f32,
    },
    Close {
        path: usize,
        closed: bool,
    },
}
pub fn edit(doc: &mut Document, id: Id, edits: Vec<Op>, convert: bool) -> Result<Value, String> {
    let layer = doc.get_mut(id).ok_or("Missing layer.")?;
    check(layer)?;
    if !matches!(layer.kind, Kind::Vector { .. }) && !convert {
        return Err("Set convert=true to turn this shape into editable paths.".into());
    }
    if edits.is_empty() || edits.len() > 256 {
        return Err("Supply 1–256 path edits.".into());
    }
    let (w, h) = (layer.bounds.w, layer.bounds.h);
    let unit = |p: Point| p.scaled(1. / w, 1. / h);
    let mut paths = layer.contours();
    for edit in edits {
        let k = match &edit {
            Op::Move { path, .. }
            | Op::Insert { path, .. }
            | Op::Split { path, .. }
            | Op::Remove { path, .. }
            | Op::Close { path, .. } => *path,
        };
        let path = paths.get_mut(k).ok_or("Unknown contour.")?;
        let vs = &mut path.vertices;
        let bad = "Point index outside this contour.";
        match edit {
            Op::Move {
                index,
                at,
                incoming,
                outgoing,
                ..
            } => {
                if at.is_none() && incoming.is_none() && outgoing.is_none() {
                    return Err("Provide an anchor or handle.".into());
                }
                let v = vs.get_mut(index).ok_or(bad)?;
                if let Some(at) = at {
                    let delta = unit(at) - v.at;
                    *v = v.map(|p| p + delta);
                }
                if let Some(p) = incoming {
                    v.incoming = unit(p)
                }
                if let Some(p) = outgoing {
                    v.outgoing = unit(p)
                }
            }
            Op::Insert {
                index,
                at,
                incoming,
                outgoing,
                ..
            } => {
                if index > vs.len() {
                    return Err(bad.into());
                }
                vs.insert(
                    index,
                    Vertex {
                        at: unit(at),
                        incoming: unit(incoming.unwrap_or(at)),
                        outgoing: unit(outgoing.unwrap_or(at)),
                    },
                );
            }
            Op::Split { index, t, .. } => {
                if !(0. < t && t < 1.)
                    || index >= vs.len()
                    || (index + 1 == vs.len() && !path.closed)
                {
                    return Err("Split an existing segment at 0 < t < 1.".into());
                }
                let end = (index + 1) % vs.len();
                let mut next = vs[end];
                let new = vs[index].split(&mut next, t);
                vs[end] = next;
                vs.insert(index + 1, new);
            }
            Op::Remove { index, .. } => {
                if index >= vs.len() {
                    return Err(bad.into());
                }
                if vs.len() <= 2 {
                    return Err("Keep at least two points in a path.".into());
                }
                vs.remove(index);
            }
            Op::Close { closed, .. } => path.closed = closed,
        }
    }
    let count: usize = paths.iter().map(|p| p.vertices.len()).sum();
    layer.kind = Kind::Vector {
        paths: Arc::new(paths),
    };
    Ok(json!({"id":id,"points":count}))
}
#[cfg(test)]
mod tests {
    use super::*;

    fn change(
        doc: &mut Document,
        id: Id,
        operations: Value,
        convert: bool,
    ) -> Result<Value, String> {
        edit(
            doc,
            id,
            serde_json::from_value(operations).unwrap(),
            convert,
        )
    }

    #[test]
    fn paged_points_use_local_pixels_and_preserve_the_curve() {
        let mut doc = canvas_core::example::festival();
        let first = inspect(&doc, 21, 0).unwrap();
        let start = &first["points"][0];
        assert_eq!(first["points"].as_array().unwrap().len(), 64);
        assert_eq!(first["nextOffset"], 64);
        let page = inspect(&doc, 21, 64).unwrap();
        assert_ne!(start["path"], page["points"][0]["path"]);
        assert_eq!(start["toNext"], "C");
        let read = |v: &Value| serde_json::from_value::<Point>(v.clone()).unwrap();
        let a = read(&start["at"]);
        let b = read(&start["outgoing"]);
        let c = read(&first["points"][1]["incoming"]);
        let d = read(&first["points"][1]["at"]);
        change(
            &mut doc,
            21,
            json!([{"op":"split","path":0,"index":0,"t":0.5}]),
            false,
        )
        .unwrap();
        let split = inspect(&doc, 21, 0).unwrap();
        let mid = read(&split["points"][1]["at"]);
        assert!((mid - (a + b * 3. + c * 3. + d) * 0.125).len() < 0.001);
        let delta = Point::new(20., -10.);
        change(
            &mut doc,
            21,
            json!([{"op":"move","path":0,"index":1,"at":mid+delta}]),
            false,
        )
        .unwrap();
        let moved = inspect(&doc, 21, 0).unwrap();
        for field in ["at", "incoming", "outgoing"] {
            assert!(
                (read(&moved["points"][1][field]) - read(&split["points"][1][field]) - delta).len()
                    < 0.001
            );
        }
        doc.validate().unwrap();
    }

    #[test]
    fn converting_requires_consent_and_invalid_batches_do_not_apply() {
        let mut doc = canvas_core::example::festival();
        let edits = json!([{"op":"insert","path":0,"index":1,"at":{"x":20,"y":0}}]);
        assert!(change(&mut doc, 24, edits.clone(), false).is_err());
        assert!(matches!(doc.get(24).unwrap().kind, Kind::Rectangle));
        change(&mut doc, 24, edits, true).unwrap();
        let before = inspect(&doc, 24, 0).unwrap();
        assert!(change(&mut doc,24,json!([{"op":"remove","path":0,"index":1},{"op":"split","path":0,"index":50,"t":0.5}]),false).is_err());
        assert_eq!(before, inspect(&doc, 24, 0).unwrap());
        change(
            &mut doc,
            24,
            json!([{"op":"close","path":0,"closed":false},{"op":"remove","path":0,"index":1}]),
            false,
        )
        .unwrap();
        assert_eq!(inspect(&doc, 24, 0).unwrap()["points"][3]["toNext"], "end");
        doc.validate().unwrap();
    }
}
