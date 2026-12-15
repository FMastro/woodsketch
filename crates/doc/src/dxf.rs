//! Reading DXF drawings: a plan from a client, or a shop drawing somebody else made.
//!
//! What's read: the linework a plan is made of -- `LINE`, `LWPOLYLINE`, `POLYLINE` (with its
//! `VERTEX` list), `ARC` and `CIRCLE`, with the bulges on a polyline's segments read as the arcs
//! they are -- and `3DFACE`, which is how a 3D model arrives. Each layer becomes a group tagged
//! with the layer's name, which is SketchUp's "Import Layers as Groups" and the only sensible
//! answer here, since a tag in WoodSketch goes on a group rather than on raw geometry.
//!
//! The linework is drawn through [`Model::add_line`] and its neighbours rather than pushed
//! straight in, which is what makes an imported plan usable instead of merely visible: a closed
//! outline arrives as a face that can be pushed into a part, and a line crossing another splits
//! it, exactly as if it had been drawn with the Line tool.
//!
//! **Units come from the file where it says and from the app where it doesn't**, the same rule as
//! [`crate::obj`] and for the same reason. `$INSUNITS` in the header names them, and a drawing
//! written without it (or marked unitless, which plenty are) is read in whatever the app is
//! showing. Unlike OBJ there is no guessing about which way is up: DXF is Z up as WoodSketch is,
//! so a plan arrives lying on the ground where it belongs.
//!
//! **DWG is deliberately not here.** It is the same request and a different job: the format is
//! undocumented, and every open reader of it (GNU LibreDWG, libdxfrw) is GPL, which WoodSketch
//! cannot link against while it ships under MIT or Apache-2.0 -- see `docs/BACKLOG.md`. Every CAD
//! program writes DXF, so the way in for a DWG is to save it as one.

use std::collections::BTreeMap;

use glam::DVec3;

use crate::curves::{self, ARC_SEGMENTS, CIRCLE_SEGMENTS};
use crate::export::ExportUnits;
use crate::{Container, Definition, DefinitionKind, EPS, Instance, Model, Scene};

/// A DXF file read into a scene: a group per layer, at the top level.
#[derive(Debug)]
pub struct Imported {
    pub scene: Scene,
    /// The entity types in the file that nothing here reads, counted by name. Said out loud
    /// rather than dropped in silence: somebody whose plan came in missing its dimensions should
    /// be told that, not left to notice.
    pub skipped: BTreeMap<String, usize>,
}

/// One DXF group code and its value, as the file writes them: the code on its own line, the value
/// on the next.
type Pair = (i32, String);

/// Read `dxf` as a drawing. `name` is used for geometry on no named layer.
pub fn read(dxf: &str, name: &str, units: ExportUnits) -> Imported {
    let pairs = pairs(dxf);
    // Inches per unit of the file. `ExportUnits::scale` is the other direction (inches out to
    // millimeters), so the app's own answer is its reciprocal.
    let per_unit = header_units(&pairs).unwrap_or(1.0 / units.scale());
    let mut scene = Scene::default();
    let mut layers: Vec<Layer> = Vec::new();
    let mut skipped: BTreeMap<String, usize> = BTreeMap::new();
    for (kind, body) in entities(&pairs) {
        let on = layer_of(&body);
        let at = match layers.iter().position(|l| l.name == on) {
            Some(at) => at,
            None => {
                layers.push(Layer { name: on, model: Model::default() });
                layers.len() - 1
            }
        };
        if !layers[at].entity(&kind, &body, per_unit) {
            *skipped.entry(kind).or_default() += 1;
        }
    }
    for layer in layers {
        if layer.model.edges().next().is_none() && layer.model.faces().next().is_none() {
            continue;
        }
        // A tag per layer, so the drawing comes apart the way it was drawn. Geometry on DXF's own
        // default layer ("0") is the file's unsorted remainder rather than a layer anybody named,
        // so it goes in under the file's name and carries no tag.
        let named = !layer.name.is_empty() && layer.name != "0";
        let tag = named.then(|| scene.add_tag(layer.name.clone()));
        let definition = scene.add_definition(Definition {
            name: if named { layer.name.clone() } else { name.to_owned() },
            kind: DefinitionKind::Group,
            container: container(layer.model),
            part: Default::default(),
            template: None,
            parametric: None,
            hardware: None,
            image: None,
            moves: false,
        });
        scene.root.add_instance(Instance { definition, transform: glam::DAffine3::IDENTITY, tag, material: None, hidden: false, locked: false });
    }
    Imported { scene, skipped }
}

/// The file as group code and value pairs. A code that isn't a number ends the reading: the rest
/// of such a file cannot be trusted to line up, and half a drawing read confidently is worse than
/// a short one.
fn pairs(dxf: &str) -> Vec<Pair> {
    let mut lines = dxf.lines();
    let mut pairs = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        let Ok(code) = code.trim().parse::<i32>() else { break };
        pairs.push((code, value.trim().to_owned()));
    }
    pairs
}

/// Inches per file unit, where `$INSUNITS` says. `None` where the header doesn't say or says
/// unitless, which is both an answer plenty of programs give and the reason the app's own units
/// are the fall-back rather than a guess at millimeters.
fn header_units(pairs: &[Pair]) -> Option<f64> {
    let at = pairs.iter().position(|(code, value)| *code == 9 && value == "$INSUNITS")?;
    let said: i32 = pairs[at + 1..].iter().find(|(code, _)| *code == 70)?.1.parse().ok()?;
    match said {
        1 => Some(1.0),
        2 => Some(12.0),
        3 => Some(63_360.0),
        4 => Some(1.0 / 25.4),
        5 => Some(1.0 / 2.54),
        6 => Some(1_000.0 / 25.4),
        7 => Some(1_000_000.0 / 25.4),
        // 0 is "unitless", and 8 and up are the small ones nobody draws furniture in.
        _ => None,
    }
}

/// Every entity in the ENTITIES section, as its type and the pairs under it.
fn entities(pairs: &[Pair]) -> Vec<(String, Vec<Pair>)> {
    let mut found = Vec::new();
    let mut inside = false;
    let mut current: Option<(String, Vec<Pair>)> = None;
    let mut at = 0;
    while at < pairs.len() {
        let (code, value) = (&pairs[at].0, pairs[at].1.as_str());
        if *code == 0 {
            // A new entity, or the end of them: either way the one being gathered is finished.
            if let Some(entity) = current.take() {
                found.push(entity);
            }
            match value {
                "SECTION" => inside = pairs.get(at + 1).is_some_and(|(code, name)| *code == 2 && name == "ENTITIES"),
                "ENDSEC" | "EOF" => inside = false,
                // A polyline's vertices are entities in their own right, gathered into it below.
                _ if inside => current = Some((value.to_owned(), Vec::new())),
                _ => {}
            }
        } else if let Some((_, body)) = &mut current {
            body.push(pairs[at].clone());
        }
        at += 1;
    }
    if let Some(entity) = current {
        found.push(entity);
    }
    gather_polylines(found)
}

/// Fold each `VERTEX` into the `POLYLINE` it belongs to, so the old-style polyline is one entity
/// like the lightweight one. `SEQEND` closes the run and is not itself anything.
fn gather_polylines(found: Vec<(String, Vec<Pair>)>) -> Vec<(String, Vec<Pair>)> {
    let mut out: Vec<(String, Vec<Pair>)> = Vec::new();
    let mut open = false;
    for (kind, body) in found {
        match kind.as_str() {
            "POLYLINE" => {
                open = true;
                out.push((kind, body));
            }
            "VERTEX" if open => {
                if let Some((_, into)) = out.last_mut() {
                    // Marked so the reader can tell one vertex's numbers from the next's.
                    into.push((-1, String::new()));
                    into.extend(body);
                }
            }
            "SEQEND" if open => open = false,
            _ => {
                open = false;
                out.push((kind, body));
            }
        }
    }
    out
}

/// The layer an entity is on (code 8), empty where it doesn't say.
fn layer_of(body: &[Pair]) -> String {
    body.iter().find(|(code, _)| *code == 8).map_or_else(String::new, |(_, name)| name.clone())
}

/// The first value of `code`, as a number.
fn number(body: &[Pair], code: i32) -> Option<f64> {
    body.iter().find(|(at, _)| *at == code)?.1.parse().ok()
}

/// A point from the `n`th group of coordinate codes (10/20/30 is the first, 11/21/31 the second).
fn point(body: &[Pair], n: i32) -> Option<DVec3> {
    let x = number(body, 10 + n)?;
    let y = number(body, 20 + n)?;
    Some(DVec3::new(x, y, number(body, 30 + n).unwrap_or(0.0)))
}

/// Which way an entity's own plane faces (codes 210/220/230), +Z where it doesn't say, which is
/// every plan drawn the usual way up.
fn facing(body: &[Pair]) -> DVec3 {
    let normal = DVec3::new(number(body, 210).unwrap_or(0.0), number(body, 220).unwrap_or(0.0), number(body, 230).unwrap_or(1.0));
    if normal.length() > EPS { normal.normalize() } else { DVec3::Z }
}

/// A container holding `model` and nothing else. `Container`'s own fields are private, so this
/// is the way in, as [`crate::obj`] does it.
fn container(model: Model) -> Container {
    let mut container = Container::default();
    container.model = model;
    container
}

/// One layer's geometry as it is read.
struct Layer {
    name: String,
    model: Model,
}

impl Layer {
    /// Read one entity into this layer. False where nothing here knows the type, so the caller
    /// can count it and the window can say what was left behind.
    fn entity(&mut self, kind: &str, body: &[Pair], per_unit: f64) -> bool {
        match kind {
            "LINE" => {
                if let (Some(a), Some(b)) = (point(body, 0), point(body, 1)) {
                    self.line(a * per_unit, b * per_unit);
                }
                true
            }
            "CIRCLE" => {
                if let (Some(center), Some(radius)) = (point(body, 0), number(body, 40)) {
                    self.model.draw_circle(center * per_unit, facing(body), radius * per_unit, CIRCLE_SEGMENTS);
                }
                true
            }
            "ARC" => {
                self.arc(body, per_unit);
                true
            }
            "LWPOLYLINE" => {
                self.lwpolyline(body, per_unit);
                true
            }
            "POLYLINE" => {
                self.polyline(body, per_unit);
                true
            }
            "3DFACE" => {
                self.face(body, per_unit);
                true
            }
            _ => false,
        }
    }

    fn line(&mut self, a: DVec3, b: DVec3) {
        if (b - a).length() > EPS {
            self.model.add_line(a, b);
        }
    }

    /// An arc, written as its center, radius and the angles it runs between, counter-clockwise
    /// looking down its own plane's normal.
    fn arc(&mut self, body: &[Pair], per_unit: f64) {
        let (Some(center), Some(radius)) = (point(body, 0), number(body, 40)) else { return };
        let (from, to) = (number(body, 50).unwrap_or(0.0), number(body, 51).unwrap_or(0.0));
        if radius <= EPS {
            return;
        }
        let normal = facing(body);
        let (across, up) = curves::plane_axes(normal);
        let at = |degrees: f64| {
            let turn = degrees.to_radians();
            center * per_unit + (across * turn.cos() + up * turn.sin()) * radius * per_unit
        };
        // DXF writes the end angle as the one you reach going counter-clockwise, so an arc
        // through zero has an end smaller than its start and sweeps the long way round to it.
        let sweep = {
            let span = (to - from).rem_euclid(360.0);
            if span <= EPS { 360.0 } else { span }
        };
        let points = curves::sweep_points(center * per_unit, at(from), normal, sweep.to_radians(), ARC_SEGMENTS);
        self.model.draw_polyline(&points, normal);
    }

    /// The lightweight polyline: its vertices in one run of 10/20 pairs, each with an optional
    /// bulge (42) saying the segment after it is an arc.
    fn lwpolyline(&mut self, body: &[Pair], per_unit: f64) {
        let z = number(body, 38).unwrap_or(0.0);
        let mut points = Vec::new();
        let mut bulges = Vec::new();
        let mut bulge = 0.0;
        for (code, value) in body {
            match code {
                10 => {
                    if !points.is_empty() {
                        bulges.push(std::mem::take(&mut bulge));
                    }
                    points.push(DVec3::new(value.parse().unwrap_or(0.0), 0.0, z));
                }
                20 => {
                    if let (Some(last), Ok(y)) = (points.last_mut(), value.parse()) {
                        last.y = y;
                    }
                }
                42 => bulge = value.parse().unwrap_or(0.0),
                _ => {}
            }
        }
        bulges.push(bulge);
        let closed = number(body, 70).unwrap_or(0.0) as i32 & 1 == 1;
        self.run(&points, &bulges, closed, facing(body), per_unit);
    }

    /// The old-style polyline, whose vertices arrived as entities of their own and were gathered
    /// into it by [`gather_polylines`], each marked with a -1 pair.
    fn polyline(&mut self, body: &[Pair], per_unit: f64) {
        let closed = number(body, 70).unwrap_or(0.0) as i32 & 1 == 1;
        let mut points = Vec::new();
        let mut bulges = Vec::new();
        for vertex in body.split(|(code, _)| *code == -1).skip(1) {
            if let Some(p) = point(vertex, 0) {
                points.push(p);
                bulges.push(number(vertex, 42).unwrap_or(0.0));
            }
        }
        self.run(&points, &bulges, closed, facing(body), per_unit);
    }

    /// Draw a polyline's points, turning each bulged segment into the arc it stands for. A closed
    /// one comes back round, so an outline arrives as something that can be pushed into a part.
    fn run(&mut self, points: &[DVec3], bulges: &[f64], closed: bool, normal: DVec3, per_unit: f64) {
        if points.len() < 2 {
            return;
        }
        let points: Vec<DVec3> = points.iter().map(|p| *p * per_unit).collect();
        let mut drawn: Vec<DVec3> = Vec::new();
        let last = if closed { points.len() } else { points.len() - 1 };
        for i in 0..last {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            let bulge = bulges.get(i).copied().unwrap_or(0.0);
            if bulge.abs() > EPS && (b - a).length() > EPS {
                // DXF's bulge is the tangent of a quarter of the arc's angle, which over a half
                // chord is exactly the height of the bulge that `arc_points` asks for.
                let sagitta = bulge.abs() * (b - a).length() * 0.5;
                let side = normal.cross(b - a) * if bulge < 0.0 { -1.0 } else { 1.0 };
                let arc = curves::arc_points(a, b, normal, sagitta, side, ARC_SEGMENTS);
                drawn.pop();
                drawn.extend(arc);
            } else {
                if drawn.is_empty() {
                    drawn.push(a);
                }
                drawn.push(b);
            }
        }
        if closed {
            // The loop above came back round to where it started, and `draw_polygon` closes the
            // outline itself and refuses one whose points aren't distinct -- so the point it
            // came back to has to go, or the whole outline is dropped and nothing is drawn.
            while drawn.len() > 1 && drawn[0].distance(drawn[drawn.len() - 1]) <= EPS {
                drawn.pop();
            }
            self.model.draw_polygon(&drawn, normal);
        } else {
            self.model.draw_polyline(&drawn, normal);
        }
    }

    /// A 3D face: three or four corners, the fourth repeated where it is a triangle.
    fn face(&mut self, body: &[Pair], per_unit: f64) {
        let mut corners: Vec<DVec3> = (0..4).filter_map(|n| point(body, n)).map(|p| p * per_unit).collect();
        corners.dedup();
        while corners.len() > 1 && corners.first() == corners.last() {
            corners.pop();
        }
        if corners.len() >= 3 {
            let normal = crate::model::newell_normal(&corners);
            if normal.length() > EPS {
                self.model.draw_polygon(&corners, normal.normalize());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A DXF written by hand, as a plan arrives: the header, then the entities, nothing else. A
    /// real file carries tables and a blocks section too, which the reader walks past.
    fn file(entities: &str) -> String {
        format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n")
    }

    fn inches(entities: &str) -> Imported {
        read(&file(entities), "plan", ExportUnits::Inches)
    }

    /// Only one group is made, so these read the whole drawing's geometry.
    fn only(imported: &Imported) -> &Model {
        let (_, instance) = imported.scene.root.instances().next().expect("a group");
        &imported.scene.definition(instance.definition).expect("its definition").container.model
    }

    /// The straight lines a plan is mostly made of, and the two round things.
    #[test]
    fn the_entities_a_plan_is_drawn_with() {
        let plan = inches(
            "0\nLINE\n8\nWALLS\n10\n0.0\n20\n0.0\n30\n0.0\n11\n10.0\n21\n0.0\n31\n0.0\n\
             0\nCIRCLE\n8\nWALLS\n10\n5.0\n20\n5.0\n40\n2.0\n\
             0\nARC\n8\nWALLS\n10\n0.0\n20\n0.0\n40\n4.0\n50\n0.0\n51\n90.0\n",
        );
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        let model = only(&plan);
        // The line itself, the circle as its segments, and a quarter of an arc as its own.
        assert!(model.edges().count() >= 1 + CIRCLE_SEGMENTS as usize + ARC_SEGMENTS as usize, "{}", model.edges().count());
        // The circle closed, so it is a face somebody can push into a part.
        assert!(model.faces().next().is_some(), "a closed circle makes a face");
        // The arc runs a quarter turn of a 4" radius, so it reaches (0,4) from (4,0).
        let points: Vec<DVec3> = model.vertices().map(|(_, p)| p).collect();
        assert!(points.iter().any(|p| (*p - DVec3::new(0.0, 4.0, 0.0)).length() < 1e-9), "the arc ends where its end angle says");
    }

    /// The whole point of reading the linework through the Line tool's own machinery: a closed
    /// outline arrives as a face, which is what makes an imported plan something to build from
    /// rather than a picture to trace over.
    #[test]
    fn a_closed_outline_arrives_as_a_face_to_push() {
        let plan = inches("0\nLWPOLYLINE\n8\nSLAB\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n12.0\n20\n0.0\n10\n12.0\n20\n8.0\n10\n0.0\n20\n8.0\n");
        let model = only(&plan);
        let face = model.faces().next().expect("the outline closed into a face");
        assert_eq!(model.face(face.0).expect("it").outer.len(), 4, "four corners, not a fan of triangles");
        let (lo, hi) = model.bounds().expect("it has a size");
        assert!((hi - lo - DVec3::new(12.0, 8.0, 0.0)).length() < 1e-9, "{lo:?} {hi:?}");
    }

    /// The old-style polyline, whose vertices are separate entities. This is the shape WoodSketch
    /// writes itself, so it is also the one most likely to arrive from a shop.
    #[test]
    fn an_old_style_polyline_gathers_its_own_vertices() {
        let plan = inches(
            "0\nPOLYLINE\n8\nOUTLINE\n70\n1\n\
             0\nVERTEX\n8\nOUTLINE\n10\n0.0\n20\n0.0\n\
             0\nVERTEX\n8\nOUTLINE\n10\n6.0\n20\n0.0\n\
             0\nVERTEX\n8\nOUTLINE\n10\n6.0\n20\n6.0\n\
             0\nVERTEX\n8\nOUTLINE\n10\n0.0\n20\n6.0\n\
             0\nSEQEND\n8\nOUTLINE\n",
        );
        assert!(plan.skipped.is_empty(), "a VERTEX is part of its polyline, not an unknown entity: {:?}", plan.skipped);
        let model = only(&plan);
        assert!(model.faces().next().is_some(), "closed, so it makes a face");
        let (lo, hi) = model.bounds().expect("a size");
        assert!((hi - lo - DVec3::new(6.0, 6.0, 0.0)).length() < 1e-9, "{lo:?} {hi:?}");
    }

    /// A bulge says the segment after it is an arc, as the tangent of a quarter of its angle. A
    /// bulge of 1 is a half circle, which is the one worth checking because it is the only value
    /// whose answer can be worked out by hand.
    #[test]
    fn a_bulged_segment_is_the_arc_it_stands_for() {
        let plan = inches("0\nLWPOLYLINE\n8\nEDGE\n90\n2\n10\n0.0\n20\n0.0\n42\n1.0\n10\n10.0\n20\n0.0\n");
        let model = only(&plan);
        let (lo, hi) = model.bounds().expect("a size");
        // A half circle on a 10" chord reaches 5" out, and no further.
        assert!((hi.x - lo.x - 10.0).abs() < 1e-9, "the chord is still 10 wide: {lo:?} {hi:?}");
        assert!((hi.y - lo.y - 5.0).abs() < 0.05, "and it bulges a radius out: {lo:?} {hi:?}");
        // A straight segment is still straight, so the bulge is read and not assumed.
        let straight = inches("0\nLWPOLYLINE\n8\nEDGE\n90\n2\n10\n0.0\n20\n0.0\n10\n10.0\n20\n0.0\n");
        let (lo, hi) = only(&straight).bounds().expect("a size");
        assert!((hi.y - lo.y).abs() < 1e-9, "no bulge, no arc: {lo:?} {hi:?}");
    }

    /// Units are the file's where it says and the app's where it doesn't, which is the same rule
    /// as OBJ and for the same reason: a number with no unit beside it is not a length.
    #[test]
    fn units_come_from_the_file_where_it_says_and_the_app_where_it_doesnt() {
        let line = "0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n25.4\n21\n0.0\n";
        let said = |insunits: &str| {
            let text = format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{insunits}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{line}0\nENDSEC\n0\nEOF\n");
            let imported = read(&text, "plan", ExportUnits::Inches);
            let (lo, hi) = only(&imported).bounds().expect("a size");
            hi.x - lo.x
        };
        assert!((said("4") - 1.0).abs() < 1e-9, "25.4 millimeters is an inch");
        assert!((said("1") - 25.4).abs() < 1e-9, "25.4 inches is 25.4 inches");
        assert!((said("2") - 25.4 * 12.0).abs() < 1e-6, "and 25.4 feet is longer still");
        // Unitless, which plenty of programs write, falls back to what the app is showing.
        assert!((said("0") - 25.4).abs() < 1e-9, "unitless is read in the app's own units");
        let (lo, hi) = only(&read(&file(line), "plan", ExportUnits::Millimeters)).bounds().expect("a size");
        assert!((hi.x - lo.x - 1.0).abs() < 1e-9, "no header at all, and the app is in millimeters");
    }

    /// A layer becomes a group with a tag of its own, so the plan comes apart the way it was
    /// drawn. DXF's default layer is the unsorted remainder rather than a layer anybody named.
    #[test]
    fn every_layer_becomes_a_group_with_its_own_tag() {
        let plan = inches(
            "0\nLINE\n8\nWALLS\n10\n0.0\n20\n0.0\n11\n10.0\n21\n0.0\n\
             0\nLINE\n8\nDOORS\n10\n0.0\n20\n5.0\n11\n3.0\n21\n5.0\n\
             0\nLINE\n8\n0\n10\n0.0\n20\n9.0\n11\n1.0\n21\n9.0\n",
        );
        let named: Vec<(String, Option<String>)> = plan
            .scene
            .root
            .instances()
            .map(|(_, i)| {
                let name = plan.scene.definition(i.definition).expect("it").name.clone();
                (name, i.tag.and_then(|t| plan.scene.tag(t)).map(|t| t.name.clone()))
            })
            .collect();
        assert!(named.contains(&("WALLS".to_owned(), Some("WALLS".to_owned()))), "{named:?}");
        assert!(named.contains(&("DOORS".to_owned(), Some("DOORS".to_owned()))), "{named:?}");
        assert!(named.contains(&("plan".to_owned(), None)), "layer 0 takes the file's name and no tag: {named:?}");
    }

    /// What the reader has no answer for is counted and said, not dropped. Somebody whose plan
    /// came in without its dimensions should be told that rather than left to notice.
    #[test]
    fn an_entity_nothing_reads_is_counted_rather_than_dropped() {
        let plan = inches(
            "0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n1.0\n21\n0.0\n\
             0\nDIMENSION\n8\nDIMS\n10\n0.0\n20\n0.0\n\
             0\nDIMENSION\n8\nDIMS\n10\n1.0\n20\n0.0\n\
             0\nMTEXT\n8\nNOTES\n10\n0.0\n20\n0.0\n",
        );
        assert_eq!(plan.skipped.get("DIMENSION"), Some(&2));
        assert_eq!(plan.skipped.get("MTEXT"), Some(&1));
        assert_eq!(plan.skipped.get("LINE"), None, "what it does read is not counted as missed");
    }

    /// A 3D model arrives as 3DFACE, three or four corners at a time, the fourth repeated where
    /// it is a triangle.
    #[test]
    fn a_3d_model_arrives_as_its_faces() {
        let plan = inches(
            "0\n3DFACE\n8\nSHELL\n10\n0.0\n20\n0.0\n30\n0.0\n11\n4.0\n21\n0.0\n31\n0.0\n12\n4.0\n22\n3.0\n32\n0.0\n13\n0.0\n23\n3.0\n33\n0.0\n\
             0\n3DFACE\n8\nSHELL\n10\n0.0\n20\n0.0\n30\n0.0\n11\n4.0\n21\n0.0\n31\n0.0\n12\n4.0\n22\n3.0\n32\n0.0\n13\n4.0\n23\n3.0\n33\n0.0\n",
        );
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        let model = only(&plan);
        assert!(model.faces().next().is_some(), "the quad is a face");
        let (lo, hi) = model.bounds().expect("a size");
        assert!((hi - lo - DVec3::new(4.0, 3.0, 0.0)).length() < 1e-9, "{lo:?} {hi:?}");
    }

    /// WoodSketch writes DXF already, so the strongest thing to check is that it can read its
    /// own: a cut part written out and read back has to come back the size it went out, on the
    /// layers it was written on. Reader and writer are the two halves of one format, and this is
    /// the test that holds them to the same reading of it.
    #[test]
    fn what_woodsketch_writes_it_reads_back() {
        let doc = crate::recipe::build(
            &crate::recipe::parse(
                r#"{ "materials": [{ "id": "ply", "library": "Plywood" }],
                "parts": [{ "name": "Side", "material": "ply", "size": [30, 12, 0.75], "at": [0, 0, 0], "length": "x", "width": "y" }] }"#,
            )
            .unwrap(),
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let parts = crate::flat::flat_parts(doc.scene());
        let written = crate::flat::to_dxf(&parts, ExportUnits::Inches);
        let back = read(&written, "Side", ExportUnits::Inches);

        // The outline came back, on the layer it was written on and tagged with it.
        let groups: Vec<String> = back.scene.root.instances().map(|(_, i)| back.scene.definition(i.definition).expect("it").name.clone()).collect();
        assert!(groups.iter().any(|g| g == "OUTLINE"), "{groups:?}");

        let outline = back
            .scene
            .root
            .instances()
            .find(|(_, i)| back.scene.definition(i.definition).expect("it").name == "OUTLINE")
            .map(|(_, i)| &back.scene.definition(i.definition).expect("it").container.model)
            .expect("the outline layer");
        let (lo, hi) = outline.bounds().expect("a size");
        // 30 by 12, as it was cut, however the writer laid it out on the sheet.
        assert!((hi.x - lo.x - 30.0).abs() < 1e-6 && (hi.y - lo.y - 12.0).abs() < 1e-6, "{lo:?} {hi:?}");
        assert!(outline.faces().next().is_some(), "a closed outline, so it reads back as a face");

        // The part's label is text rather than geometry, and is reported rather than dropped.
        assert_eq!(back.skipped.get("TEXT").copied().unwrap_or(0), parts.len(), "one label a part, all said");
    }

    /// Nothing worth reading, and nothing invented: an empty file, a file that is not one at all,
    /// and a file whose pairs stop lining up part way through.
    #[test]
    fn a_file_with_nothing_in_it_makes_nothing() {
        for text in ["", "not a dxf at all", "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n"] {
            let imported = read(text, "plan", ExportUnits::Inches);
            assert_eq!(imported.scene.root.instances().count(), 0, "{text:?}");
        }
        // Half a file: what was read before the pairs stopped lining up is kept, and the rest is
        // not guessed at.
        let cut = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n5.0\n21\n0.0\n0\nLINE\n8\n0\n10\nnot-a-code";
        let imported = read(cut, "plan", ExportUnits::Inches);
        assert_eq!(imported.scene.root.instances().count(), 1, "the line that did read is kept");
    }
}
