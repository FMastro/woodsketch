//! A drawing read back as a project recipe ([`crate::recipe`]): what an agent edits to change a
//! drawing made by hand, opened from SketchUp, or built from a recipe before. Building the recipe
//! gives the same parts, joints and profiles back.
//!
//! Parts come back at their size before any joints (a shelf let into a dado is its own length;
//! the joint lengthens it again), placed by their lowest corner, with a turn about one axis when
//! they're at an angle (or several, at a compound angle); shaped parts as an outline, or their faces; copies of one component as copies; templates with their sizes; groups by
//! their members. Tags come with their folders and whether
//! they're hidden, so hidden things come back hidden. What a recipe can't say is listed in the notes.

use std::collections::{HashMap, HashSet};

use glam::{DAffine3, DMat3, DVec3};

use crate::cutplan::{Settings, Standard};
use crate::joinery::JointKind;
use crate::part::Cut;
use crate::profile::{Edges, Profile};
use crate::recipe::{
    CopySpec, GroupSpec, GuideSpec, JointSpec, Length, MaterialSpec, OutlinePoint, PartSpec, ProfileSpec, Recipe, Reference, Shape, ShapeFace, StockSpec,
    TagSpec, TemplateSpec, Turn, Turns,
};
use crate::{DefinitionId, DefinitionKind, Document, InstanceId, MaterialId, MaterialKind, Scene};

/// The drawing as a recipe, and notes on what it leaves out.
pub fn from_document(doc: &Document) -> (Recipe, Vec<String>) {
    let scene = doc.scene();
    let mut out = Reader {
        scene,
        recipe: Recipe::default(),
        notes: Vec::new(),
        materials: HashMap::new(),
        names: HashSet::new(),
        parts: Vec::new(),
        tags: HashMap::new(),
    };
    out.materials();
    out.tags();
    // Everything, hidden or not (its tags say so).
    let root: Vec<(InstanceId, DAffine3)> = scene.root.instances().map(|(id, i)| (id, i.transform)).collect();
    out.container(&scene.root, DAffine3::IDENTITY, &root);
    out.loose();
    out.guides();
    out.profiles();
    out.joints();
    share_repeated_parts(&mut out.recipe);
    // Once each (copies of one part say the same).
    let mut seen = HashSet::new();
    out.notes.retain(|n| seen.insert(n.clone()));
    (out.recipe, out.notes)
}

/// Make materials introduced by templates and components available to edit by name
/// or id, as they are after reopening. A build adds one material per explicit id first.
/// Keep those specs (and their expressions) exactly as written.
pub fn include_built_materials(recipe: &mut Recipe, built: &Document) {
    if recipe.templates.is_empty() && recipe.components.is_empty() {
        return;
    }
    let scale = if built.scene().units == Some(crate::units::Units::Millimeters) { 25.4 } else { 1.0 };
    let mut ids = recipe.materials.iter().map(|m| m.id.clone()).collect();
    for (_, material) in built.scene().materials().skip(recipe.materials.len()) {
        recipe.materials.push(material_spec(material, &mut ids, scale));
    }
}

/// Match a drawing's material to the library and keep its own stock sizes.
fn material_spec(m: &crate::Material, ids: &mut HashSet<String>, scale: f64) -> MaterialSpec {
    let base: String = m.name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let mut key = base.trim_matches('_').to_owned();
    if key.is_empty() {
        key = "material".into();
    }
    let mut n = 2;
    let first = key.clone();
    while !ids.insert(key.clone()) {
        key = format!("{first}_{n}");
        n += 1;
    }
    let library = crate::library::LIBRARY.iter().find(|p| p.name == m.name && p.kind == m.kind);
    let usual = library.map_or_else(|| Standard::for_kind(m.kind), |p| p.standard());
    let stock = StockSpec::between(&usual, &m.standard, scale);
    let kind = match m.kind {
        MaterialKind::SolidWood => "solid wood",
        MaterialKind::DimensionalLumber => "lumber",
        MaterialKind::SheetGood => "sheet",
        MaterialKind::Hardware => "hardware",
        MaterialKind::Other => "other",
    };
    match library {
        Some(preset) => MaterialSpec { id: key, library: Some(preset.name.to_owned()), stock, ..Default::default() },
        None => MaterialSpec { id: key, library: None, name: Some(m.name.clone()), kind: Some(kind.into()), color: Some(m.color), stock },
    }
}

/// Parts that are the same thing standing somewhere else are written once, with the rest as
/// copies of it.
///
/// A definition placed many times already comes out as one part and its copies. This is for the
/// other case: **separate definitions that hold identical geometry**, which is what a SketchUp
/// model is full of, since copying a group there copies the geometry with it. One imported
/// drawing of a back yard had 886 parts holding 358 distinct shapes -- one patio seat written
/// out four times at 2 MB each -- and two thirds of its 66 MB recipe was those repeats. They
/// cost on the way out, on the way back in, and in everything that has to carry the recipe
/// between.
///
/// Only parts identical in everything but their name and where they stand are merged, which is
/// decided by writing them out with those fields blanked and comparing the text: a field added
/// to `PartSpec` later is then part of the comparison without anybody remembering to add it.
/// Parts a joint or a profile names are left alone -- those change a part's shape, and the
/// point here is that the merged ones share one.
fn share_repeated_parts(recipe: &mut Recipe) {
    let mut spoken_for: HashSet<&str> = HashSet::new();
    for joint in &recipe.joints {
        spoken_for.insert(joint.part.as_str());
        spoken_for.insert(joint.into.as_str());
    }
    for profile in &recipe.profiles {
        spoken_for.insert(profile.part.as_str());
    }
    let shape_of = |part: &PartSpec| -> Option<String> {
        // Only parts that carry geometry of their own. A box is a couple of hundred bytes and
        // writing it twice costs nothing, while two boxes written as a part and its copy would
        // be one row in the Sizes panel instead of two -- a design read back for somebody to
        // edit has to keep its parts apart. All the weight is in imported meshes anyway.
        if part.shape.is_none() && part.outline.is_empty() {
            return None;
        }
        if spoken_for.contains(part.name.as_str()) || part.copies.iter().any(|c| spoken_for.contains(c.name.as_str())) {
            return None;
        }
        // Geometry and everything else about the part, including what it is called in the
        // drawing -- a name belongs to a definition and every instance of it shares one, so
        // two parts called different things can never become one part and its copy -- but not
        // which recipe item it is or where it stands.
        let mut bare = part.clone();
        bare.name = part.called.clone().unwrap_or_else(|| part.name.clone());
        bare.called = None;
        bare.at = [Length::Number(0.0), Length::Number(0.0), Length::Number(0.0)];
        bare.copies = Vec::new();
        serde_json::to_string(&bare).ok()
    };

    let mut keep: Vec<PartSpec> = Vec::new();
    let mut first: HashMap<String, usize> = HashMap::new();
    for part in std::mem::take(&mut recipe.parts) {
        let Some(shape) = shape_of(&part) else {
            keep.push(part);
            continue;
        };
        match first.get(&shape) {
            Some(&index) => {
                let tag = (part.tag != keep[index].tag).then(|| part.tag.clone().unwrap_or_default());
                let mut copies = part.copies;
                // Paint is part of what is compared above, so these two are painted alike and
                // the copy has nothing of its own to say.
                keep[index].copies.push(CopySpec { name: part.name, at: part.at, turn: 0.0, tag, material: None });
                keep[index].copies.append(&mut copies);
            }
            None => {
                first.insert(shape, keep.len());
                keep.push(part);
            }
        }
    }
    recipe.parts = keep;
}

/// A part written to the recipe: its definition, where it is in the world, and its name there.
struct Placed {
    definition: DefinitionId,
    world: DAffine3,
    name: String,
}

/// Joints made inside a template or parametric component come back with it. Only
/// count a joint when both parts belong to the same design. The round-trip check
/// verifies that rebuilding that design really does make the same joints.
pub(crate) fn built_in_joints(scene: &Scene) -> HashMap<usize, DefinitionId> {
    if scene.joints.is_empty() {
        return HashMap::new();
    }
    let mut owners = HashMap::new();
    for (id, def) in scene.definitions() {
        if def.template.is_none() && def.parametric.is_none() {
            continue;
        }
        let mut pending = vec![&def.container];
        while let Some(container) = pending.pop() {
            for (_, child) in container.instances() {
                if let std::collections::hash_map::Entry::Vacant(entry) = owners.entry(child.definition)
                    && let Some(inner) = scene.definition(child.definition)
                {
                    entry.insert(id);
                    pending.push(&inner.container);
                }
            }
        }
    }
    scene
        .joints
        .iter()
        .enumerate()
        .filter_map(|(i, joint)| {
            let owner = owners.get(&joint.cut)?;
            (owners.get(&joint.into) == Some(owner)).then_some((i, *owner))
        })
        .collect()
}

struct Reader<'a> {
    scene: &'a Scene,
    recipe: Recipe,
    notes: Vec<String>,
    materials: HashMap<MaterialId, String>,
    names: HashSet<String>,
    parts: Vec<Placed>,
    /// Each tag's name in the recipe (made unique: SketchUp allows the same name in two folders).
    tags: HashMap<crate::TagId, String>,
}

impl Reader<'_> {
    /// A name not used yet: `Side`, then `Side 2`...
    fn unique(&mut self, name: &str) -> String {
        let base = if name.trim().is_empty() { "Part" } else { name.trim() };
        let mut name = base.to_owned();
        let mut n = 2;
        while self.names.contains(&name) {
            name = format!("{base} {n}");
            n += 1;
        }
        self.names.insert(name.clone());
        name
    }

    /// Every material and the saw's kerf, in inches.
    fn materials(&mut self) {
        let mut ids = HashSet::new();
        for (id, m) in self.scene.materials() {
            let spec = material_spec(m, &mut ids, 1.0);
            self.materials.insert(id, spec.id.clone());
            self.recipe.materials.push(spec);
        }
        let kerf = self.scene.cut_settings.kerf;
        self.recipe.kerf = (kerf != Settings::default().kerf).then_some(Length::Number(kerf));
    }

    /// The instances in a container (at `world`): templates, parts and groups, with copies of one
    /// part as copies. Returns the names given, for the group around them.
    fn container(&mut self, container: &crate::Container, world: DAffine3, instances: &[(InstanceId, DAffine3)]) -> Vec<String> {
        let scene = self.scene;
        let mut names = Vec::new();
        // Parts already written here, by definition: later ones are their copies.
        let mut first: HashMap<DefinitionId, (usize, DAffine3)> = HashMap::new();
        for &(id, transform) in instances {
            let Some(instance) = container.instance(id) else { continue };
            let Some(def) = scene.definition(instance.definition) else { continue };
            let placed = world * transform;
            if let Some(made) = &def.template {
                let name = self.unique(&def.name);
                let json = serde_json::to_value(made.template).unwrap_or_default();
                let sizes = json.as_object().and_then(|o| o.values().next()).and_then(|v| v.as_object()).cloned().unwrap_or_default();
                let lo = corners(scene, instance.definition, placed).into_iter().reduce(DVec3::min).unwrap_or(DVec3::ZERO);
                self.recipe.templates.push(TemplateSpec {
                    kind: made.template.name().to_lowercase().replace(' ', "_"),
                    name: Some(name.clone()),
                    at: length3(lo),
                    wood: made.wood.and_then(|w| self.materials.get(&w).cloned()),
                    sizes,
                    tag: self.tag_name(instance.tag),
                });
                names.push(name);
                continue;
            }
            // A parametric component keeps the recipe it was built from, so that recipe is what
            // describes it: write it whole, and don't walk into its parts. Without this the
            // numbers were dropped on the way out, and an agent rebuilding from what it read got
            // plain geometry back with no warning (#9).
            if let Some(made) = &def.parametric {
                let name = self.unique(&def.name);
                let lo = corners(scene, instance.definition, placed).into_iter().reduce(DVec3::min).unwrap_or(DVec3::ZERO);
                self.recipe.components.push(crate::recipe::ComponentSpec { name: Some(name.clone()), at: length3(lo), recipe: made.recipe.clone() });
                names.push(name);
                continue;
            }
            if def.container.model.faces().next().is_none() {
                // A group of parts: its members, then the group.
                let inner: Vec<(InstanceId, DAffine3)> = def.container.instances().map(|(id, i)| (id, i.transform)).collect();
                let members = self.container(&def.container, placed, &inner);
                // Lines with no faces -- setting-out lines, the wireframe an imported model was
                // drawn over -- carried as the group's own `lines`. A part is a box, a shape or
                // an outline and none of those is a bare edge, so these used to be dropped here
                // without a word, which is the worst way to lose something: an imported drawing
                // came back 8 5/8" shallower and nothing said so, because the wireframe that
                // reached that deep was edges alone. A group may be nothing but these, and then
                // it is still a group and still named in the Outliner.
                let lines = bare_lines(&def.container.model, placed);
                if !members.is_empty() || !lines.is_empty() {
                    let name = self.unique(&def.name);
                    let called = (name != def.name).then(|| def.name.clone());
                    self.recipe.groups.push(GroupSpec {
                        name: name.clone(),
                        parts: members,
                        component: def.kind == DefinitionKind::Component,
                        material: instance.material.and_then(|m| self.materials.get(&m).cloned()),
                        called,
                        tag: self.tag_name(instance.tag),
                        moves: def.moves,
                        guides: marks_in(&def.container, placed),
                        lines,
                    });
                    names.push(name);
                }
                continue;
            }
            // Faces of its own and groups inside: its faces as a part, in a group with what's inside.
            if def.container.instances().next().is_some() {
                let inner: Vec<(InstanceId, DAffine3)> = def.container.instances().map(|(id, i)| (id, i.transform)).collect();
                let mut members = Vec::new();
                // The material is on this placement, which is the group below, not on the faces
                // that come out as a part.
                if let Some(part) = self.part(instance.definition, placed, None, None) {
                    members.push(part.name.clone());
                    self.parts.push(Placed { definition: instance.definition, world: placed, name: part.name.clone() });
                    self.recipe.parts.push(part);
                }
                members.extend(self.container(&def.container, placed, &inner));
                if !members.is_empty() {
                    let name = self.unique(&def.name);
                    let called = (name != def.name).then(|| def.name.clone());
                    self.recipe.groups.push(GroupSpec {
                        name: name.clone(),
                        parts: members,
                        component: def.kind == DefinitionKind::Component,
                        material: instance.material.and_then(|m| self.materials.get(&m).cloned()),
                        called,
                        tag: self.tag_name(instance.tag),
                        moves: def.moves,
                        // Its faces went out as a part just above, and the part carries the
                        // marks and the bare lines in this container. Writing them here as well
                        // would double them.
                        guides: Vec::new(),
                        lines: Vec::new(),
                    });
                    names.push(name);
                }
                continue;
            }
            // A copy of a part already written, turned about z: written as its copy.
            if let Some(&(index, original)) = first.get(&instance.definition)
                && let Some(turn) = z_turn(original.matrix3, placed.matrix3)
            {
                let name = self.unique(&def.name);
                let lo = base_corners(scene, instance.definition, placed).into_iter().reduce(DVec3::min).unwrap_or(DVec3::ZERO);
                // Its own tag, if not the part's (`""`: none, where the part has one).
                let own = self.tag_name(instance.tag);
                let tag = (own != self.recipe.parts[index].tag).then(|| own.unwrap_or_default());
                // And its own paint, if it isn't the part's: a copy is built from the part and
                // comes out painted the same, so an unpainted copy of a painted part has to say so.
                let coat = instance.material.and_then(|m| self.materials.get(&m).cloned());
                let material = (coat != self.recipe.parts[index].material).then(|| coat.unwrap_or_default());
                self.recipe.parts[index].copies.push(CopySpec { name: name.clone(), at: length3(lo), turn, tag, material });
                self.parts.push(Placed { definition: instance.definition, world: placed, name: name.clone() });
                names.push(name);
                continue;
            }
            // The part's own material, and nothing read off its faces: the faces are written as
            // the part's `paint` now, and taking the first face's colour for the part would turn
            // a painted face into a painted board -- which looks the same and isn't, and which is
            // what made an imported deck come back with its million painted faces bare.
            if let Some(part) = self.part(instance.definition, placed, instance.material, instance.tag) {
                first.insert(instance.definition, (self.recipe.parts.len(), placed));
                names.push(part.name.clone());
                self.parts.push(Placed { definition: instance.definition, world: placed, name: part.name.clone() });
                self.recipe.parts.push(part);
            }
        }
        names
    }

    /// One part: its size before joints, the axes it lies along (and a turn), its details.
    fn part(&mut self, definition: DefinitionId, world: DAffine3, paint: Option<MaterialId>, tag: Option<crate::TagId>) -> Option<PartSpec> {
        let scene = self.scene;
        let def = scene.definition(definition)?;
        // Before its joints changed it.
        // (Joints at an angle keep the shapes from before them on the joint.)
        let angled = scene.joints.iter().find_map(|j| j.before.iter().find(|(d, _)| *d == definition).map(|(_, m)| m));
        let model = angled.or_else(|| scene.joint_bases.iter().find(|(d, _)| *d == definition).map(|(_, m)| m)).unwrap_or(&def.container.model);
        // Its faces, as the cut list measures it (`crate::part::extents`): a board's size is
        // the wood, and a line drawn through it is not part of the wood. Measuring the two
        // differently would have a rebuilt drawing's cut list disagree with the one it was
        // read from.
        let (lo, hi) = model.face_bounds()?;
        let scale = DVec3::new(world.matrix3.x_axis.length(), world.matrix3.y_axis.length(), world.matrix3.z_axis.length());
        let extents = (hi - lo) * scale;
        let [l, w, t] = crate::part::axes(extents, &def.part);
        // A recipe says nothing about pictures, so a reference image can't be written into one.
        // It is said rather than dropped in silence, because an edit made through a recipe (the
        // MCP server rebuilds from one) would otherwise take it out of somebody's drawing.
        if def.image.is_some() {
            self.notes.push(format!("{}: a reference image, which a recipe can't carry. Left out.", def.name));
            return None;
        }
        // A flat thing -- an imported 2D tree, a cut-out figure, a screen -- is no sort of
        // board, and it used to be left out with a note saying so. It is carried now: a part
        // with no thickness, bringing its own faces. Leaving it out was how a drawing of a back
        // yard came back 8 5/8" shorter, and every MCP edit rebuilds from the recipe, so what a
        // read-back drops leaves somebody's drawing for good.
        let flat = extents.min_element() < crate::cutlist::FLAT;
        // A recipe part is a box; one shaped otherwise (angled ends, curves, cuts made by hand)
        // keeps its own faces as its shape. (A profile the recipe makes again doesn't count.)
        let boxy = !flat && model.faces().count() == 6 && model.faces().all(|(_, f)| f.normal.abs().max_element() > 1.0 - 1e-6);
        // Where the paint is. A part carries one material and that is right for a board, which is
        // *made of* walnut; an imported model paints the faces instead, and the two look alike
        // and are not the same thing. So the faces are asked what they say, and the answer
        // decides how the part is written: all of them alike is `paint`, however many there are,
        // and anything else has to be said face by face, which only a `shape` has room for.
        let coats: HashSet<Option<MaterialId>> = model.faces().map(|(_, f)| f.material).collect();
        let per_face = coats.len() > 1;
        let profiled = scene.profiles.iter().any(|p| p.part == definition);
        let own = !per_face && !profiled;
        let shaped = (!boxy || per_face) && !profiled;
        // A profiled part is the one place paint on faces still goes: the recipe says the profile
        // and lets the build cut it again, so the faces are not the recipe's to describe and
        // there is nowhere to hang their paint. Said rather than dropped quietly.
        if profiled && coats.iter().any(Option::is_some) {
            self.notes.push(format!("{}: paint on the faces of a part with an edge profile, which a recipe can't carry. Left out.", def.name));
        }
        let rotation = DMat3::from_cols(world.matrix3.x_axis / scale.x, world.matrix3.y_axis / scale.y, world.matrix3.z_axis / scale.z);
        let (along, across) = (rotation * DVec3::AXES[l], rotation * DVec3::AXES[w]);
        let name = self.unique(&def.name);
        // As the recipe builds it: along two axes, then turned about one; or, at a compound
        // angle, laid along x and y and turned about x, then y, then z.
        let (length_axis, width_axis, turn, spin) = match lay(along, across) {
            Some((a, b, turn)) => {
                let spin = turn.as_ref().map_or(DMat3::IDENTITY, |t| DMat3::from_axis_angle(DVec3::AXES[axis_index(&t.axis)], t.degrees.to_radians()));
                (a, b, turn.map(Turns::One), spin)
            }
            None => {
                let laid = DMat3::from_cols(along, across, along.cross(across));
                let (z, y, x) = glam::DQuat::from_mat3(&laid).to_euler(glam::EulerRot::ZYX);
                let turns: Vec<Turn> = [("x", x), ("y", y), ("z", z)]
                    .into_iter()
                    .map(|(axis, angle)| Turn { axis: axis.into(), degrees: (angle.to_degrees() * 1e6).round() / 1e6 })
                    .filter(|t| t.degrees != 0.0)
                    .collect();
                let spin = turns.iter().fold(DMat3::IDENTITY, |m, t| DMat3::from_axis_angle(DVec3::AXES[axis_index(&t.axis)], t.degrees.to_radians()) * m);
                (0, 1, Some(Turns::Several(turns)), spin)
            }
        };
        // Its lowest corner before the turn, turned (the turn is about that corner).
        let box_corners: Vec<DVec3> = (0..8)
            .map(|i| {
                let c = DVec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
                world.transform_point3(c)
            })
            .collect();
        let before = box_corners.iter().map(|c| spin.transpose() * *c).reduce(DVec3::min).unwrap_or(DVec3::ZERO);
        let at = spin * before;
        let size = [extents[l], extents[w], extents[t]];
        // The shape, in the frame the board will be built in: the box along its axes from `at`,
        // turned. An outline cut through its thickness when that's all it is, else its faces.
        let (mut shape, mut outline, mut cutouts) = (None, Vec::new(), Vec::new());
        // The part's own frame: the board it will be built as, standing where this one stands.
        // Worked out whether or not the shape is written in it, because the part's bare lines
        // are written in it too and a plain box can have one drawn through it.
        let (ld, wd) = (DVec3::AXES[length_axis], DVec3::AXES[width_axis]);
        let td = ld.cross(wd);
        let origin = if td.min_element() < 0.0 { at - td * size[2] } else { at };
        let board = crate::board::Board { origin, length_dir: ld, width_dir: wd, length: size[0], width: size[1], thickness: size[2] };
        let turned = DAffine3::from_translation(at) * DAffine3::from_mat3(spin) * DAffine3::from_translation(-at);
        let to_local = (turned * board.transform()).inverse() * world;
        if shaped {
            // A mirrored placement turns faces inside out: wind them back.
            let flip = to_local.matrix3.determinant() < 0.0;
            // How fine to write a corner. A hundred-thousandth of an inch is far below anything
            // a part is made to, but it is a size on the page and the geometry's is not: a
            // definition drawn at 2575 times the size it is placed at (which is how one deck's
            // imported seats arrived) has its detail divided by that on the way into this frame,
            // and 41 of its faces came out with two corners on the same point and so could not be
            // built again. So the grid is the one the geometry was *drawn* at, which is this one
            // divided by the placement's scale -- never coarser, since nothing is served by
            // moving a part that was drawn life-size.
            // (Held at a millionth either way: a `0` from a flattened placement would otherwise
            // make the grid infinite and every corner a NaN, and past this the numbers are finer
            // than an f64 can hold them anyway.)
            let scale = to_local.matrix3.determinant().abs().cbrt().clamp(1e-6, 1.0);
            let grid = 100_000.0 / scale;
            let ring = |ids: &[crate::VertexId]| -> Vec<[f64; 3]> {
                let mut points: Vec<[f64; 3]> =
                    ids.iter().map(|&v| to_local.transform_point3(model.vertex(v)).to_array().map(|c| (c * grid).round() / grid)).collect();
                if flip {
                    points.reverse();
                }
                points
            };
            let faces: Vec<ShapeFace> = model
                .faces()
                .map(|(_, f)| ShapeFace {
                    outer: ring(&f.outer),
                    holes: f.holes.iter().map(|h| ring(h)).collect(),
                    // Only where they differ; alike, they are the part's `paint` below and are
                    // not repeated once per face (one deck definition has 4,803 of them).
                    material: per_face.then(|| f.material.and_then(|m| self.materials.get(&m).cloned())).flatten(),
                })
                .collect();
            // (An outline only if it builds back: a loop that touches itself doesn't. A flat
            // thing has no thickness to cut an outline through, so it is always its faces.)
            // An outline has one face list and no room for paint face by face, so a part painted
            // unevenly keeps its own faces even where an outline would have described its shape.
            // An outline only if it comes back as the part that was read, which is more than it
            // building: an outline is cut through a solid, so a shell with a side missing --
            // `Componente#126` of that deck, five faces of an open box -- builds perfectly well
            // as a closed ten-faced one. Count the faces and say its own faces instead.
            let same = |o: &Vec<OutlinePoint>, c: &Vec<Vec<OutlinePoint>>| {
                crate::recipe::outline_model(o, c, 1.0, size).is_ok_and(|m| m.faces().count() == faces.len())
            };
            match extruded(&faces, size[2]).filter(|_| !flat && !per_face).filter(|(o, c)| same(o, c)) {
                Some((o, c)) => (outline, cutouts) = (o, c),
                None => shape = Some(Shape { faces }),
            }
        }
        let info = &def.part;
        let side_name = |side: Option<crate::part::Side>| side.and_then(|s| direction_name(rotation * s.normal()));
        let reference = Reference { face: side_name(info.reference_face), edge: side_name(info.reference_edge), end: side_name(info.reference_end) };
        let reference = (reference != Reference::default()).then_some(reference);
        Some(PartSpec {
            called: (name != def.name).then(|| def.name.clone()),
            name,
            material: paint.and_then(|m| self.materials.get(&m).cloned()),
            // Painted all over with one material: said once rather than on every face. (`own` is
            // false when the faces differ, so this and their own materials never both speak, and
            // false for a profiled part, whose geometry the recipe makes again.)
            paint: own.then(|| coats.iter().next().copied().flatten().and_then(|m| self.materials.get(&m).cloned())).flatten(),
            // A part as long as its stock must still fit it after a rebuild.
            size: size.map(Length::Number),
            at: length3(at),
            length: ["x", "y", "z"][length_axis].into(),
            width: ["x", "y", "z"][width_axis].into(),
            tag: tag.and_then(|t| scene.tag(t)).map(|t| t.name.clone()),
            free_to_move: info.free_to_move,
            grain: info.grain.filter(|g| g.index() == w).map(|_| "width".to_owned()),
            cut: match info.cut {
                Cut::FlatSawn => Some("flat_sawn".into()),
                Cut::QuarterSawn => Some("quartersawn".into()),
                Cut::Unknown => None,
            },
            turn,
            reference,
            copies: Vec::new(),
            hardware: def.hardware.clone(),
            shape,
            outline,
            cutouts,
            // In the part's own frame, which is the frame they are already kept in.
            guides: def.container.model.guides().map(|(_, g)| guide_spec(g)).collect(),
            // Lines on no face of it, in the part's own frame as its shape is. A board drawn
            // over a wireframe keeps the wireframe: it is not the wood, and the cut list
            // doesn't measure it, but it is in the drawing and a rebuild that dropped it would
            // take it out of somebody's file.
            lines: bare_lines(model, to_local),
        })
    }

    /// Every tag and folder, hidden or not.
    fn tags(&mut self) {
        let scene = self.scene;
        let mut used = HashSet::new();
        for (id, tag) in scene.tags() {
            let base = if tag.name.trim().is_empty() { "Tag" } else { tag.name.as_str() };
            let mut name = base.to_owned();
            let mut n = 2;
            while !used.insert(name.clone()) {
                name = format!("{base} {n}");
                n += 1;
            }
            self.tags.insert(id, name);
        }
        for (id, tag) in scene.tags() {
            let inside = tag.parent.and_then(|p| self.tags.get(&p)).cloned();
            self.recipe.tags.push(TagSpec { name: self.tags[&id].clone(), hidden: !tag.visible, folder: tag.folder, inside });
        }
    }

    fn tag_name(&self, tag: Option<crate::TagId>) -> Option<String> {
        tag.and_then(|t| self.tags.get(&t)).cloned()
    }

    /// Geometry lying loose at the top level, in no group or component: written as `loose`
    /// rather than as parts, because it isn't parts -- a part is a group, and the cut list says
    /// the same thing in its own words (`CutList::loose_faces`: "aren't parts until grouped").
    /// Grouping it to carry it would put rows in somebody's cut list that aren't in their
    /// drawing.
    ///
    /// It was dropped in silence until measuring a rebuild found it (`crate::roundtrip`), and a
    /// measurement is not what would have found it in general: loose faces standing within the
    /// reach of the parts around them change no size and no part count, so such a drawing came
    /// back the same by every number and still came back without them.
    fn loose(&mut self) {
        let model = &self.scene.root.model;
        let mut spec = crate::recipe::LooseSpec::default();
        // Which edges a face already brings, so only the lines that stand on their own are
        // written: a face's own sides come back with the face.
        let mut sides: HashSet<(crate::VertexId, crate::VertexId)> = HashSet::new();
        for (_, face) in model.faces() {
            for ids in face.loops() {
                for k in 0..ids.len() {
                    let (a, b) = (ids[k], ids[(k + 1) % ids.len()]);
                    sides.insert((a.min(b), a.max(b)));
                }
            }
            let ring = |ids: &[crate::VertexId]| -> Vec<[f64; 3]> { ids.iter().map(|&v| round3(model.vertex(v))).collect() };
            spec.faces.push(crate::recipe::LooseFace {
                outer: ring(&face.outer),
                holes: face.holes.iter().map(|h| ring(h)).collect(),
                material: face.material.and_then(|m| self.materials.get(&m)).cloned(),
            });
        }
        for (_, edge) in model.edges() {
            if !sides.contains(&(edge.a.min(edge.b), edge.a.max(edge.b))) {
                spec.lines.push([round3(model.vertex(edge.a)), round3(model.vertex(edge.b))]);
            }
        }
        if !spec.faces.is_empty() || !spec.lines.is_empty() {
            self.recipe.loose = Some(spec);
        }
    }

    /// The marks on the drawing: guides laid out against, dimensions, text. The ones at the top
    /// level, where `loose` geometry stands; the ones inside a group were written with the group
    /// (`marks_in`), which is why this runs after `container`.
    ///
    /// A dimension and a piece of text hold the points they were hung on rather than a reference
    /// into the drawing (`Guide::Dimension`, `Guide::Text`; the `.skp` reader resolves SketchUp's
    /// own references into points as it reads, in `skp::Places`), so there is nothing here that
    /// has to be looked up and nothing that can fail to resolve. That is what made this cheap
    /// where the backlog had it down as mostly hard.
    ///
    /// What is still left out is counted rather than assumed: every mark standing in the drawing
    /// against every mark written down. A template or a parametric component holding a mark
    /// somebody added inside it by hand is the case left, and the sentence says no more than that
    /// -- the reader needs to know one is going, not the shape of the gap.
    fn guides(&mut self) {
        for (_, guide) in self.scene.root.model.guides() {
            self.recipe.guides.push(guide_spec(guide));
        }
        // A part's marks are written once and rebuilt at every placement, as its geometry is, so
        // its copies count too -- `guides_placed` counts what stands in the drawing.
        let written = self.recipe.guides.len()
            + self.recipe.parts.iter().map(|p| p.guides.len() * (1 + p.copies.len())).sum::<usize>()
            + self.recipe.groups.iter().map(|g| g.guides.len()).sum::<usize>()
            + self.recipe.components.iter().map(|c| c.recipe.guides.len()).sum::<usize>();
        let left = self.scene.guides_placed().saturating_sub(written);
        if left > 0 {
            self.notes.push(match left {
                1 => "A guide, dimension or text somewhere a recipe can't carry it, which is anywhere but the drawing itself and a group of parts. Left out."
                    .to_string(),
                n => format!(
                    "{n} guides, dimensions or pieces of text somewhere a recipe can't carry them, which is anywhere but the drawing itself and a group of parts. Left out."
                ),
            });
        }
    }

    /// Profiles on the parts written, by the face they go around or the way their edges run.
    fn profiles(&mut self) {
        for record in &self.scene.profiles {
            let Some(placed) = self.parts.iter().find(|p| p.definition == record.part) else { continue };
            let def = self.scene.definition(placed.definition);
            let profile = match record.profile {
                Profile::Roundover => "roundover",
                Profile::Chamfer => "chamfer",
                Profile::Cove => "cove",
                Profile::Ogee => "ogee",
            };
            // Its own directions by where they face once placed (the nearest, as the recipe reads them).
            let facing = |axis: usize, positive: bool| {
                let mut normal = DVec3::ZERO;
                normal[axis] = if positive { 1.0 } else { -1.0 };
                nearest_name(placed.world.matrix3 * normal)
            };
            let (around, along, edges) = match record.edges {
                Edges::AroundFace { axis, positive, sides } => {
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    // Sides: u-, u+, v-, v+.
                    let named =
                        [(u, false), (u, true), (v, false), (v, true)].into_iter().zip(sides).filter(|(_, on)| *on).map(|((a, p), _)| facing(a, p).to_owned());
                    let edges = if sides.iter().all(|s| *s) { Vec::new() } else { named.collect() };
                    (Some(facing(axis, positive).to_owned()), None, edges)
                }
                Edges::Along { axis, corners } => {
                    // Along its length, width or thickness: the part's own axes.
                    let extents = def.and_then(|d| crate::part::extents(d, placed.world.matrix3));
                    let axes = match (def, extents) {
                        (Some(d), Some(e)) => crate::part::axes(e, &d.part),
                        _ => [0, 1, 2],
                    };
                    let way = axes.iter().position(|a| *a == axis).map(|k| ["length", "width", "thickness"][k].to_owned());
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    // Corners: (u-, v-), (u+, v-), (u+, v+), (u-, v+).
                    let named = [(false, false), (true, false), (true, true), (false, true)]
                        .into_iter()
                        .zip(corners)
                        .filter(|(_, on)| *on)
                        .map(|((pu, pv), _)| format!("{} {}", facing(u, pu), facing(v, pv)));
                    let edges = if corners.iter().all(|c| *c) { Vec::new() } else { named.collect() };
                    (None, way, edges)
                }
            };
            self.recipe.profiles.push(ProfileSpec {
                part: placed.name.clone(),
                profile: profile.into(),
                size: Length::Number(round(record.size)),
                around,
                along,
                edges,
            });
        }
    }

    /// Joints, between parts written that meet, with the sizes they were made with.
    fn joints(&mut self) {
        let mut used: HashSet<(usize, usize, usize)> = HashSet::new();
        let built_in = built_in_joints(self.scene);
        for (index, joint) in self.scene.joints.iter().enumerate() {
            if built_in.contains_key(&index) {
                continue;
            }
            let boxes = |d: DefinitionId| -> Vec<(usize, (DVec3, DVec3))> {
                self.parts
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.definition == d)
                    .map(|(i, p)| {
                        (
                            i,
                            corners(self.scene, p.definition, p.world)
                                .into_iter()
                                .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), c| (lo.min(c), hi.max(c))),
                        )
                    })
                    .collect()
            };
            let (cuts, intos) = (boxes(joint.cut), boxes(joint.into));
            // A pair that meets (boxes touching or overlapping), not given this kind of joint yet.
            let pair = cuts.iter().flat_map(|a| intos.iter().map(move |b| (a, b))).find(|((i, (alo, ahi)), (j, (blo, bhi)))| {
                i != j && (*alo - *bhi).max_element() <= 1e-3 && (*blo - *ahi).max_element() <= 1e-3 && !used.contains(&(*i, *j, joint.kind as usize))
            });
            let Some(((i, _), (j, _))) = pair else {
                self.notes.push(format!("joints[{index}] ({}): its parts aren't both written, or don't meet.", joint.kind.name()));
                continue;
            };
            used.insert((*i, *j, joint.kind as usize));
            let s = &joint.sizes;
            let size = |k: usize| s.get(k).copied();
            let mut options = serde_json::Map::new();
            let angled = !joint.before.is_empty();
            // Cut into every copy of a shared component, not only the one named.
            if angled && size(4).is_some_and(|v| v > 0.5) {
                options.insert("every_copy".into(), serde_json::json!(true));
            }
            let mut put = |key: &str, value: Option<f64>| {
                if let Some(v) = value {
                    options.insert(key.into(), serde_json::json!(round(v)));
                }
            };
            let kind = match joint.kind {
                JointKind::MortiseAndTenon | JointKind::Notch if angled && size(2).is_some_and(|h| h > 0.5) => "housing",
                JointKind::MortiseAndTenon if angled => {
                    put("thickness", size(0));
                    put("shoulder", size(1));
                    put("fit", size(3).filter(|v| *v > 0.0));
                    "angled_mortise_and_tenon"
                }
                JointKind::Dado | JointKind::Groove | JointKind::Rabbet => {
                    put("depth", size(0));
                    "let_in"
                }
                JointKind::Notch | JointKind::Mortise => "cut_overlap",
                JointKind::HalfLap => "half_lap",
                JointKind::MortiseAndTenon => {
                    put("length", size(0));
                    put("thickness", size(1));
                    put("shoulder", size(2));
                    put("fit", size(3).filter(|v| *v > 0.0));
                    "mortise_and_tenon"
                }
                JointKind::Dowels => {
                    put("count", size(0));
                    put("diameter", size(1));
                    put("depth", size(2));
                    put("fit", size(3).filter(|v| *v > 0.0));
                    "dowels"
                }
                JointKind::BoxJoint => {
                    put("finger", size(0));
                    "box_joint"
                }
                // The depths and the setting-out only come back when they were asked for: left
                // out, the joint works them out from the stock, which is what most drawings want.
                JointKind::Biscuits => {
                    put("count", size(1));
                    put("fit", size(2).filter(|v| *v > 0.0));
                    put("face_depth", size(3).filter(|v| *v > 0.0));
                    put("end_depth", size(4).filter(|v| *v > 0.0));
                    put("offset", size(5).filter(|v| *v > 0.0));
                    put("spacing", size(6).filter(|v| *v > 0.0));
                    "biscuits"
                }
                JointKind::LooseTenons => {
                    put("count", size(1));
                    put("fit", size(2).filter(|v| *v > 0.0));
                    put("face_depth", size(3).filter(|v| *v > 0.0));
                    put("end_depth", size(4).filter(|v| *v > 0.0));
                    put("offset", size(5).filter(|v| *v > 0.0));
                    put("spacing", size(6).filter(|v| *v > 0.0));
                    // Which tenon, in the same words a recipe asks for it: 6x40.
                    if let Some(&(thick, _, long)) = size(0).and_then(|i| crate::joinery::LOOSE_TENONS.get(i as usize)) {
                        options.insert("tenon".into(), serde_json::json!(format!("{thick}x{long}")));
                    }
                    // A center each, when the slots were placed one by one: `count` of them,
                    // after the depths and the spacing.
                    let placed: Vec<f64> = (0..size(1).unwrap_or(0.0) as usize).filter_map(|i| size(7 + i)).filter(|v| *v > 0.0).collect();
                    if !placed.is_empty() {
                        options.insert("centers".into(), serde_json::json!(placed.iter().map(|v| round(*v)).collect::<Vec<f64>>()));
                    }
                    "loose_tenons"
                }
                JointKind::PocketScrews => {
                    put("count", size(0));
                    put("screw", size(1));
                    "pocket_screws"
                }
                JointKind::Dovetails => {
                    put("tails", size(0));
                    put("pin", size(2).filter(|v| (v - crate::joinery::DOVETAIL_PIN).abs() > 1e-9));
                    put("half_pin", size(3).filter(|v| (v - crate::joinery::DOVETAIL_HALF_PIN).abs() > 1e-9));
                    if size(1).is_some_and(|v| v > 0.5) {
                        options.insert("half_blind".into(), serde_json::json!(true));
                    }
                    "dovetails"
                }
                JointKind::Splines => "splines",
            };
            self.recipe.joints.push(JointSpec { kind: kind.into(), part: self.parts[*i].name.clone(), into: self.parts[*j].name.clone(), options });
        }
    }
}

/// The world corners of a part's box before its joints changed it, placed by `world`.
fn base_corners(scene: &Scene, definition: DefinitionId, world: DAffine3) -> Vec<DVec3> {
    let angled = scene.joints.iter().find_map(|j| j.before.iter().find(|(d, _)| *d == definition).map(|(_, m)| m));
    let base = angled.or_else(|| scene.joint_bases.iter().find(|(d, _)| *d == definition).map(|(_, m)| m)).and_then(|m| m.bounds());
    let Some((lo, hi)) = base.or_else(|| scene.definition_bounds(definition)) else { return Vec::new() };
    (0..8)
        .map(|i| {
            world.transform_point3(DVec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }))
        })
        .collect()
}

/// The world corners of a definition's box placed by `world`.
fn corners(scene: &Scene, definition: DefinitionId, world: DAffine3) -> Vec<DVec3> {
    let Some((lo, hi)) = scene.definition_bounds(definition) else { return Vec::new() };
    (0..8)
        .map(|i| {
            world.transform_point3(DVec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }))
        })
        .collect()
}

/// How a box whose length runs `along` and width `across` (unit) is laid out in a recipe: the axes
/// its length and width take, and a turn about one axis (none when square to them). A box is the
/// same either way along each axis, so either sign does.
/// A shape (in its board's frame) that's an outline cut straight through its thickness: one face
/// at z = 0, one the same at z = `thickness`, and only sides between. Its outline and holes.
fn extruded(faces: &[ShapeFace], thickness: f64) -> Option<(Vec<OutlinePoint>, Vec<Vec<OutlinePoint>>)> {
    const EPS: f64 = 1e-4;
    let at = |z: f64, face: &ShapeFace| face.outer.iter().chain(face.holes.iter().flatten()).all(|p| (p[2] - z).abs() < EPS);
    if faces.iter().flat_map(|f| f.outer.iter().chain(f.holes.iter().flatten())).any(|p| p[2].abs() > EPS && (p[2] - thickness).abs() > EPS) {
        return None;
    }
    let bottoms: Vec<&ShapeFace> = faces.iter().filter(|f| at(0.0, f)).collect();
    let tops: Vec<&ShapeFace> = faces.iter().filter(|f| at(thickness, f)).collect();
    let ([bottom], [top]) = (bottoms.as_slice(), tops.as_slice()) else { return None };
    let plan = |face: &ShapeFace| {
        let mut points: Vec<[i64; 2]> =
            face.outer.iter().chain(face.holes.iter().flatten()).map(|p| [p[0], p[1]].map(|c| (c * 10_000.0).round() as i64)).collect();
        points.sort_unstable();
        points
    };
    if plan(bottom) != plan(top) {
        return None;
    }
    let flat = |ring: &[[f64; 3]]| ring.iter().map(|p| OutlinePoint::Point([p[0], p[1]])).collect::<Vec<_>>();
    Some((flat(&bottom.outer), bottom.holes.iter().map(|h| flat(h)).collect()))
}

fn lay(along: DVec3, across: DVec3) -> Option<(usize, usize, Option<Turn>)> {
    const EPS: f64 = 1e-6;
    let mut best: Option<(f64, usize, usize, Option<Turn>)> = None;
    for k in 0..3 {
        for a in 0..3 {
            for b in (0..3).filter(|b| *b != a) {
                for (sa, sb) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                    let (l, w) = (along * sa, across * sb);
                    let (ea, eb) = (DVec3::AXES[a], DVec3::AXES[b]);
                    // A turn about axis k keeps each direction's k part.
                    if (l[k] - ea[k]).abs() > EPS || (w[k] - eb[k]).abs() > EPS {
                        continue;
                    }
                    // The angle that takes ea to l about k (or eb to w, if ea is along k).
                    let axis = DVec3::AXES[k];
                    let (from, to) = if a == k { (eb, w) } else { (ea, l) };
                    let angle = axis.dot(from.cross(to)).atan2(from.dot(to));
                    let spin = DMat3::from_axis_angle(axis, angle);
                    if (spin * ea - l).length() > EPS || (spin * eb - w).length() > EPS {
                        continue;
                    }
                    let degrees = round(angle.to_degrees());
                    let turn = (degrees.abs() > 1e-6).then(|| Turn { axis: ["x", "y", "z"][k].into(), degrees });
                    if best.as_ref().is_none_or(|(d, ..)| degrees.abs() < *d) {
                        best = Some((degrees.abs(), a, b, turn));
                    }
                }
            }
        }
    }
    best.map(|(_, a, b, turn)| (a, b, turn))
}

/// The turn about z (degrees) that takes a part placed by `original` to `copy`, if that's all it is.
fn z_turn(original: DMat3, copy: DMat3) -> Option<f64> {
    let relative = copy * original.inverse();
    let angle = relative.x_axis.y.atan2(relative.x_axis.x);
    let spin = DMat3::from_rotation_z(angle);
    ((relative - spin).to_cols_array().iter().all(|v| v.abs() < 1e-6)).then(|| round(angle.to_degrees()))
}

fn axis_index(name: &str) -> usize {
    match name {
        "y" => 1,
        "z" => 2,
        _ => 0,
    }
}

/// `top`, `front`... for a direction square to the axes.
/// The side a direction faces most: `top`, `front`...
fn nearest_name(d: DVec3) -> &'static str {
    let named = [(DVec3::Z, "top"), (-DVec3::Z, "bottom"), (-DVec3::Y, "front"), (DVec3::Y, "back"), (-DVec3::X, "left"), (DVec3::X, "right")];
    named.iter().max_by(|a, b| a.0.dot(d).total_cmp(&b.0.dot(d))).map_or("top", |(_, name)| name)
}

fn direction_name(d: DVec3) -> Option<String> {
    let named = [(DVec3::Z, "top"), (-DVec3::Z, "bottom"), (-DVec3::Y, "front"), (DVec3::Y, "back"), (-DVec3::X, "left"), (DVec3::X, "right")];
    named.iter().find(|(n, _)| n.dot(d) > 1.0 - 1e-6).map(|(_, name)| (*name).to_owned())
}

/// Lengths kept to 1/10000" (no float dust in the recipe).
fn round(v: f64) -> f64 {
    let r = (v * 10000.0).round() / 10000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// A point as a recipe writes raw geometry: three numbers, rounded as every other length is.
/// A container's own marks, written where they stand in the drawing (`placed` is what takes its
/// coordinates to the drawing's), so a group's marks read like a part's corner rather than in a
/// frame nobody outside the group can see.
fn marks_in(container: &crate::Container, placed: DAffine3) -> Vec<GuideSpec> {
    container.model.guides().map(|(_, g)| guide_spec(&g.transformed(&placed))).collect()
}

/// A container's lines that are on no face of it, through `into` (what takes its coordinates to
/// the frame they are written in: the drawing's for a group, the part's own for a part).
fn bare_lines(model: &crate::Model, into: DAffine3) -> Vec<[[f64; 3]; 2]> {
    model
        .bare_edges()
        .into_iter()
        .filter_map(|id| model.edge(id))
        .map(|e| [model.vertex(e.a), model.vertex(e.b)].map(|p| round3(into.transform_point3(p))))
        .collect()
}

/// One mark as a recipe writes it. Positions are rounded as every other position is; a line's
/// direction isn't, being a direction rather than a length -- rounded, a line at 45 degrees would
/// come back at very slightly less than 45.
fn guide_spec(guide: &crate::Guide) -> GuideSpec {
    let mut spec = GuideSpec::default();
    match guide {
        crate::Guide::Line { point, dir } => {
            spec.kind = "line".into();
            spec.at = round3(*point);
            spec.along = Some([dir.x, dir.y, dir.z]);
        }
        crate::Guide::Point(p) => {
            spec.kind = "point".into();
            spec.at = round3(*p);
        }
        crate::Guide::Segment { a, b } => {
            spec.kind = "segment".into();
            spec.at = round3(*a);
            spec.to = Some(round3(*b));
        }
        crate::Guide::Dimension { a, b, offset } => {
            spec.kind = "dimension".into();
            spec.at = round3(*a);
            spec.to = Some(round3(*b));
            spec.offset = Some(round3(*offset));
        }
        crate::Guide::Text { at, offset, text } => {
            spec.kind = "text".into();
            spec.at = round3(*at);
            spec.offset = Some(round3(*offset));
            spec.text = Some(text.clone());
        }
    }
    spec
}

fn round3(p: DVec3) -> [f64; 3] {
    [round(p.x), round(p.y), round(p.z)]
}

fn length3(p: DVec3) -> [Length; 3] {
    [p.x, p.y, p.z].map(|v| Length::Number(round(v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::{build, parse};

    /// A recipe with a named number the parts are worked out from.
    const PARAMETRIC: &str = r#"{
      "units": "in",
      "name": "Shelf unit",
      "parameters": [{ "name": "width", "value": 24 }, { "name": "thickness", "value": "3/4\"" }],
      "materials": [{ "id": "pine", "library": "Pine" }],
      "parts": [
        { "name": "Shelf", "material": "pine", "at": [0, 0, 0], "size": ["width", 11.25, "thickness"] },
        { "name": "Top", "material": "pine", "at": [0, 0, 4], "size": ["width", 11.25, "thickness"] }
      ]
    }"#;

    #[test]
    fn a_parametric_component_keeps_its_numbers_when_read_back() {
        // An agent that opens a drawing over MCP gets it as a recipe. If reading back drops the
        // numbers a component was built from, the agent cannot see them, cannot change one, and
        // an edit that rebuilds from what it read would quietly turn a parametric component into
        // plain geometry. The numbers are the whole of #9.
        let recipe = parse(PARAMETRIC).expect("the recipe parses");
        assert_eq!(recipe.parameters.len(), 2, "the recipe itself has them");
        let mut doc = Document::default();
        let group = doc.add_parametric(&recipe).expect("a parametric component");
        assert!(doc.parametric_of(group).is_some(), "the drawing remembers the recipe");

        let (read, _notes) = from_document(&doc);
        // It comes back as a component with its own recipe, numbers and all, rather than as loose
        // parts with the numbers dropped.
        assert_eq!(read.components.len(), 1, "read back as a component: {read:#?}");
        let component = &read.components[0];
        let names: Vec<&str> = component.recipe.parameters.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["width", "thickness"], "its numbers survive the read-back");
        assert!(read.parts.is_empty(), "its parts are the inner recipe's to describe, not written twice");

        // And building what was read gives a component that is still parametric, which is the
        // part that matters: an agent's edit rebuilds from this, and used to turn the piece into
        // plain geometry without saying so.
        let again = crate::recipe::build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        let group = again.scene().root.instances().next().map(|(id, _)| id).expect("the component");
        let kept = again.parametric_of(group).expect("still parametric after the round trip");
        assert_eq!(kept.recipe.parameters.len(), 2, "with both numbers");
        assert_eq!(doc.scene().bounds(), again.scene().bounds(), "and the same size as before");
    }

    /// What a drawing makes: its parts (sorted) and joints and profiles counted.
    fn made(doc: &Document) -> (String, usize, usize) {
        let mut text = crate::recipe::summary(doc);
        text = text.lines().filter(|l| !l.starts_with("Overall")).collect::<Vec<_>>().join("\n");
        (text, doc.scene().joints.len(), doc.scene().profiles.len())
    }

    fn round_trip(json: &str) -> (Recipe, Vec<String>) {
        let doc = build(&parse(json).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
        let (recipe, notes) = from_document(&doc);
        let again = build(&recipe).unwrap_or_else(|e| panic!("{e:?}\n{}", serde_json::to_string_pretty(&recipe).unwrap()));
        assert_eq!(made(&again), made(&doc), "the same drawing again:\n{}", serde_json::to_string_pretty(&recipe).unwrap());
        assert_eq!(doc.scene().bounds(), again.scene().bounds());
        (recipe, notes)
    }

    /// Sizes set in the Materials panel, on a library material and on one of somebody's own. To
    /// the last bit, since 12 mm that came back as 11.999 would be shown as `~ 12 mm`.
    #[test]
    fn the_sizes_a_material_is_sold_in_and_the_kerf_read_back_exactly() {
        let mm = |v: f64| v / 25.4;
        let json = r#"{ "materials": [{ "id": "ply", "library": "Pine Plywood" }, { "id": "birch", "name": "Birch", "kind": "solid wood" }, { "id": "mdf", "library": "MDF" }] }"#;
        let mut doc = build(&parse(json).unwrap()).unwrap();
        let ids: Vec<MaterialId> = doc.scene().materials().map(|(id, _)| id).collect();
        doc.edit_material(ids[0], |m| m.standard.thicknesses = vec![mm(6.0), mm(12.0), mm(18.0)]);
        doc.edit_material(ids[1], |m| (m.standard.widths, m.standard.lengths) = (Vec::new(), vec![mm(2400.0)]));
        doc.set_cut_settings(Settings { kerf: mm(2.8) });

        let (recipe, notes) = from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        let ply = recipe.materials[0].stock.as_ref().expect("its own sizes");
        assert!(ply.thicknesses.is_some() && ply.sheets.is_none(), "only what differs: {ply:?}");
        assert_eq!(recipe.materials[1].stock.as_ref().unwrap().widths, Some(Vec::new()), "a list emptied on purpose stays empty");
        assert_eq!(recipe.materials[2].stock, None, "nothing to say about a material nobody changed");

        // Through the text of it, as the CLI and a saved recipe go.
        let again = build(&parse(&serde_json::to_string(&recipe).unwrap()).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
        let sold = |doc: &Document| doc.scene().materials().map(|(_, m)| m.standard.clone()).collect::<Vec<_>>();
        assert_eq!(sold(&again), sold(&doc));
        assert_eq!(again.scene().cut_settings, doc.scene().cut_settings);

        // A drawing nobody has touched says nothing about either.
        let plain = from_document(&build(&parse(json).unwrap()).unwrap()).0;
        assert!(plain.kerf.is_none() && plain.materials.iter().all(|m| m.stock.is_none()));
    }

    #[test]
    fn a_built_drawing_reads_back_as_a_recipe_that_builds_it_again() {
        let (recipe, notes) = round_trip(
            r#"{
            "materials": [{ "id": "oak", "library": "Red Oak" }, { "id": "ply", "name": "Shop ply", "kind": "sheet", "color": [200, 180, 140] }],
            "parts": [
                { "name": "Side", "material": "oak", "size": [30, 11.25, 0.75], "length": "z", "width": "y", "cut": "quartersawn",
                  "reference": { "face": "left", "edge": "front" } },
                { "name": "Side 2", "material": "oak", "size": [30, 11.25, 0.75], "at": [20.75, 0, 0], "length": "z", "width": "y" },
                { "name": "Shelf", "material": "oak", "size": [20, 11.25, 0.75], "at": [0.75, 0, 12] },
                { "name": "Back", "material": "ply", "size": [20, 30, 0.25], "at": [0.75, 11.25, 0], "length": "x", "width": "z" }
            ],
            "profiles": [{ "part": "Shelf", "profile": "roundover", "size": 0.25, "around": "top" }],
            "joints": [
                { "kind": "let_in", "part": "Shelf", "into": "Side", "options": { "depth": 0.375 } },
                { "kind": "dado", "part": "Shelf", "into": "Side 2" }
            ],
            "groups": [{ "name": "Bookcase", "parts": ["Side", "Side 2", "Shelf", "Back"] }]
        }"#,
        );
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(recipe.materials.iter().filter(|m| m.library.is_some()).count(), 1, "Red Oak from the library");
        let shelf = recipe.parts.iter().find(|p| p.name == "Shelf").unwrap();
        assert_eq!(shelf.size[0], Length::Number(20.0), "its size before the dados lengthened it");
        assert_eq!(recipe.joints[0].options.get("depth"), Some(&serde_json::json!(0.375)), "the depth it was made with");
        assert_eq!(recipe.groups.len(), 1);
    }

    #[test]
    fn copies_turns_and_templates_read_back() {
        let (recipe, _) = round_trip(
            r#"{
            "materials": [{ "id": "oak", "library": "Red Oak" }, { "id": "cherry", "library": "Cherry" }],
            "parts": [
                { "name": "Post", "material": "oak", "size": [48, 3.5, 1.5], "length": "z", "width": "x" },
                { "name": "Brace", "material": "oak", "size": [20, 3.5, 1.5], "at": [2.5, 0, 20], "length": "x", "width": "z",
                  "turn": { "axis": "y", "degrees": -45 } },
                { "name": "Leg", "material": "oak", "size": [28, 1.5, 1.5], "at": [0, 30, 0], "length": "z", "width": "x",
                  "copies": [{ "name": "Leg 2", "at": [20, 30, 0], "turn": 90 }] }
            ],
            "templates": [{ "kind": "table", "name": "Side table", "at": [60, 0, 0], "wood": "cherry", "sizes": { "width": 30 } }],
            "joints": [{ "kind": "angled_mortise_and_tenon", "part": "Brace", "into": "Post" }]
        }"#,
        );
        let brace = recipe.parts.iter().find(|p| p.name == "Brace").unwrap();
        assert_eq!(brace.turn.as_ref().map(|t| (t.list()[0].axis.as_str(), t.list()[0].degrees.abs())), Some(("y", 45.0)), "{:?}", brace.turn);
        let leg = recipe.parts.iter().find(|p| p.name == "Leg").unwrap();
        assert_eq!(leg.copies.len(), 1, "the second leg is its copy");
        assert_eq!(recipe.templates.len(), 1);
        assert_eq!(recipe.templates[0].sizes.get("width"), Some(&serde_json::json!(30.0)));
        assert_eq!(recipe.joints[0].kind, "angled_mortise_and_tenon");
    }

    #[test]
    fn an_angled_joint_on_every_copy_reads_back() {
        let json = r#"{
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [
                { "name": "Post", "material": "oak", "size": [48, 3.5, 1.5], "length": "z", "width": "x",
                  "copies": [{ "name": "Post 2", "at": [40, 0, 0] }] },
                { "name": "Brace", "material": "oak", "size": [20, 3.5, 1.5], "at": [2.5, 0, 20], "length": "x", "width": "z",
                  "turn": { "axis": "y", "degrees": -45 } }
            ],
            "joints": [{ "kind": "housing", "part": "Brace", "into": "Post", "options": { "every_copy": true } }]
        }"#;
        let (recipe, _) = round_trip(json);
        let doc = build(&parse(json).unwrap()).unwrap();
        let scene = doc.scene();
        let posts: Vec<_> = scene.root.instances().map(|(_, i)| i.definition).filter(|d| scene.definition(*d).is_some_and(|d| d.name == "Post")).collect();
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[0], posts[1], "both posts are still one component");
        let post = recipe.parts.iter().find(|p| p.name == "Post").unwrap();
        assert_eq!(post.copies.len(), 1, "read back as a copy");
        assert_eq!(recipe.joints[0].kind, "housing");
        assert_eq!(recipe.joints[0].options.get("every_copy"), Some(&serde_json::json!(true)));
    }

    /// A 10" x 2" x 1" board with one end cut at an angle (the top edge 8" long), as a shape.
    fn angled_end() -> serde_json::Value {
        let p = |x: f64, y: f64, z: f64| serde_json::json!([x, y, z]);
        let (a, b, c, d) = (|z| p(0.0, 0.0, z), |z| p(10.0, 0.0, z), |z| p(8.0, 2.0, z), |z| p(0.0, 2.0, z));
        serde_json::json!({ "faces": [
            { "outer": [a(0.0), d(0.0), c(0.0), b(0.0)] },
            { "outer": [a(1.0), b(1.0), c(1.0), d(1.0)] },
            { "outer": [a(0.0), b(0.0), b(1.0), a(1.0)] },
            { "outer": [b(0.0), c(0.0), c(1.0), b(1.0)] },
            { "outer": [c(0.0), d(0.0), d(1.0), c(1.0)] },
            { "outer": [d(0.0), a(0.0), a(1.0), d(1.0)] }
        ] })
    }

    /// Every corner of every part, in the world, sorted: two drawings the same shape and place.
    fn corners_of(doc: &Document) -> Vec<[i64; 3]> {
        let scene = doc.scene();
        let mut out: Vec<[i64; 3]> = scene
            .root
            .instances()
            .flat_map(|(_, i)| {
                let model = &scene.definition(i.definition).unwrap().container.model;
                model.vertices().map(|(_, p)| i.transform.transform_point3(p).to_array().map(|c| (c * 1000.0).round() as i64)).collect::<Vec<_>>()
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Lines with no faces: a drawing of a back yard came back 8 5/8" shallower than it went in, because
    /// the wireframe that reached that deep was edges alone. It was named in the notes for a
    /// while, and is carried now -- as the group's own `lines`, so a group that is nothing but
    /// a wireframe is still a group with a name in the Outliner.
    #[test]
    fn edges_with_no_faces_come_back_as_the_lines_they_are() {
        use glam::DVec3;
        let mut doc = Document::default();
        // A board, and beside it a bare line reaching well below it.
        doc.add_board(&crate::board::Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Y, length: 24.0, width: 6.0, thickness: 0.75 }, None)
            .expect("a board");
        doc.edit(|m| {
            m.add_line(DVec3::new(30.0, 0.0, 0.0), DVec3::new(30.0, 0.0, -40.0));
        });
        let deep: Vec<crate::Entity> = doc
            .view()
            .model()
            .edges()
            .filter(|(_, e)| doc.view().model().vertex(e.a).z < -1.0 || doc.view().model().vertex(e.b).z < -1.0)
            .map(|(id, _)| crate::Entity::Edge(id))
            .collect();
        assert_eq!(deep.len(), 1, "the one line that goes down");
        doc.selection_mut().extend(deep);
        let group = doc.group_selection(crate::scene::DefinitionKind::Group).expect("grouped");
        doc.rename_instance(group, "Setting out");

        let (read, notes) = from_document(&doc);
        assert_eq!(read.parts.len(), 1, "a line is no part, so only the board is one");
        assert!(notes.is_empty(), "nothing is left behind now: {notes:?}");
        let group = read.groups.iter().find(|g| g.name == "Setting out").expect("the group is still a group");
        assert!(group.parts.is_empty(), "it holds no parts");
        assert_eq!(group.lines, vec![[[30.0, 0.0, 0.0], [30.0, 0.0, -40.0]]], "it holds the line, where the line stands");
    }

    /// Geometry nobody has grouped yet: carried as `loose`, and **still loose** when it comes
    /// back. Grouping it to carry it would be the easy way and the wrong one -- it would put a
    /// row in the cut list that isn't in the drawing.
    #[test]
    fn geometry_in_no_group_is_carried_and_comes_back_loose() {
        use glam::DVec3;
        let mut doc = Document::default();
        doc.add_board(&crate::board::Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Y, length: 24.0, width: 6.0, thickness: 0.75 }, None)
            .expect("a board");
        // Two rectangles drawn beside it and left as they were drawn, one of them painted, and a
        // setting-out line with no face on it.
        doc.edit(|m| m.add_rectangle(DVec3::new(30.0, 0.0, 0.0), DVec3::X * 9.0, DVec3::Y * 9.0, DVec3::Z));
        doc.edit(|m| m.add_rectangle(DVec3::new(30.0, 20.0, 0.0), DVec3::X * 9.0, DVec3::Y * 9.0, DVec3::Z));
        doc.edit(|m| m.add_line(DVec3::new(0.0, -10.0, 0.0), DVec3::new(0.0, -10.0, 40.0)));
        let walnut = doc.edit_scene(|scene, _| scene.add_material(crate::Material::new("Walnut", [90, 60, 40], MaterialKind::SolidWood, true)));
        let face = doc.container().model.faces().next().expect("a loose face").0;
        assert_eq!(doc.paint(&[crate::Entity::Face(face)], Some(walnut)), 1);

        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "nothing is left behind now: {notes:?}");
        assert_eq!(read.parts.len(), 1, "only the board is a part");
        let loose = read.loose.as_ref().expect("the loose geometry is written");
        assert_eq!(loose.faces.len(), 2, "both rectangles");
        assert_eq!(loose.lines.len(), 1, "the line, and not the rectangles' own sides");
        assert_eq!(loose.faces.iter().filter(|f| f.material.is_some()).count(), 1, "the painted one keeps its paint");

        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        let model = &again.scene().root.model;
        assert_eq!(model.faces().count(), 2, "the rectangles are back, still loose");
        assert_eq!(model.faces().filter(|(_, f)| f.material.is_some()).count(), 1, "and still painted");
        assert_eq!(model.edges().count(), 9, "eight sides and the line");
        assert_eq!(again.scene().root.instances().count(), 1, "the board, and nothing grouped that wasn't");
        assert_eq!(crate::cutlist::cut_list(again.scene()).loose_faces, 2, "the cut list still calls them loose");
        assert_eq!(crate::roundtrip::differences(&doc, &read), Vec::<String>::new(), "and the round trip holds");
    }

    /// Somebody's setting-out: all five marks, read back and built again as themselves. A
    /// dimension says no length, so what is checked is the two points it was hung on and how far
    /// off them it is written -- the length is measured when it is drawn.
    #[test]
    fn the_marks_on_a_drawing_are_carried_and_come_back() {
        use glam::DVec3;
        let mut doc = Document::default();
        doc.add_board(&crate::board::Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Y, length: 24.0, width: 6.0, thickness: 0.75 }, None)
            .expect("a board");
        let marks = [
            crate::Guide::Line { point: DVec3::new(0.0, 4.0, 0.0), dir: DVec3::X },
            crate::Guide::Point(DVec3::new(4.0, 4.0, 0.0)),
            crate::Guide::Segment { a: DVec3::new(0.0, 8.0, 0.0), b: DVec3::new(24.0, 8.0, 0.0) },
            crate::Guide::Dimension { a: DVec3::new(0.0, 0.0, 0.0), b: DVec3::new(24.0, 0.0, 0.0), offset: DVec3::new(0.0, -2.0, 0.0) },
            crate::Guide::Text { at: DVec3::new(12.0, 3.0, 0.75), offset: DVec3::new(0.0, 6.0, 4.0), text: "Mortise here".into() },
        ];
        for mark in &marks {
            doc.edit(|m| m.add_guide(mark.clone()));
        }

        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "nothing is left behind now: {notes:?}");
        let kinds: Vec<&str> = read.guides.iter().map(|g| g.kind.as_str()).collect();
        assert_eq!(kinds, ["line", "point", "segment", "dimension", "text"]);
        assert_eq!(read.guides[3].offset, Some([0.0, -2.0, 0.0]), "the dimension stands 2\" off the edge it measures");
        assert_eq!(read.guides[4].text.as_deref(), Some("Mortise here"));

        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        let back: Vec<crate::Guide> = again.scene().root.model.guides().map(|(_, g)| g.clone()).collect();
        assert_eq!(back, marks, "every one of them, as it was");
        assert_eq!(crate::roundtrip::differences(&doc, &read), Vec::<String>::new(), "and the round trip holds");
    }

    /// A mark inside a group of parts, which is where somebody laying out an assembly puts one.
    /// The group's own origin is wherever the group was made, so what is checked is that the mark
    /// comes back standing in the same place in the **drawing** -- the frame it is written in is
    /// the recipe's business, not the reader's.
    #[test]
    fn a_mark_inside_a_group_comes_back_inside_it_and_in_the_same_place() {
        use glam::DVec3;
        let mut doc = Document::default();
        fn board(doc: &mut Document, x: f64) -> crate::InstanceId {
            doc.add_board(
                &crate::board::Board { origin: DVec3::new(x, 4.0, 0.0), length_dir: DVec3::X, width_dir: DVec3::Y, length: 24.0, width: 6.0, thickness: 0.75 },
                None,
            )
            .expect("a board")
        }
        let (a, b) = (board(&mut doc, 10.0), board(&mut doc, 10.0 + 24.0));
        doc.selection_mut().extend([crate::Entity::Instance(a), crate::Entity::Instance(b)]);
        let frame = doc.group_selection(DefinitionKind::Group).expect("grouped");
        doc.rename_instance(frame, "Frame");
        doc.edit(|m| m.add_guide(crate::Guide::Point(DVec3::ZERO)));
        assert!(doc.enter(frame), "into the group");
        // Where the joint goes. Inside a group, a point is in the group's own coordinates, and
        // the group's origin is its lowest corner (10, 4, 0), so this stands at 34, 7 in the
        // drawing -- which is the number the recipe has to write, since nothing outside the group
        // can see its frame.
        doc.edit(|m| m.add_guide(crate::Guide::Point(DVec3::new(24.0, 3.0, 0.75))));
        doc.exit();

        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "nothing is left behind: {notes:?}");
        assert_eq!(read.guides.len(), 1, "the one in the drawing itself");
        let group = read.groups.iter().find(|g| g.name == "Frame").expect("the group");
        assert_eq!(group.guides.len(), 1, "and the group's own mark with it");
        assert_eq!(group.guides[0].at, [34.0, 7.0, 0.75], "written where it stands in the drawing");

        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        let scene = again.scene();
        assert_eq!(scene.root.model.guides().count(), 1, "the drawing's own");
        let (_, placed) = scene.root.instances().next().expect("the group");
        let def = scene.definition(placed.definition).expect("its definition");
        let marks: Vec<&crate::Guide> = def.container.model.guides().map(|(_, g)| g).collect();
        assert_eq!(marks.len(), 1, "inside the group, not loose in the drawing");
        assert_eq!(marks[0].transformed(&placed.transform), crate::Guide::Point(DVec3::new(34.0, 7.0, 0.75)), "and standing where it did");
        assert_eq!(crate::roundtrip::differences(&doc, &read), Vec::<String>::new());
    }

    /// A mark on a part: a line marking out where a mortise goes, drawn inside the board. On the
    /// real drawing this round-trip check was written for, that is every mark it was still losing
    /// -- two boards with a construction line in each, seven placements between them.
    ///
    /// A part's marks go on its **definition**, in the part's own frame, so a copy of the part is
    /// marked out the same way, as a copy of a part is cut the same way.
    #[test]
    fn a_mark_on_a_part_comes_back_on_it() {
        use glam::DVec3;
        let mut doc = Document::default();
        let board = doc
            .add_board(
                &crate::board::Board {
                    origin: DVec3::new(9.0, 2.0, 0.0),
                    length_dir: DVec3::X,
                    width_dir: DVec3::Y,
                    length: 24.0,
                    width: 6.0,
                    thickness: 0.75,
                },
                None,
            )
            .expect("a board");
        doc.edit(|m| m.add_guide(crate::Guide::Point(DVec3::new(2.0, 3.0, 0.0))));
        assert!(doc.enter(board), "into the board");
        // 3" in from its end, across its face: in the board's own frame, which is where a recipe
        // writes it, so the part reads the same wherever it is standing.
        doc.edit(|m| m.add_guide(crate::Guide::Segment { a: DVec3::new(3.0, 0.0, 0.75), b: DVec3::new(3.0, 6.0, 0.75) }));
        doc.exit();
        assert_eq!(doc.scene().guides_placed(), 2, "the drawing's own and the board's");

        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "nothing is left behind: {notes:?}");
        assert_eq!(read.guides.len(), 1, "the drawing's own");
        assert_eq!(read.parts.len(), 1);
        assert_eq!(read.parts[0].guides.len(), 1, "and the board's, on the part");
        assert_eq!(read.parts[0].guides[0].at, [3.0, 0.0, 0.75], "in the board's own frame, not the drawing's");

        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(again.scene().guides_placed(), 2);
        assert_eq!(crate::roundtrip::differences(&doc, &read), Vec::<String>::new());
    }

    /// What is still left out is counted rather than assumed, and a template is where a recipe
    /// runs out of room: it is written as a few sizes, which have nowhere to keep a mark somebody
    /// drew inside it. The table's four legs are one definition placed four times, so one mark
    /// drawn on a leg is four marks standing in the drawing and four that go.
    #[test]
    fn a_mark_a_recipe_still_has_nowhere_for_is_said_and_measured() {
        use glam::DVec3;
        let mut doc = Document::default();
        let made = doc.add_template(&crate::template::Template::Table(crate::template::Table::default()), None).expect("a table");
        assert!(doc.enter(made), "into the table");
        let leg = doc.container().instances().next().expect("a leg").0;
        assert!(doc.enter(leg), "into one of its legs");
        doc.edit(|m| m.add_guide(crate::Guide::Point(DVec3::new(1.0, 1.0, 1.0))));
        doc.exit();
        doc.exit();
        assert_eq!(doc.scene().guides_placed(), 4, "one leg marked out, four legs placed");

        let (read, notes) = from_document(&doc);
        assert_eq!(read.templates.len(), 1, "the table is a template, marks and all");
        assert!(read.guides.is_empty() && read.parts.is_empty());
        assert!(
            notes.iter().any(|n| n
                == "4 guides, dimensions or pieces of text somewhere a recipe can't carry them, which is anywhere but the drawing itself and a group of parts. Left out."),
            "{notes:?}"
        );
        // And measured, because a note alone was twice not enough.
        let said = crate::roundtrip::differences(&doc, &read);
        assert!(said.contains(&"4 guides, dimensions and pieces of text come back missing".to_string()), "{said:?}");
    }

    /// A part drawn far larger than it is placed. Its shape is written in the frame of the part
    /// as it *stands*, so a placement that scales it down divides its detail by the same amount
    /// -- and a grid of a hundred-thousandth of an inch, which is a thousandth of the narrowest
    /// thing anybody cuts, is then far too coarse to hold it. 41 faces of one imported deck came
    /// back with two corners on one point and could not be built at all.
    #[test]
    fn a_part_drawn_big_and_placed_small_keeps_the_detail_it_was_drawn_with() {
        use glam::{DAffine3, DVec3};
        // A wedge 3000" long with a 1.4-thousandth notch in it, placed at 1/2575 -- the deck's
        // own scale, where that notch lands at 5.4 ten-millionths of an inch.
        const SCALE: f64 = 1.0 / 2575.0;
        let notch = 0.001381;
        let mut doc = Document::default();
        let plate = crate::board::Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Y, length: 3000.0, width: 300.0, thickness: 30.0 };
        let id = doc.add_board(&plate, None).expect("a plate");
        let def = doc.scene().root.instance(id).expect("placed").definition;
        // One face of three corners, two of them a thousandth and a half apart.
        doc.edit_scene(|scene, _| {
            let d = scene.definition_mut(def).expect("the definition");
            let m = &mut d.container.model;
            let a = m.push_vertex(DVec3::new(1000.0, 100.0, 30.0));
            let b = m.push_vertex(DVec3::new(1200.0, 140.0, 30.0));
            let c = m.push_vertex(DVec3::new(1200.0, 140.0 + notch, 30.0));
            m.push_face(vec![a, b, c], Vec::new(), DVec3::Z, None);
        });
        let faces_drawn = doc.scene().definition(def).expect("there").container.model.faces().count();
        doc.edit_scene(|scene, _| {
            if let Some(i) = scene.root.instance_mut(id) {
                i.transform = DAffine3::from_scale(DVec3::splat(SCALE)) * i.transform;
            }
        });

        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        let shape = read.parts[0].shape.as_ref().expect("written as its own faces");
        assert_eq!(shape.faces.len(), faces_drawn, "every face written");
        let sliver = shape.faces.last().expect("the notched one");
        let gap = |a: &[f64; 3], b: &[f64; 3]| ((0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>()).sqrt();
        let narrow = gap(&sliver.outer[1], &sliver.outer[2]);
        // Written at a hundred-thousandth of the scale it was drawn at, which here is about four
        // thousand-millionths, so the notch comes through to well under a percent of itself. It
        // used to come through as nothing at all.
        let want = notch * SCALE;
        assert!(narrow > 0.0, "the two corners are still two corners");
        assert!((narrow - want).abs() / want < 0.01, "the notch is kept, not rounded away: {narrow:e} against {want:e}");

        // And it builds back face for face, which is what the measurement is really asking.
        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(crate::roundtrip::facts(&again).faces, faces_drawn, "no face is lost in the rebuild");
        assert_eq!(crate::roundtrip::differences(&doc, &read), Vec::<String>::new());
    }

    /// A copy of a painted part that isn't painted itself. A copy is the part made again, so it
    /// comes out painted the way the part is; the one that was left bare has to say so, or it
    /// comes back the colour of its neighbour.
    #[test]
    fn a_copy_painted_differently_from_the_part_says_so() {
        use glam::DVec3;
        let mut doc = Document::default();
        let board = |doc: &mut Document, x: f64| {
            doc.add_board(
                &crate::board::Board { origin: DVec3::new(x, 0.0, 0.0), length_dir: DVec3::X, width_dir: DVec3::Y, length: 24.0, width: 6.0, thickness: 0.75 },
                None,
            )
            .expect("a board")
        };
        let first = board(&mut doc, 0.0);
        let walnut = doc.edit_scene(|scene, _| scene.add_material(crate::Material::new("Walnut", [90, 60, 40], MaterialKind::SolidWood, true)));
        assert_eq!(doc.paint(&[crate::Entity::Instance(first)], Some(walnut)), 1);
        // The same board again 30" along -- one definition, two placements, which is what a
        // recipe writes as a part and its copy -- and this one left bare.
        let made =
            doc.transform_entities(&[crate::Entity::Instance(first)], &[glam::DAffine3::from_translation(DVec3::new(30.0, 0.0, 0.0))], true).expect("copied");
        let Some(crate::Entity::Instance(second)) = made.first().copied() else { panic!("an instance") };
        assert_eq!(doc.paint(&[crate::Entity::Instance(second)], None), 1);
        assert_eq!(crate::roundtrip::facts(&doc).objects, 1, "one of the two is painted");

        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(read.parts.len(), 1, "one part and a copy of it");
        assert_eq!(read.parts[0].material.as_deref(), Some("walnut"));
        assert_eq!(read.parts[0].copies[0].material.as_deref(), Some(""), "the copy says it is painted with nothing");

        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(crate::roundtrip::facts(&again).objects, 1, "and still only one of them is painted");
        assert_eq!(crate::roundtrip::differences(&doc, &read), Vec::<String>::new());
    }

    /// A painted group. This was the loss the round-trip measurement was itself blind to: the
    /// group's own material went, no note said so, and no size, part count or painted face moved,
    /// so the drawing came back by every number the same and with two bare boards where there had
    /// been two walnut ones. It is carried now, and counted, so the same thing can't happen twice.
    #[test]
    fn a_painted_group_comes_back_painted_and_is_counted_so_it_cant_go_quietly() {
        use glam::DVec3;
        let mut doc = Document::default();
        let mut boards = Vec::new();
        for y in [0.0, 8.0] {
            boards.push(crate::Entity::Instance(
                doc.add_board(
                    &crate::board::Board {
                        origin: DVec3::new(0.0, y, 0.0),
                        length_dir: DVec3::X,
                        width_dir: DVec3::Y,
                        length: 24.0,
                        width: 6.0,
                        thickness: 0.75,
                    },
                    None,
                )
                .expect("a board"),
            ));
        }
        doc.selection_mut().extend(boards);
        let group = doc.group_selection(DefinitionKind::Group).expect("grouped");
        doc.rename_instance(group, "Frame");
        let walnut = doc.edit_scene(|scene, _| scene.add_material(crate::Material::new("Walnut", [90, 60, 40], MaterialKind::SolidWood, true)));
        assert_eq!(doc.paint(&[crate::Entity::Instance(group)], Some(walnut)), 1);
        assert_eq!(crate::roundtrip::facts(&doc).objects, 1, "one thing in the drawing is painted");

        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(read.groups[0].material.as_deref(), Some("walnut"), "the group's own paint");
        assert!(read.parts.iter().all(|p| p.material.is_none() && p.paint.is_none()), "and not moved onto the boards inside it");

        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        let painted: Vec<&str> =
            again.scene().root.instances().filter_map(|(_, i)| i.material).filter_map(|m| again.scene().material(m).map(|m| m.name.as_str())).collect();
        assert_eq!(painted, ["Walnut"], "the group comes back walnut");
        assert_eq!(crate::roundtrip::differences(&doc, &read), Vec::<String>::new());
    }

    /// A flat thing is carried, not dropped. Imported models are full of them -- 2D trees,
    /// cut-out people, a screen -- and leaving them out is what made a drawing of a back yard
    /// come back 8 5/8" shorter than it went in.
    #[test]
    fn a_flat_figure_survives_a_read_back() {
        use glam::DVec3;
        let mut doc = Document::default();
        // An upright square with no thickness at all, as an imported billboard is.
        doc.edit(|m| m.add_rectangle(DVec3::new(0.0, 0.0, 0.0), DVec3::X * 10.0, DVec3::Z * 60.0, DVec3::Y));
        let faces: Vec<_> = doc.view().model().faces().map(|(id, _)| crate::Entity::Face(id)).collect();
        assert_eq!(faces.len(), 1, "one flat face to group");
        doc.selection_mut().extend(faces);
        let group = doc.group_selection(crate::scene::DefinitionKind::Group).expect("grouped");
        doc.rename_instance(group, "Tree");
        let tall = |d: &Document| d.scene().bounds().map(|(lo, hi)| hi.z - lo.z);

        let (read, notes) = from_document(&doc);
        assert!(!notes.iter().any(|n| n.contains("flat")), "nothing is said to be left out: {notes:?}");
        assert_eq!(read.parts.len(), 1, "the flat figure is written as a part");
        assert!(read.parts[0].shape.is_some(), "carrying its own faces, since it has no thickness to cut an outline through");

        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(tall(&again), tall(&doc), "and it is still 60 inches tall when built again");
        assert_eq!(again.scene().root.instances().count(), 1);
        // It is no part of a cut list: flat things aren't cut from anything.
        assert!(crate::cutlist::cut_list(again.scene()).materials.is_empty(), "nothing to cut");
    }

    /// Two definitions holding the same shape, and called the same thing, are written once.
    /// A SketchUp model is full of them -- copying a group there copies its geometry -- and in
    /// the drawing that found this, 537 shaped parts held 280 distinct shapes and two thirds of
    /// the 66 MB recipe was the repeats.
    #[test]
    fn the_same_shape_in_two_places_is_written_once() {
        let shape = angled_end();
        let recipe = serde_json::json!({
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [
                { "name": "one", "called": "Bracket", "material": "oak", "size": [10, 2, 1], "at": [0, 0, 0], "shape": shape },
                { "name": "two", "called": "Bracket", "material": "oak", "size": [10, 2, 1], "at": [40, 0, 0], "shape": shape }
            ]
        });
        let doc = build(&parse(&recipe.to_string()).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
        let (read, _) = from_document(&doc);
        assert_eq!(read.parts.len(), 1, "one shape, written once: {:?}", read.parts.iter().map(|p| &p.name).collect::<Vec<_>>());
        assert_eq!(read.parts[0].copies.len(), 1, "the other stands as a copy of it");

        // Still the same drawing: both shapes, in both places, called what they were called.
        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(corners_of(&again), corners_of(&doc), "the same shapes in the same places");
        let names = |d: &Document| {
            let mut all: Vec<String> = d.scene().root.instances().filter_map(|(_, i)| d.scene().definition(i.definition).map(|def| def.name.clone())).collect();
            all.sort();
            all
        };
        assert_eq!(names(&again), names(&doc), "and called what they were called");
    }

    /// A part called something else is a different part, however alike the two are: a name
    /// belongs to the definition, so one part and its copy could only have one name between
    /// them, and the cut list counts by name.
    #[test]
    fn two_shapes_alike_but_named_apart_stay_apart() {
        let shape = angled_end();
        let recipe = serde_json::json!({
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [
                { "name": "Bracket", "material": "oak", "size": [10, 2, 1], "at": [0, 0, 0], "shape": shape },
                { "name": "Bracket far", "material": "oak", "size": [10, 2, 1], "at": [40, 0, 0], "shape": shape }
            ]
        });
        let doc = build(&parse(&recipe.to_string()).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
        let (read, _) = from_document(&doc);
        assert_eq!(read.parts.len(), 2, "both written, because they are called different things");
    }

    #[test]
    fn shaped_parts_keep_their_shape_through_a_read_back() {
        let shape = angled_end();
        let recipe = serde_json::json!({
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [
                { "name": "Bracket", "material": "oak", "size": [10, 2, 1], "at": [5, 5, 0], "shape": shape },
                { "name": "Brace", "material": "oak", "size": [10, 2, 1], "at": [20, 0, 0], "length": "x", "width": "z",
                  "turn": { "axis": "y", "degrees": -30 }, "shape": shape }
            ]
        });
        let doc = build(&parse(&recipe.to_string()).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        assert!(read.parts.iter().all(|p| p.shape.is_none() && p.outline.len() == 4), "both read back as outlines: {:?}", read.parts[0]);
        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(corners_of(&again), corners_of(&doc), "the same shapes in the same places");
        // And after moving one, the other is untouched.
        let mut moved = read.clone();
        moved.change_part("Bracket", &serde_json::json!({ "at": [5, 5, 3] })).unwrap();
        let after = build(&moved).unwrap();
        let brace = |d: &Document| corners_of(d).into_iter().filter(|c| c[0] >= 18_000).collect::<Vec<_>>();
        assert_eq!(brace(&after), brace(&doc));
    }

    #[test]
    fn a_part_turned_about_two_axes_is_kept_where_it_is() {
        let mut doc = Document::default();
        let oak = doc.add_preset(crate::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        let length_dir = DVec3::new(1.0, 1.0, 1.0).normalize();
        let width_dir = DVec3::new(-1.0, 1.0, 0.0).normalize();
        doc.add_board(&crate::board::Board { origin: DVec3::new(3.0, 4.0, 5.0), length_dir, width_dir, length: 20.0, width: 4.0, thickness: 1.0 }, Some(oak))
            .unwrap();
        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        let part = &read.parts[0];
        assert!(part.shape.is_none() && part.turn.as_ref().is_some_and(|t| t.list().len() > 1), "a box at a compound angle: {part:?}");
        assert_eq!(
            part.size.clone().map(|l| match l {
                Length::Number(n) => n,
                Length::Text(_) => 0.0,
            }),
            [20.0, 4.0, 1.0],
            "its own size"
        );
        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        let (a, b) = (corners_of(&again), corners_of(&doc));
        assert!(a.len() == b.len() && a.iter().zip(&b).all(|(p, q)| (0..3).all(|k| (p[k] - q[k]).abs() <= 1)), "in the same place: {a:?} {b:?}");
    }

    #[test]
    fn tags_hardware_and_profiles_on_some_edges_read_back() {
        let recipe = serde_json::json!({
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "tags": [
                { "name": "Case", "folder": true },
                { "name": "Sides", "inside": "Case" },
                { "name": "Jigs", "hidden": true }
            ],
            "parts": [
                { "name": "Side", "material": "oak", "size": [30, 12, 0.75], "length": "z", "width": "y", "tag": "Sides",
                  "copies": [{ "name": "Spare side", "at": [60, 0, 0], "tag": "Jigs" }] },
                { "name": "Top", "material": "oak", "size": [20, 12, 0.75], "at": [0, 0, 30] },
                { "name": "Stand", "material": "oak", "size": [10, 4, 0.75], "at": [40, 0, 0] },
                { "name": "Pull", "size": [4, 0.5, 0.5], "at": [5, -1, 31], "hardware": "Bar pull" }
            ],
            "profiles": [
                { "part": "Top", "profile": "roundover", "size": 0.25, "around": "top", "edges": ["front", "left"] },
                { "part": "Side", "profile": "chamfer", "size": 0.125, "along": "length", "edges": ["front right"] }
            ],
            "groups": [{ "name": "Jig", "parts": ["Stand"], "tag": "Jigs", "moves": true }]
        });
        let doc = build(&parse(&recipe.to_string()).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
        let (read, notes) = from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(read.tags.len(), 3, "{:?}", read.tags);
        assert!(read.tags.iter().any(|t| t.name == "Sides" && t.inside.as_deref() == Some("Case")));
        assert!(read.tags.iter().any(|t| t.name == "Jigs" && t.hidden));
        assert!(read.groups.iter().any(|g| g.name == "Jig" && g.tag.as_deref() == Some("Jigs") && g.moves), "the hidden jig comes back");
        assert!(read.parts.iter().any(|p| p.hardware.as_deref() == Some("Bar pull")));
        let side = read.parts.iter().find(|p| p.name == "Side").unwrap();
        assert_eq!(side.copies[0].tag.as_deref(), Some("Jigs"), "the copy keeps its own tag");
        let mut edges: Vec<Vec<String>> = read.profiles.iter().map(|p| p.edges.clone()).collect();
        edges.sort();
        assert_eq!(edges, [vec!["front right".to_owned()], vec!["left".to_owned(), "front".to_owned()]]);
        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(again.scene().profiles.iter().map(|p| p.edges).collect::<Vec<_>>(), doc.scene().profiles.iter().map(|p| p.edges).collect::<Vec<_>>());
        assert_eq!(crate::recipe::summary(&again), crate::recipe::summary(&doc));
        let (twice, _) = from_document(&again);
        assert_eq!(serde_json::to_value(&twice).unwrap(), serde_json::to_value(&read).unwrap(), "reads back the same again");
    }

    #[test]
    fn a_group_with_faces_of_its_own_keeps_what_is_inside() {
        // A bed: a frame drawn right in its group, with a mattress group inside.
        let mut doc = build(&parse(r#"{ "parts": [{ "name": "Mattress", "size": [75, 39, 8], "at": [0, 0, 10] }] }"#).unwrap()).unwrap();
        let mattress = doc.scene().root.instances().next().unwrap().0;
        doc.selection_mut().extend([crate::Entity::Instance(mattress)]);
        let bed = doc.group_selection(DefinitionKind::Group).unwrap();
        doc.rename_instance(bed, "Bed");
        doc.enter(bed);
        doc.edit(|m| {
            let face = m.add_rectangle(DVec3::ZERO, DVec3::X * 76.0, DVec3::Y * 40.0, DVec3::Z).unwrap();
            m.push_pull(face, 2.0).unwrap();
        });
        doc.exit();
        let (read, _) = from_document(&doc);
        assert_eq!(read.groups.len(), 1);
        assert_eq!(read.groups[0].parts.len(), 2, "its own faces and the mattress: {:?}", read.groups[0]);
        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(crate::recipe::summary(&again).contains("Mattress"), "the mattress is still there");
    }

    #[test]
    fn laying_out_a_turned_box() {
        // Length along +x turned 45 degrees about y (down toward -z is -45 about y here).
        let d = std::f64::consts::FRAC_1_SQRT_2;
        let (a, b, turn) = lay(DVec3::new(d, 0.0, d), DVec3::new(-d, 0.0, d)).unwrap();
        assert_eq!((a, b), (0, 2));
        assert_eq!(turn.map(|t| (t.axis, t.degrees.abs())), Some(("y".to_owned(), 45.0)));
        assert!(lay(DVec3::Z, DVec3::X).unwrap().2.is_none(), "square: no turn");
        assert_eq!(z_turn(DMat3::IDENTITY, DMat3::from_rotation_z(std::f64::consts::FRAC_PI_2)), Some(90.0));
        assert_eq!(z_turn(DMat3::IDENTITY, DMat3::from_rotation_x(0.3)), None);
    }
}
