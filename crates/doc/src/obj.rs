//! Reading OBJ files, which most 3D programs export, with the colors from their MTL file.
//!
//! What's read: vertices, faces (any number of corners; one that isn't flat comes in as
//! triangles), objects and groups (`o`, `g`), each a WoodSketch group, and materials (`usemtl`)
//! with their diffuse color (`Kd`) from the MTL file, matched to the library by name. Not read:
//! texture coordinates, normals, smoothing groups, lines, points and curves.
//!
//! OBJ says nothing about units or about which way is up, so both are read from the file where
//! it says and guessed by convention where it doesn't. A file WoodSketch exported names its units
//! in the first line and is written Z up; anything else is read in the units asked for and turned
//! from Y up, which is what Blender and SketchUp write and what a model found on the internet
//! almost always is. Corners at the same place are one vertex, and the edge between two faces on
//! one plane with the same material (a rectangle exported as two triangles) is hidden.

use std::collections::HashMap;

use glam::{DAffine3, DVec3};

use crate::export::ExportUnits;
use crate::model::newell_normal;
use crate::{Container, Definition, DefinitionKind, EPS, EdgeId, Face, Instance, MaterialId, Model, Scene, VertexId};

/// An OBJ file read into a scene: a group per object, at the top level.
#[derive(Debug)]
pub struct Imported {
    pub scene: Scene,
    /// Faces left out: fewer than three different corners, no area, or a corner the file doesn't have.
    pub skipped_faces: usize,
}

/// The MTL file `obj` names for its materials (`mtllib`), if any.
pub fn material_library(obj: &str) -> Option<&str> {
    obj.lines().find_map(|l| statement(l, "mtllib")).filter(|name| !name.is_empty())
}

/// Read an OBJ file's text. `mtl` is the MTL file it names, if it was found; `name` names the
/// group holding faces that come before any `o` or `g`; `units` are what its numbers are in,
/// unless the file says (WoodSketch's own export does).
pub fn read(obj: &str, mtl: Option<&str>, name: &str, units: ExportUnits) -> Imported {
    // Our own export says what it wrote in the first line, which answers both questions: those
    // units, and Z up. A file from anywhere else is turned (see [`standing`]).
    let ours = said_units(obj);
    let scale = ours.unwrap_or(units).scale();
    let colors = mtl.map(colors).unwrap_or_default();
    let mut scene = Scene::default();
    let mut materials: HashMap<&str, MaterialId> = HashMap::new();
    let mut points: Vec<Option<DVec3>> = Vec::new();
    let mut groups: Vec<Builder> = Vec::new();
    let mut current = None;
    let mut material = None;
    let mut skipped_faces = 0;
    for line in obj.lines() {
        if let Some(xyz) = statement(line, "v") {
            let xyz: Vec<f64> = xyz.split_whitespace().take(3).map_while(|w| w.parse().ok()).collect();
            // Kept even when unreadable, so the vertices after it keep their numbers.
            points.push((xyz.len() == 3).then(|| standing(DVec3::new(xyz[0], xyz[1], xyz[2]), ours.is_some()) / scale));
        } else if let Some(group) = statement(line, "o").or_else(|| statement(line, "g")) {
            let group = if group.is_empty() { name } else { group };
            current = Some(groups.iter().position(|g| g.name == group).unwrap_or_else(|| {
                groups.push(Builder::new(group));
                groups.len() - 1
            }));
        } else if let Some(used) = statement(line, "usemtl") {
            // WoodSketch writes "Default" for faces that weren't painted.
            material = (!used.is_empty() && used != "Default").then(|| {
                *materials.entry(used).or_insert_with(|| {
                    let color = colors.get(used).copied().unwrap_or([250, 250, 246]);
                    scene.add_material(crate::skp::material_for(used, color))
                })
            });
        } else if let Some(corners) = statement(line, "f") {
            let corners: Option<Vec<DVec3>> = corners.split_whitespace().map(|c| corner(c, &points)).collect();
            let at = *current.get_or_insert_with(|| {
                groups.push(Builder::new(name));
                groups.len() - 1
            });
            if !corners.is_some_and(|c| groups[at].face(&c, material)) {
                skipped_faces += 1;
            }
        }
    }
    for group in groups {
        if group.model.faces().next().is_none() {
            continue;
        }
        let definition = scene.add_definition(Definition {
            name: group.name.clone(),
            kind: DefinitionKind::Group,
            container: group.finish(),
            part: Default::default(),
            template: None,
            parametric: None,
            hardware: None,
            image: None,
            moves: false,
        });
        scene.root.add_instance(Instance { definition, transform: DAffine3::IDENTITY, tag: None, material: None, hidden: false, locked: false });
    }
    Imported { scene, skipped_faces }
}

/// What follows `keyword` on `line`, if the line is that statement.
fn statement<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = line.trim_start().strip_prefix(keyword)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// A corner the way WoodSketch holds one, with Z up.
///
/// OBJ itself has no opinion about which way is up, and the programs that write it put Y there:
/// Blender and SketchUp both export that way, so a cabinet from either arrived lying on its back
/// until somebody stood it up by hand. WoodSketch writes Z up and says so in the first line, which
/// is what `ours` has already found; everything else is turned a quarter turn about X. That turn
/// keeps the handedness, so every face keeps the way it was wound and nothing ends up inside out.
fn standing(p: DVec3, ours: bool) -> DVec3 {
    if ours { p } else { DVec3::new(p.x, -p.z, p.y) }
}

/// The units named by WoodSketch's export in its first line.
fn said_units(obj: &str) -> Option<ExportUnits> {
    let said = obj.lines().next()?.strip_prefix("# Exported from WoodSketch; units: ")?.trim();
    [ExportUnits::Inches, ExportUnits::Millimeters].into_iter().find(|u| u.name() == said)
}

/// One corner of a face (`7`, `7/2`, `7/2/5` or `7//5`): its vertex, counted from 1, or back from
/// the last one read when negative.
fn corner(word: &str, points: &[Option<DVec3>]) -> Option<DVec3> {
    let n: isize = word.split('/').next()?.parse().ok()?;
    let index = if n > 0 { n - 1 } else { points.len() as isize + n };
    *points.get(usize::try_from(index).ok()?)?
}

/// Each material's diffuse color in an MTL file.
fn colors(mtl: &str) -> HashMap<&str, [u8; 3]> {
    let mut out = HashMap::new();
    let mut current = None;
    for line in mtl.lines() {
        if let Some(name) = statement(line, "newmtl") {
            current = Some(name);
        } else if let (Some(rgb), Some(name)) = (statement(line, "Kd"), current) {
            let rgb: Vec<f64> = rgb.split_whitespace().take(3).map_while(|w| w.parse().ok()).collect();
            if let [r, g, b] = rgb[..] {
                out.insert(name, [r, g, b].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
            }
        }
    }
    out
}

/// A face beside an edge: its normal and material.
type Side = (DVec3, Option<MaterialId>);

/// One object's geometry as it's read.
struct Builder {
    name: String,
    model: Model,
    vertices: HashMap<[u64; 3], VertexId>,
    /// Each edge, with the normal and material of the faces on either side of it.
    edges: HashMap<(VertexId, VertexId), (EdgeId, Vec<Side>)>,
}

impl Builder {
    fn new(name: &str) -> Self {
        Self { name: name.to_owned(), model: Model::default(), vertices: HashMap::new(), edges: HashMap::new() }
    }

    fn vertex(&mut self, p: DVec3) -> VertexId {
        // Adding zero turns -0 into 0, which programs write for the same place.
        let p = p + DVec3::ZERO;
        *self.vertices.entry(p.to_array().map(f64::to_bits)).or_insert_with(|| self.model.push_vertex(p))
    }

    /// Add a face with `corners`, as triangles if they aren't flat. False if it has no area.
    fn face(&mut self, corners: &[DVec3], material: Option<MaterialId>) -> bool {
        let mut ids: Vec<VertexId> = corners.iter().map(|&p| self.vertex(p)).collect();
        ids.dedup();
        while ids.len() > 1 && ids.first() == ids.last() {
            ids.pop();
        }
        let points: Vec<DVec3> = ids.iter().map(|&v| self.model.vertex(v)).collect();
        let distinct = ids.iter().enumerate().all(|(i, v)| !ids[i + 1..].contains(v));
        let normal = newell_normal(&points);
        if ids.len() < 3 || !distinct || normal.length() <= EPS {
            return false;
        }
        let normal = normal.normalize();
        if points.iter().all(|p| (*p - points[0]).dot(normal).abs() <= EPS) {
            self.push(ids, normal, material);
            return true;
        }
        let bent = Face { outer: ids, holes: Vec::new(), normal, material };
        for mut triangle in self.model.triangulate(&bent) {
            // Wound around the face's own front, whichever way the triangulation turned it.
            if newell_normal(&triangle).dot(normal) < 0.0 {
                triangle.swap(1, 2);
            }
            let normal = newell_normal(&triangle);
            if normal.length() > EPS {
                let ids = triangle.map(|p| self.vertex(p)).to_vec();
                self.push(ids, normal.normalize(), material);
            }
        }
        true
    }

    fn push(&mut self, ids: Vec<VertexId>, normal: DVec3, material: Option<MaterialId>) {
        for (i, &a) in ids.iter().enumerate() {
            let b = ids[(i + 1) % ids.len()];
            let model = &mut self.model;
            let edge = self.edges.entry((a.min(b), a.max(b))).or_insert_with(|| (model.push_edge(a, b), Vec::new()));
            edge.1.push((normal, material));
        }
        self.model.push_face(ids, Vec::new(), normal, material);
    }

    /// The geometry, with the edges between faces on one plane hidden: the seams of a polygon the
    /// exporting program cut into triangles, not edges anyone drew.
    fn finish(mut self) -> Container {
        for (edge, sides) in self.edges.into_values() {
            if let [(n, a), (m, b)] = sides[..]
                && a == b
                && n.dot(m) >= 1.0 - 1e-6
            {
                self.model.set_edge_hidden(edge, true);
            }
        }
        let mut container = Container::default();
        container.model = self.model;
        container
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::to_obj;
    use crate::{Document, MaterialKind};

    /// What's drawn in each group: (visible edges, hidden edges, faces).
    fn counts(scene: &Scene) -> Vec<(String, usize, usize, usize)> {
        let mut out: Vec<_> = scene
            .definitions()
            .map(|(_, d)| {
                let model = &d.container.model;
                let hidden = model.edges().filter(|(_, e)| e.hidden).count();
                (d.name.clone(), model.edges().count() - hidden, hidden, model.faces().count())
            })
            .collect();
        out.sort();
        out
    }

    #[test]
    fn an_exported_drawing_reads_back_as_it_was() {
        // A 2x4 board as a group, painted, plus a loose square, as `export`'s tests draw it.
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let board = doc.push_pull(face, 10.0, true).unwrap().unwrap();
        let pine = doc.add_material(MaterialKind::DimensionalLumber);
        doc.paint(&[crate::Entity::Instance(board)], Some(pine));
        doc.edit(|m| m.add_rectangle(DVec3::new(20.0, 0.0, 0.0), DVec3::X, DVec3::Y, DVec3::Z));
        let painted = doc.scene().material(pine).unwrap().clone();

        // Written in millimeters, and read in the units the file says rather than the ones asked for.
        let (obj, mtl) = to_obj(doc.scene(), ExportUnits::Millimeters, "bench.mtl");
        assert_eq!(material_library(&obj), Some("bench.mtl"));
        let imported = read(&obj, Some(&mtl), "bench", ExportUnits::Inches);
        assert_eq!(imported.skipped_faces, 0);
        let scene = &imported.scene;
        let (lo, hi) = scene.bounds().unwrap();
        assert!(lo.abs_diff_eq(DVec3::ZERO, 1e-9) && hi.abs_diff_eq(DVec3::new(21.0, 3.5, 10.0), 1e-9), "{lo} {hi}");

        // The board's 12 edges and the square's 4 are drawn; each rectangle's diagonal is not.
        assert_eq!(counts(scene), [("Group#1".to_owned(), 12, 6, 12), ("Model".to_owned(), 4, 1, 2)]);
        // Its paint comes back, by name and color; the square, unpainted, stays unpainted.
        let (id, material) = scene.materials().next().unwrap();
        assert_eq!((scene.materials().count(), &material.name, material.color), (1, &painted.name, painted.color));
        for (_, d) in scene.definitions() {
            let painted = d.container.model.faces().all(|(_, f)| f.material == Some(id));
            assert_eq!(painted, d.name == "Group#1", "{}", d.name);
        }
    }

    #[test]
    fn another_programs_file_is_read_in_the_units_asked_for() {
        let obj = "\
# from elsewhere
mtllib parts.mtl
v 0 0 0
v 254 0 0
v 254 254 0
v 0 254 25.4
f 4/1/1 3/1/1 2/1/1 1/1/1
v 0 0 50.8
f -5 -4 -1
o Shelf
usemtl Walnut_Stain
f 1 2 3
f 1 1 2
f 1 2 9
";
        let mtl = "newmtl Walnut_Stain\nKd 0.4 0.2 0.1\n";
        let imported = read(obj, Some(mtl), "parts", ExportUnits::Millimeters);
        // The face repeating a corner and the one naming a ninth vertex of five are left out.
        assert_eq!(imported.skipped_faces, 2);
        let scene = &imported.scene;
        // Faces before any `o` take the file's name; the bent quad is two triangles, its
        // diagonal not hidden, since they aren't on one plane.
        assert_eq!(counts(scene), [("Shelf".to_owned(), 3, 0, 1), ("parts".to_owned(), 7, 0, 3)]);
        // Both halves of the quad still face the same way, which is what its corners wind: the
        // file is from elsewhere, so it is turned from Y up, and what faced -Z in it faces +Y
        // here. The point is that the two halves agree, not which way they point.
        let parts = scene.definitions().find(|(_, d)| d.name == "parts").unwrap().1;
        let halves: Vec<f64> = parts.container.model.faces().map(|(_, f)| f.normal.y).filter(|y| y.abs() > 0.5).collect();
        assert!(halves.len() == 2 && halves.iter().all(|&y| y > 0.0), "{halves:?}");
        // Turned, so what was 254mm up the file's Y is 10 inches up Z here.
        let (lo, hi) = scene.bounds().unwrap();
        assert!(lo.abs_diff_eq(DVec3::new(0.0, -2.0, 0.0), 1e-9) && hi.abs_diff_eq(DVec3::new(10.0, 0.0, 10.0), 1e-9), "{lo} {hi}");
        let (_, walnut) = scene.materials().next().unwrap();
        assert_eq!((walnut.name.as_str(), walnut.color, walnut.kind), ("Walnut_Stain", [102, 51, 26], MaterialKind::SolidWood));
    }

    /// A model from another program stands up, and ours is left exactly as it was written.
    ///
    /// A panel 1 wide and 2 tall, written Y up the way Blender and SketchUp export, used to come
    /// in 2 deep and nothing tall: flat on the floor, with nothing on screen to say so.
    #[test]
    fn a_model_from_another_program_comes_in_standing_up() {
        let panel = "o Panel\nv 0 0 0\nv 1 0 0\nv 1 2 0\nv 0 2 0\nf 1 2 3 4\n";
        let (lo, hi) = read(panel, None, "panel", ExportUnits::Inches).scene.bounds().unwrap();
        assert_eq!((hi.x - lo.x, hi.z - lo.z), (1.0, 2.0), "1 wide and 2 tall, as the file draws it");
        assert_eq!(hi.y - lo.y, 0.0, "and no depth: it is a panel, not a floor");

        // Ours says which way it was written, so it is read as it stands.
        let ours = format!("# Exported from WoodSketch; units: {}\n{panel}", ExportUnits::Inches.name());
        let (lo, hi) = read(&ours, None, "panel", ExportUnits::Inches).scene.bounds().unwrap();
        assert_eq!((hi.x - lo.x, hi.y - lo.y), (1.0, 2.0), "our own file is not turned");
        assert_eq!(hi.z - lo.z, 0.0);
    }

    #[test]
    fn minus_zero_is_the_same_corner_as_zero() {
        // A square as two triangles, its first corner written once as 0 and once as -0.
        let obj = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv -0 -0 0\nf 1 2 3\nf 5 3 4\n";
        let imported = read(obj, None, "square", ExportUnits::Inches);
        assert_eq!(counts(&imported.scene), [("square".to_owned(), 4, 1, 2)]);
    }
}
