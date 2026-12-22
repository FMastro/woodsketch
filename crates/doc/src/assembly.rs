//! Assembly instructions: for each assembly in the drawing (a group of parts, like a table, or a
//! cabinet's drawers and doors), the order to put it together, and an exploded drawing.
//!
//! The order comes from the joints. It starts with the part joined to the most others, then
//! adds, one at a time, the part joined most to what's already together, saying which joints
//! hold it. Parts that only touch (a top resting on aprons, a back) are fastened after the glue-up;
//! drawers are fitted and doors hung last. Sub-assemblies (a drawer inside a cabinet) come first,
//! each on its own.
//!
//! Hardware is said where it's used: hinges and pulls on a door as it's hung, slides mounted on a
//! drawer box's sides once the glue's dry, a pull after its front is on.
//!
//! The exploded drawing pulls each part away from the assembly's middle and draws it from the
//! front-left, above (like the Iso view), its faces filled and sorted back to front, each part
//! labeled with its cut-list letter (a drawer or door with its name) in a column beside the
//! drawing, with a leader line to a spot on it you can see.
//!
//! Each step also carries the joints it makes, said from both sides: what is cut in each of the
//! two parts and where, measured from that part's own reference face, edge and end. That is the
//! point of a staged sequence -- the layout to mark out is read off the drawing at the step it is
//! cut, and from the same place the part's own sheet reads it ([`crate::buildsheet::cut_place`]),
//! so a mortise on the page can't disagree with the one in the model.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use glam::{DAffine3, DVec3};

use woodsketch_i18n::t;

use crate::cutlist::CutList;
use crate::joinery::{Joint, JointKind, JointOp};
use crate::{Container, DefinitionId, MaterialId, Scene};

/// One assembly: its name, its steps in order, and an exploded drawing (SVG).
#[derive(Clone, Debug)]
pub struct Assembly {
    pub name: String,
    pub steps: Vec<Step>,
    pub svg: String,
}

/// One step of an assembly.
#[derive(Clone, Debug)]
pub struct Step {
    /// What to do: `Glue B (Front apron) to both A (Leg) (mortise and tenon).`
    pub text: String,
    /// A picture of it going on to what's already together, for steps that put something in.
    pub picture: Option<String>,
    /// The joints it makes, with their sizes on both parts; empty for a step that puts nothing in
    /// (hardware, a note) or joins nothing (a part that only touches the rest).
    pub joints: Vec<JointAtStep>,
}

/// A joint made at a step, from both sides: what is cut in each of the two parts and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JointAtStep {
    /// `Mortise and tenon`.
    pub kind: String,
    /// The sizes it was made with, as the drawing kept them: `1/4" deep`.
    pub detail: String,
    /// The part shaped to fit first, then the one it goes into.
    pub parts: Vec<CutOnPart>,
}

/// What one of a joint's two parts has cut in it, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutOnPart {
    /// Its cut-list letter, where it has one (a sub-assembly doesn't).
    pub label: Option<String>,
    /// The part's name: `Front apron`.
    pub part: String,
    /// What is cut there (`mortise`, `tenon`), or how it is made to fit where nothing is cut in it.
    pub cut: String,
    /// Where it is, word for word as the part's own sheet says it: `2" from the reference end, 2"
    /// long; ...`. `None` where there is nothing to place: a part made to size for the other's
    /// recess, or a joint made before its cuts were kept.
    pub place: Option<String>,
}

/// A part or sub-assembly in an assembly.
struct Member {
    /// What to call it in a step: `B (Front apron)`.
    name: String,
    /// Every definition in it (one for a part; a sub-assembly's parts).
    definitions: BTreeSet<DefinitionId>,
    /// Each geometry in it and where it's placed in the world (to find a joint's cuts).
    places: Vec<(DefinitionId, DAffine3)>,
    /// Its box in the world.
    lo: DVec3,
    hi: DVec3,
    /// A drawer or door: fitted or hung, not glued.
    moves: bool,
    /// A board of solid wood wider than 6": fastened so it can move.
    wide_solid: bool,
    /// Faces to draw: each a loop of world points and the face's side, with a color.
    faces: Vec<(Vec<DVec3>, DVec3, [u8; 3])>,
    label: Option<String>,
    /// Hardware mounted on it: what touches it in the assembly, and, for a sub-assembly without
    /// a page of its own (a slab door), what's in it.
    hardware: BTreeMap<String, u32>,
    /// Hardware mounted on it and on other members too (a pair of slides on both box sides): the
    /// others' names, by piece.
    also_on: BTreeMap<String, Vec<String>>,
}

impl Member {
    fn new(name: String, moves: bool) -> Self {
        Self {
            name,
            definitions: BTreeSet::new(),
            places: Vec::new(),
            lo: DVec3::splat(f64::INFINITY),
            hi: DVec3::splat(f64::NEG_INFINITY),
            moves,
            wide_solid: false,
            faces: Vec::new(),
            label: None,
            hardware: BTreeMap::new(),
            also_on: BTreeMap::new(),
        }
    }
}

/// Every assembly in the drawing, sub-assemblies before the ones they're in.
pub fn assemblies(scene: &Scene, list: &CutList) -> Vec<Assembly> {
    let mut out = Vec::new();
    let mut paged = BTreeSet::new();
    walk(scene, list, &scene.root, &t!("assembly-whole-piece"), DAffine3::IDENTITY, None, (&mut out, &mut paged), 0);
    out
}

/// Adds the container's assembly page (after its sub-assemblies'), returning whether it got one.
/// `paged` collects the definitions that got pages.
#[allow(clippy::too_many_arguments)]
fn walk(
    scene: &Scene,
    list: &CutList,
    container: &Container,
    name: &str,
    world: DAffine3,
    paint: Option<MaterialId>,
    (out, paged): (&mut Vec<Assembly>, &mut BTreeSet<DefinitionId>),
    depth: usize,
) -> bool {
    if depth > 32 {
        return false;
    }
    // Sub-assemblies first.
    for (_, instance) in container.instances() {
        let Some(def) = scene.definition(instance.definition) else { continue };
        if scene.is_visible(instance)
            && def.hardware.is_none()
            && def.container.instances().count() >= 1
            && !paged.contains(&instance.definition)
            && walk(scene, list, &def.container, &def.name, world * instance.transform, instance.material.or(paint), (out, paged), depth + 1)
        {
            paged.insert(instance.definition);
        }
    }
    let mut members: Vec<Member> =
        container.instances().filter(|(_, i)| scene.is_visible(i)).filter_map(|(_, i)| member(scene, list, i, world, paint, paged)).collect();
    // An assembly is parts that meet: separate pieces side by side aren't one.
    let meet = (0..members.len()).any(|i| (0..members.len()).any(|j| i != j && touching(&members[i], &members[j])));
    if members.len() < 2 || !meet {
        return false;
    }
    // Each piece of hardware goes with what it's mounted on: a drawer or door it touches, else the
    // part it touches most.
    let mut loose = BTreeMap::new();
    for (_, instance) in container.instances().filter(|(_, i)| scene.is_visible(i)) {
        let Some(piece) = scene.definition(instance.definition).and_then(|d| d.hardware.clone()) else { continue };
        let mut placed = Member::new(String::new(), false);
        gather(scene, instance.definition, world * instance.transform, None, &mut placed, 0);
        let touching: Vec<(usize, bool, f64)> =
            members.iter().enumerate().map(|(i, m)| (i, m.moves, against(m, &placed))).filter(|(_, _, area)| *area > 0.0).collect();
        let on = touching.iter().copied().max_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)));
        let Some((i, moves, area)) = on else {
            *loose.entry(piece).or_default() += 1;
            continue;
        };
        // Mounted against others about as much (each slide of a pair on its own box side).
        let others: Vec<String> =
            touching.iter().filter(|&&(j, m, a)| j != i && m == moves && a >= area * 0.5).map(|&(j, _, _)| members[j].name.clone()).collect();
        if !others.is_empty() {
            members[i].also_on.insert(piece.clone(), others);
        }
        *members[i].hardware.entry(piece).or_default() += 1;
    }
    let mut staged = Vec::new();
    let mut done = vec![false; members.len()];
    for (text, put) in steps(scene, &members, &loose) {
        let picture = (!put.is_empty()).then(|| step_picture(&members, &done, &put));
        // Worked out before the step counts as done, since a joint is between what it puts in and
        // what that lands against.
        let joints = joints_at(scene, &members, &done, &put);
        for i in put {
            done[i] = true;
        }
        staged.push(Step { text, picture, joints });
    }
    out.push(Assembly { name: name.to_owned(), steps: staged, svg: exploded(&members) });
    true
}

/// A part or sub-assembly of an assembly (hardware isn't one).
fn member(
    scene: &Scene,
    list: &CutList,
    instance: &crate::Instance,
    world: DAffine3,
    paint: Option<MaterialId>,
    paged: &BTreeSet<DefinitionId>,
) -> Option<Member> {
    let def = scene.definition(instance.definition)?;
    if def.hardware.is_some() {
        return None;
    }
    let place = world * instance.transform;
    let paint = instance.material.or(paint);
    let mut m = Member::new(def.name.clone(), def.moves);
    // A sub-assembly without its own page: its hardware is mounted when it goes on.
    if !paged.contains(&instance.definition) {
        m.hardware = hardware_in(scene, &def.container);
    }
    gather(scene, instance.definition, place, paint, &mut m, 0);
    if m.faces.is_empty() {
        return None;
    }
    // A single part: its cut-list letter, and whether it's a wide solid-wood board.
    if def.container.instances().next().is_none() {
        let linear = place.matrix3;
        let material = paint.or_else(|| def.container.model.faces().find_map(|(_, f)| f.material));
        if let Some(extents) = crate::part::extents(def, linear) {
            let [length, width, thickness] = crate::part::size(extents, &def.part);
            m.label = label(list, material, [length, width, thickness]);
            m.wide_solid = width > 6.0 && material.and_then(|id| scene.material(id)).is_some_and(|mat| mat.kind == crate::MaterialKind::SolidWood);
        }
    }
    if let Some(label) = &m.label {
        m.name = format!("{label} ({})", def.name);
    }
    Some(m)
}

/// The cut-list letter of a part this size in this material.
fn label(list: &CutList, material: Option<MaterialId>, [length, width, thickness]: [f64; 3]) -> Option<String> {
    let close = |a: f64, b: f64| (a - b).abs() < 1.0 / 64.0;
    list.materials
        .iter()
        .filter(|m| m.material == material)
        .flat_map(|m| &m.parts)
        .find(|p| close(p.length, length) && close(p.width, width) && close(p.thickness, thickness))
        .map(|p| p.label.clone())
}

/// A definition's faces (and its nested parts'), placed in the world.
fn gather(scene: &Scene, definition: DefinitionId, place: DAffine3, paint: Option<MaterialId>, m: &mut Member, depth: usize) {
    let Some(def) = scene.definition(definition) else { return };
    if depth > 32 {
        return;
    }
    m.definitions.insert(definition);
    m.places.push((definition, place));
    let model = &def.container.model;
    for (_, face) in model.faces() {
        let points: Vec<DVec3> = face.outer.iter().map(|&v| place.transform_point3(model.vertex(v))).collect();
        for p in &points {
            m.lo = m.lo.min(*p);
            m.hi = m.hi.max(*p);
        }
        let color = face.material.or(paint).and_then(|id| scene.material(id)).map_or([222, 214, 196], |mat| mat.color);
        m.faces.push((points, place.transform_vector3(face.normal).normalize(), color));
    }
    for (_, instance) in def.container.instances() {
        if scene.is_visible(instance) {
            gather(scene, instance.definition, place * instance.transform, instance.material.or(paint), m, depth + 1);
        }
    }
}

/// Hardware placed directly in an assembly: `name -> count`.
fn hardware_in(scene: &Scene, container: &Container) -> BTreeMap<String, u32> {
    let mut total = BTreeMap::new();
    for (_, instance) in container.instances() {
        if let Some(name) = scene.definition(instance.definition).and_then(|d| d.hardware.clone()) {
            *total.entry(name).or_default() += 1;
        }
    }
    total
}

/// How much two touching boxes share: the area of their meeting (the two largest sides of their
/// overlap).
fn contact(a: &Member, b: &Member) -> f64 {
    if !square(a) || !square(b) {
        return face_contact(a, b);
    }
    let overlap = (a.hi.min(b.hi) - a.lo.max(b.lo)).max(DVec3::ZERO);
    let mut sides = [overlap.x, overlap.y, overlap.z];
    sides.sort_by(f64::total_cmp);
    sides[1] * sides[2]
}

/// How much of `piece`'s faces lie against `m`'s box (each flat face's area within it): a pair
/// of slides lies along a drawer box's sides, not its front, though its box spans the front.
fn against(m: &Member, piece: &Member) -> f64 {
    const TOL: f64 = 1e-3;
    piece
        .faces
        .iter()
        .map(|(points, _, _)| {
            let (lo, hi) = points.iter().fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            if (hi - lo).min_element() > TOL || (m.lo - hi).max_element() > TOL || (lo - m.hi).max_element() > TOL {
                return 0.0;
            }
            let overlap = (hi.min(m.hi) - lo.max(m.lo)).max(DVec3::ZERO);
            let mut sides = [overlap.x, overlap.y, overlap.z];
            sides.sort_by(f64::total_cmp);
            sides[1] * sides[2]
        })
        .sum()
}

/// Whether two boxes touch or overlap.
fn touching(a: &Member, b: &Member) -> bool {
    const TOL: f64 = 1e-3;
    let boxes = (a.lo - b.hi).max_element() <= TOL && (b.lo - a.hi).max_element() <= TOL;
    // At an angle, the boxes say little (a brace's box takes in the corner it braces): faces must meet.
    boxes && (square(a) && square(b) || face_contact(a, b) > 1e-6)
}

/// The directions `m` can slide out along without running into any of `others`: red, green and
/// blue, and its own axes when it's at an angle (a brace comes out along its length). In a frame
/// along each, none of them overlaps it across that direction and reaches past it along it.
fn slide_out<'a>(m: &Member, others: impl Iterator<Item = &'a Member> + Clone) -> Vec<DVec3> {
    const TOL: f64 = 1e-3;
    // Frames to try: the world's axes, then its own (its faces' directions) if they differ.
    let mut frames: Vec<[DVec3; 3]> = vec![[DVec3::X, DVec3::Y, DVec3::Z]];
    let mut own: Vec<DVec3> = Vec::new();
    for (_, n, _) in &m.faces {
        if !own.iter().any(|o| o.dot(*n).abs() > 1.0 - 1e-6) {
            own.push(*n);
        }
    }
    if let [a, b, c] = own[..]
        && a.dot(b).abs() < 1e-6
        && a.dot(c).abs() < 1e-6
        && b.dot(c).abs() < 1e-6
        && [a, b, c].iter().any(|n| n.abs().max_element() < 1.0 - 1e-6)
    {
        frames.push([a, b, c]);
    }
    // A member's extent along a direction: its faces' corners, else its box's.
    let extent = |o: &Member, w: DVec3| -> (f64, f64) {
        let corners: Vec<DVec3> = (0..8)
            .map(|i| DVec3::new(if i & 1 == 0 { o.lo.x } else { o.hi.x }, if i & 2 == 0 { o.lo.y } else { o.hi.y }, if i & 4 == 0 { o.lo.z } else { o.hi.z }))
            .collect();
        let points: Vec<DVec3> = o.faces.iter().flat_map(|(ps, _, _)| ps.iter().copied()).collect();
        let points = if points.is_empty() { corners } else { points };
        points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.dot(w)), hi.max(p.dot(w))))
    };
    let mut free = Vec::new();
    for frame in frames {
        for axis in 0..3 {
            let (d, across) = (frame[axis], [frame[(axis + 1) % 3], frame[(axis + 2) % 3]]);
            let (m_lo, m_hi) = extent(m, d);
            let m_across = across.map(|w| extent(m, w));
            for sign in [1.0, -1.0] {
                let blocked = others.clone().any(|o| {
                    let overlaps = across.iter().zip(&m_across).all(|(&w, &(lo, hi))| {
                        let (olo, ohi) = extent(o, w);
                        ohi.min(hi) - olo.max(lo) > TOL
                    });
                    let (olo, ohi) = extent(o, d);
                    let past = if sign > 0.0 { ohi > m_hi + TOL && ohi > m_lo + TOL } else { olo < m_lo - TOL && olo < m_hi - TOL };
                    overlaps && past
                });
                if !blocked {
                    free.push(d * sign);
                }
            }
        }
    }
    free
}

/// Whether every face of a member is square to the red, green and blue axes.
fn square(m: &Member) -> bool {
    m.faces.iter().all(|(_, n, _)| n.abs().max_element() > 1.0 - 1e-6)
}

/// How much of the two members' faces lie against each other: faces facing each other on one
/// plane, the area where they overlap.
fn face_contact(a: &Member, b: &Member) -> f64 {
    const TOL: f64 = 1e-3;
    let mut total = 0.0;
    for (pa, na, _) in &a.faces {
        for (pb, nb, _) in &b.faces {
            if na.dot(*nb) > -1.0 + 1e-6 || pa.is_empty() || pb.is_empty() || (pb[0] - pa[0]).dot(*na).abs() > TOL {
                continue;
            }
            // On the plane, in its own axes.
            let u = na.any_orthonormal_vector();
            let v = na.cross(u);
            let flat = |ps: &[DVec3]| -> Vec<(f64, f64)> { ps.iter().map(|p| (p.dot(u), p.dot(v))).collect() };
            total += area(&clip(&flat(pa), &flat(pb)));
        }
    }
    total
}

/// The part of polygon `subject` inside polygon `window` (Sutherland-Hodgman; the window taken as
/// convex, as boards' faces are).
fn clip(subject: &[(f64, f64)], window: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let signed: f64 = (0..window.len())
        .map(|i| {
            let (a, b) = (window[i], window[(i + 1) % window.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let turn = if signed < 0.0 { -1.0 } else { 1.0 };
    let mut out = subject.to_vec();
    for i in 0..window.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (window[i], window[(i + 1) % window.len()]);
        let side = |p: (f64, f64)| turn * ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0));
        let input = std::mem::take(&mut out);
        for k in 0..input.len() {
            let (p, q) = (input[k], input[(k + 1) % input.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
            }
        }
    }
    out
}

/// The joints between two members, as indices into [`Scene::joints`] (indices, so a step can
/// gather them from several pairs without saying one twice).
fn joints_between(scene: &Scene, a: &Member, b: &Member) -> Vec<usize> {
    // Joints are kept per design, so copies share them: only those with a cut where these two
    // meet count (a drawer of copies dovetailed at one corner isn't joined at the next).
    const TOL: f64 = 1e-3;
    let meeting = (a.lo.max(b.lo) - DVec3::splat(TOL), a.hi.min(b.hi) + DVec3::splat(TOL));
    let here = |j: &Joint| {
        j.ops.is_empty()
            || j.ops.iter().any(|op| {
                let (lo, hi) = (meeting.0 - DVec3::splat(op.distance.abs()), meeting.1 + DVec3::splat(op.distance.abs()));
                a.places
                    .iter()
                    .chain(&b.places)
                    .filter(|(d, _)| *d == op.part)
                    .any(|(_, place)| op.points.iter().map(|p| place.transform_point3(*p)).any(|p| p.cmpge(lo).all() && p.cmple(hi).all()))
            })
    };
    scene
        .joints
        .iter()
        .enumerate()
        .filter(|(_, j)| {
            (a.definitions.contains(&j.cut) && b.definitions.contains(&j.into)) || (b.definitions.contains(&j.cut) && a.definitions.contains(&j.into))
        })
        .filter(|(_, j)| here(j))
        .map(|(n, _)| n)
        .collect()
}

/// The kinds of joint between two members, each once, for a step's wording. `None` is a butt
/// joint, which is no `JointKind` because nobody made one: it is what two parts that merely touch
/// are taken as. Kept as the joint rather than as its words, so the order can still ask whether
/// one is a groove after the words have been translated.
fn kinds_between(scene: &Scene, a: &Member, b: &Member) -> Vec<Option<JointKind>> {
    let mut kinds: Vec<Option<JointKind>> = joints_between(scene, a, b).iter().filter_map(|&n| scene.joints.get(n)).map(|j| Some(j.kind)).collect();
    kinds.sort_unstable_by_key(|k| k.map_or("", JointKind::name));
    kinds.dedup();
    kinds
}

/// The kinds of joint at a step, said inside its sentence: `(dado, groove)`.
fn kinds_said(kinds: &[Option<JointKind>]) -> String {
    kinds.iter().map(|k| k.map_or_else(|| t!("assembly-butt-joint"), JointKind::said_lower)).collect::<Vec<_>>().join(", ")
}

/// The joints a step makes: between what it puts in (`put`) and whatever that lands against,
/// already together (`done`) or going in at the same step (a frame's rail and its two posts go in
/// at once). Each joint once, in the order they were made.
fn joints_at(scene: &Scene, members: &[Member], done: &[bool], put: &[usize]) -> Vec<JointAtStep> {
    let mut found: BTreeSet<usize> = BTreeSet::new();
    for (k, &i) in put.iter().enumerate() {
        for j in 0..members.len() {
            // A pair put in at this same step counts once: from the earlier of the two.
            let also_now = put.iter().position(|&p| p == j).is_some_and(|at| at > k);
            if j != i && (done.get(j).copied().unwrap_or(false) || also_now) {
                found.extend(joints_between(scene, &members[i], &members[j]));
            }
        }
    }
    let mut out: Vec<JointAtStep> = Vec::new();
    for joint in found.into_iter().filter_map(|n| scene.joints.get(n)) {
        // Copies of one design joined the same way read alike: say it once, since the step itself
        // already says how many times to do it.
        let at = joint_at_step(scene, members, joint);
        if !out.contains(&at) {
            out.push(at);
        }
    }
    out
}

/// One joint, said from both sides.
fn joint_at_step(scene: &Scene, members: &[Member], joint: &Joint) -> JointAtStep {
    let [shaped, recess] = cut_names(joint.kind);
    JointAtStep {
        kind: joint.kind.said(),
        detail: joint.detail.clone(),
        parts: vec![cut_on(scene, members, joint, joint.cut, &shaped, joint.kind.lets_in()), cut_on(scene, members, joint, joint.into, &recess, false)],
    }
}

/// What a joint leaves in one of its two parts: the part's letter and name, what is cut there, and
/// where, read from the part's own sheet so the two say the same thing. `to_fit` is the part that
/// is only made to size for the other's recess, which has nothing of its own to place.
fn cut_on(scene: &Scene, members: &[Member], joint: &Joint, part: DefinitionId, cut: &str, to_fit: bool) -> CutOnPart {
    let name = scene.definition(part).map_or_else(|| t!("assembly-another-part"), |d| d.name.clone());
    let (scale, label) = placed(members, part);
    let ops: Vec<JointOp> = joint.ops.iter().filter(|op| op.part == part).cloned().collect();
    let place = if to_fit { None } else { crate::buildsheet::cut_place(scene, part, scale, &ops) };
    CutOnPart { label, part: name, cut: cut.to_owned(), place }
}

/// How much a part is stretched along its own axes where it stands in this assembly (a copy scaled
/// by its placement), and its cut-list letter. The member that is the part itself is preferred over
/// a sub-assembly holding it, since only that one carries the letter.
fn placed(members: &[Member], part: DefinitionId) -> (DVec3, Option<String>) {
    let found = members.iter().filter_map(|m| m.places.iter().find(|(d, _)| *d == part).map(|(_, place)| (m, *place))).min_by_key(|(m, _)| m.places.len());
    match found {
        Some((m, place)) => (DVec3::from_array([0, 1, 2].map(|i| (place.matrix3 * DVec3::AXES[i]).length())), m.label.clone()),
        None => (DVec3::ONE, None),
    }
}

/// What a joint leaves in each of its two parts: in the one shaped to fit, then in the one it goes
/// into. Where the first has nothing cut in it ([`JointKind::lets_in`]), the words say how it is
/// made to fit instead, which is what its sheet says too.
fn cut_names(kind: JointKind) -> [String; 2] {
    let fit = |what: &str| t!("cut-made-to-size", "recess" => what.to_owned());
    match kind {
        JointKind::Dado => [fit(&t!("joint-dado-lower")), t!("joint-dado-lower")],
        JointKind::Groove => [fit(&t!("joint-groove-lower")), t!("joint-groove-lower")],
        JointKind::Rabbet => [fit(&t!("joint-rabbet-lower")), t!("joint-rabbet-lower")],
        JointKind::Notch => [fit(&t!("joint-notch-lower")), t!("joint-notch-lower")],
        JointKind::Mortise => [fit(&t!("joint-mortise-lower")), t!("joint-mortise-lower")],
        JointKind::MortiseAndTenon => [t!("cut-tenon"), t!("joint-mortise-lower")],
        JointKind::Dovetails => [t!("cut-tails"), t!("cut-pins")],
        JointKind::Dowels => [t!("cut-dowel-holes"), t!("cut-dowel-holes")],
        JointKind::Biscuits => [t!("cut-biscuit-slots"), t!("cut-biscuit-slots")],
        JointKind::LooseTenons => [t!("cut-loose-tenon-mortise"), t!("cut-loose-tenon-mortise")],
        JointKind::Splines => [t!("cut-spline-groove"), t!("cut-spline-groove")],
        JointKind::PocketScrews => [t!("cut-pocket-holes"), t!("cut-where-screws-land")],
        JointKind::BoxJoint => [t!("cut-fingers"), t!("cut-fingers")],
        JointKind::HalfLap => [t!("joint-half-lap-lower"), t!("joint-half-lap-lower")],
    }
}

/// The steps, each with the members it puts in (none for a note or for hardware).
fn steps(scene: &Scene, members: &[Member], loose: &BTreeMap<String, u32>) -> Vec<(String, Vec<usize>)> {
    let n = members.len();
    let joined: Vec<Joined> = (0..n)
        .map(|i| {
            (0..n)
                .filter(|&j| j != i && !members[i].moves && !members[j].moves && touching(&members[i], &members[j]))
                .filter_map(|j| {
                    let kinds = kinds_between(scene, &members[i], &members[j]);
                    (!kinds.is_empty()).then_some((j, kinds))
                })
                .collect()
        })
        .collect();
    // No joints made at all: parts that touch are taken as butt-joined, glued and screwed, so there's
    // still an order to put them together in (a wide solid top resting on them is still fastened
    // so it can move, below).
    let unjoined = joined.iter().all(|j| j.is_empty());
    let joined: Vec<Joined> = if unjoined {
        // A top: wide, lying flat (thin up and down), on the other.
        let rests = |a: &Member, b: &Member| {
            let size = a.hi - a.lo;
            a.wide_solid && size.z < size.x.min(size.y) && a.lo.z >= b.hi.z - 1e-3
        };
        (0..n)
            .map(|i| {
                (0..n)
                    .filter(|&j| j != i && !members[i].moves && !members[j].moves && touching(&members[i], &members[j]))
                    .filter(|&j| contact(&members[i], &members[j]) > 1e-6 && !rests(&members[i], &members[j]) && !rests(&members[j], &members[i]))
                    .map(|j| (j, vec![None]))
                    .collect()
            })
            .collect()
    } else {
        joined
    };
    // Panels held in grooves (a drawer bottom, a door panel): slid in without glue as the last part
    // around them goes on, not glued up.
    let panel = |i: usize| joined[i].len() >= 2 && joined[i].iter().all(|(_, kinds)| kinds.iter().all(|k| *k == Some(JointKind::Groove)));
    let panels: Vec<(usize, Vec<usize>)> = (0..n).filter(|&i| panel(i)).map(|i| (i, joined[i].iter().map(|(j, _)| *j).collect())).collect();
    let joined: Vec<Joined> = (0..n).map(|i| if panel(i) { Vec::new() } else { joined[i].iter().filter(|(j, _)| !panel(*j)).cloned().collect() }).collect();
    let mut steps = Vec::new();
    let mut done = vec![false; n];
    if unjoined && joined.iter().any(|j| !j.is_empty()) {
        steps.push((t!("assembly-no-joints-yet"), Vec::new()));
    }
    // Frames first, as a table is glued up: rails that each join two posts (not joined to each
    // other), every post once; the longest such rails, each glued up with its two posts.
    if let Some(rails) = frames(members, &joined) {
        let first = rails[0];
        let same = rails.iter().all(|&r| members[r].name == members[first].name)
            && rails.iter().flat_map(|&r| joined[r].iter().map(|(p, _)| members[*p].name.clone())).collect::<BTreeSet<_>>().len() == 1;
        for (k, &r) in rails.iter().enumerate() {
            if same && k > 0 {
                break;
            }
            let posts: Vec<String> = joined[r].iter().map(|(p, kinds)| format!("{} ({})", members[*p].name, kinds_said(kinds))).collect();
            let make = if same && rails.len() > 1 { format!(" {}", t!("assembly-make-n", "count" => rails.len())) } else { String::new() };
            // "Make 2": every frame goes in at this step.
            let frames: Vec<usize> = if same { rails.clone() } else { vec![r] };
            let put: Vec<usize> = frames.iter().flat_map(|&r| std::iter::once(r).chain(joined[r].iter().map(|(p, _)| *p))).collect();
            steps.push((format!("{}{make}", t!("assembly-glue-frame", "rail" => members[r].name.as_str(), "posts" => both(&posts))), put));
        }
        for &r in &rails {
            done[r] = true;
            for (p, _) in &joined[r] {
                done[*p] = true;
            }
        }
        if (0..n).any(|i| !done[i] && joined[i].iter().any(|(j, _)| done[*j])) {
            steps.push((t!("assembly-join-frames"), Vec::new()));
        }
    }
    // Then grow from the most-joined part, adding the part joined most to what's together.
    loop {
        if !done.iter().any(|d| *d) || !(0..n).any(|i| !done[i] && joined[i].iter().any(|(j, _)| done[*j])) {
            let Some(start) = (0..n).filter(|&i| !done[i] && !joined[i].is_empty()).max_by_key(|&i| joined[i].len()) else { break };
            done[start] = true;
            let key = if done.iter().filter(|d| **d).count() == 1 { "assembly-start-with" } else { "assembly-separately-start-with" };
            steps.push((woodsketch_i18n::text_with(key, &[("part", woodsketch_i18n::Arg::from(members[start].name.as_str()))]), vec![start]));
        }
        loop {
            // Next, a part joined to what's together: the simplest first (fewest joins in all: shelves
            // into one side before the other side goes on), then the one joined most to what's together.
            let next = (0..n)
                .filter(|&i| !done[i])
                .map(|i| {
                    let to_done = joined[i].iter().filter(|(j, _)| done[*j]).count() as i64;
                    let to_rest = joined[i].len() as i64 - to_done;
                    (i, to_done, to_done - to_rest, -(joined[i].len() as i64))
                })
                .filter(|(_, to_done, _, _)| *to_done > 0)
                .max_by_key(|(i, _, score, fewer)| (*fewer, *score, -(*i as i64)));
            let Some((i, _, _, _)) = next else { break };
            // A panel goes in before the last part around it.
            for (p, around) in &panels {
                if !done[*p] && around.contains(&i) && around.iter().filter(|j| !done[**j]).count() == 1 {
                    done[*p] = true;
                    steps.push((t!("assembly-slide-panel", "part" => members[*p].name.as_str()), vec![*p]));
                }
            }
            done[i] = true;
            let to: Vec<String> =
                joined[i].iter().filter(|(j, _)| done[*j] && *j != i).map(|(j, kinds)| format!("{} ({})", members[*j].name, kinds_said(kinds))).collect();
            // Butt joints: where the screws go.
            let screws: Vec<String> =
                joined[i].iter().filter(|(j, kinds)| done[*j] && kinds.contains(&None)).map(|(j, _)| butt(&members[i], &members[*j])).collect();
            let screws = if screws.is_empty() { String::new() } else { format!(" {}", screws.join(" ")) };
            steps.push((format!("{}{screws}", t!("assembly-glue-to", "part" => members[i].name.as_str(), "to" => both(&to))), vec![i]));
        }
        if !(0..n).any(|i| !done[i] && !joined[i].is_empty()) {
            break;
        }
    }
    // The same step twice in a row (both side aprons): once, said twice.
    steps = merge(std::mem::take(&mut steps));
    if steps.is_empty() && n > 0 {
        steps.push((t!("assembly-nothing-joined"), Vec::new()));
    }
    // Once the glue's dry: hardware on the glued-up parts (slides on a drawer box's sides).
    for (i, m) in members.iter().enumerate() {
        if done[i] && !m.moves && !m.hardware.is_empty() {
            steps.push((mount(m), Vec::new()));
        }
    }
    // Parts that only touch: fastened (a solid top so it can move), then drawers and doors.
    for (i, m) in members.iter().enumerate() {
        if done[i] || m.moves {
            continue;
        }
        // Fastened to what it bears on: the parts it touches over the most area (a top to its
        // aprons, not the tops of its legs; a drawer front to the box's front, not its sides' ends).
        let touches: Vec<(usize, f64)> = (0..n).filter(|&j| j != i && done[j] && touching(m, &members[j])).map(|j| (j, contact(m, &members[j]))).collect();
        let most = touches.iter().map(|(_, a)| *a).fold(0.0, f64::max);
        let bears: Vec<usize> = touches.iter().filter(|(_, a)| *a >= most * 0.5).map(|(j, _)| *j).collect();
        let against = counted(&bears.iter().map(|&j| members[j].name.clone()).collect::<Vec<_>>());
        let on_top = bears.iter().all(|&j| m.lo.z >= members[j].hi.z - 1e-3);
        if against.is_empty() {
            continue;
        }
        done[i] = true;
        let key = if m.wide_solid && on_top { "assembly-fasten-to-move" } else { "assembly-fasten" };
        let step =
            woodsketch_i18n::text_with(key, &[("part", woodsketch_i18n::Arg::from(m.name.as_str())), ("to", woodsketch_i18n::Arg::from(list(&against)))]);
        steps.push((step, vec![i]));
        if !m.hardware.is_empty() {
            steps.push((mount(m), Vec::new()));
        }
    }
    for (i, m) in members.iter().enumerate().filter(|(_, m)| m.moves) {
        let door = m.name.to_lowercase().contains("door");
        let key = if door { "assembly-hang-door" } else { "assembly-fit-drawer" };
        let with = if m.hardware.is_empty() { String::new() } else { format!(": {}", pieces(&m.hardware)) };
        let step = woodsketch_i18n::text_with(key, &[("part", woodsketch_i18n::Arg::from(m.name.as_str())), ("with", woodsketch_i18n::Arg::from(with))]);
        steps.push((step, vec![i]));
    }
    // The same step twice in a row (both doors hung): once, said twice.
    steps = merge(std::mem::take(&mut steps));
    for (i, m) in members.iter().enumerate() {
        if !done[i] && !m.moves {
            steps.push((t!("assembly-place-loose", "part" => m.name.as_str()), vec![i]));
            if !m.hardware.is_empty() {
                steps.push((mount(m), Vec::new()));
            }
        }
    }
    // Hardware that touches nothing here.
    if !loose.is_empty() {
        steps.push((t!("assembly-install-hardware", "pieces" => pieces(loose)), Vec::new()));
    }
    steps
}

/// How a butt joint between `a` and `b` is fastened, from which faces meet: screwed through the
/// one whose face lies against the other's end or edge, clamped when they meet face to face, pocket
/// screws when an end or edge meets an edge.
fn butt(a: &Member, b: &Member) -> String {
    let overlap = a.hi.min(b.hi) - a.lo.max(b.lo);
    // The axis they meet across: where their boxes overlap least.
    let axis = (0..3).min_by(|&x, &y| overlap[x].total_cmp(&overlap[y])).unwrap_or(2);
    let size = |m: &Member| m.hi - m.lo;
    let thinnest = |m: &Member| (0..3).min_by(|&x, &y| size(m)[x].total_cmp(&size(m)[y])).unwrap_or(2);
    let longest = |m: &Member| (0..3).max_by(|&x, &y| size(m)[x].total_cmp(&size(m)[y])).unwrap_or(0);
    let grain = |m: &Member| if longest(m) == axis { t!("assembly-its-end") } else { t!("assembly-its-edge") };
    match (thinnest(a) == axis, thinnest(b) == axis) {
        (true, true) => t!("assembly-clamp-faces"),
        (true, false) => t!("assembly-screw-through", "through" => a.name.as_str(), "into" => b.name.as_str(), "side" => grain(b)),
        (false, true) => t!("assembly-screw-through", "through" => b.name.as_str(), "into" => a.name.as_str(), "side" => grain(a)),
        (false, false) => t!("assembly-pocket-screw", "part" => a.name.as_str(), "to" => b.name.as_str()),
    }
}

/// The same step twice in a row (both side aprons): once, said twice, putting in both.
fn merge(steps: Vec<(String, Vec<usize>)>) -> Vec<(String, Vec<usize>)> {
    let mut merged: Vec<(String, usize, Vec<usize>)> = Vec::new();
    for (step, put) in steps {
        match merged.last_mut() {
            Some((last, count, all)) if *last == step && !step.ends_with(':') => {
                *count += 1;
                all.extend(put);
            }
            _ => merged.push((step, 1, put)),
        }
    }
    merged
        .into_iter()
        .map(|(step, count, put)| (if count > 1 { format!("{step} {}", t!("assembly-do-n-times", "count" => count)) } else { step }, put))
        .collect()
}

/// `Mount 2 × Bar pull, 5" on E (Drawer front).`; hardware on several parts names them all: `Mount
/// 1 × 18" side-mount drawer slides (pair) on both J (Drawer box side).`
fn mount(m: &Member) -> String {
    let mut by_place: Vec<(String, BTreeMap<String, u32>)> = Vec::new();
    for (piece, count) in &m.hardware {
        let mut on = vec![m.name.clone()];
        on.extend(m.also_on.get(piece).cloned().unwrap_or_default());
        let on = if on.len() == 2 { both(&on) } else { list(&counted(&on)) };
        match by_place.iter_mut().find(|(o, _)| *o == on) {
            Some((_, pieces)) => {
                pieces.insert(piece.clone(), *count);
            }
            None => by_place.push((on, BTreeMap::from([(piece.clone(), *count)]))),
        }
    }
    by_place.iter().map(|(on, hardware)| t!("assembly-mount", "pieces" => pieces(hardware), "on" => on.as_str())).collect::<Vec<_>>().join(" ")
}

/// `2 × Concealed hinge (35 mm cup) and 1 × Knob`.
fn pieces(hardware: &BTreeMap<String, u32>) -> String {
    list(&hardware.iter().map(|(name, count)| format!("{count} × {name}")).collect::<Vec<_>>())
}

/// Rails for frames: members joined to exactly two others that aren't joined to each other, all
/// alike (one name), between them using every post once, at least two posts; the longest such.
/// Which other members a member is joined to, and with what: `None` for a butt joint, there
/// being no joint in the drawing to name.
type Joined = Vec<(usize, Vec<Option<JointKind>>)>;

fn frames(members: &[Member], joined: &[Joined]) -> Option<Vec<usize>> {
    let n = members.len();
    let length = |i: usize| (members[i].hi - members[i].lo).max_element();
    let is_rail = |i: usize| {
        joined[i].len() == 2 && {
            let (a, b) = (joined[i][0].0, joined[i][1].0);
            !joined[a].iter().any(|(j, _)| *j == b)
        }
    };
    let mut names: Vec<String> = (0..n).filter(|&i| is_rail(i)).map(|i| members[i].name.clone()).collect();
    names.sort_by(|a, b| {
        let len = |name: &String| (0..n).filter(|&i| &members[i].name == name).map(length).fold(0.0, f64::max);
        len(b).total_cmp(&len(a))
    });
    names.dedup();
    for name in names {
        let rails: Vec<usize> = (0..n).filter(|&i| is_rail(i) && members[i].name == name).collect();
        let posts: Vec<usize> = rails.iter().flat_map(|&r| joined[r].iter().map(|(p, _)| *p)).collect();
        let distinct: BTreeSet<usize> = posts.iter().copied().collect();
        if rails.len() >= 2 && distinct.len() == posts.len() && !distinct.iter().any(|p| rails.contains(p)) {
            return Some(rails);
        }
    }
    None
}

/// Names with repeats counted: `A (Leg) ×2`.
fn counted(names: &[String]) -> Vec<String> {
    let mut seen: Vec<(String, usize)> = Vec::new();
    for name in names {
        match seen.iter_mut().find(|(n, _)| n == name) {
            Some((_, count)) => *count += 1,
            None => seen.push((name.clone(), 1)),
        }
    }
    seen.into_iter().map(|(name, count)| if count > 1 { format!("{count} × {name}") } else { name }).collect()
}

/// Like [`list`], with two of the same said as `both`: `both A (Leg) (mortise and tenon)`.
fn both(items: &[String]) -> String {
    match items {
        [a, b] if a == b => t!("assembly-both", "what" => a.as_str()),
        _ => list(&counted(items)),
    }
}

/// `a`, `a and b`, `a, b and c`.
fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => t!("assembly-and", "rest" => rest.join(", "), "last" => last.as_str()),
    }
}

/// A face seen in the drawing: its area on the page, its depth (toward the eye) and its outline.
type Seen = (f64, f64, Vec<(f64, f64)>);

/// A label placed beside the drawing: its center, where its leader points, and its text.
type Label<'a> = ((f64, f64), (f64, f64), &'a str, usize);

/// A face to draw: its depth (toward the eye), its points on the page, color and how squarely it faces you.
type Polygon = (f64, Vec<(f64, f64)>, [u8; 3], f64);

/// The assembly drawn from the front-left, above, each member pulled away from the middle.
fn exploded(members: &[Member]) -> String {
    drawing(members, None)
}

/// One step's picture: what's together already (`done`) in gray, in place, and what the step puts
/// in (`put`) in its colors, pulled out from it and labeled.
fn step_picture(members: &[Member], done: &[bool], put: &[usize]) -> String {
    drawing(members, Some((done, put)))
}

/// The exploded drawing ([`exploded`]), or one step of it ([`step_picture`]).
fn drawing(members: &[Member], step: Option<(&[bool], &[usize])>) -> String {
    // Looking from front-left, above (the Iso view's direction).
    let toward_eye = DVec3::new(-0.433, -0.75, 0.5).normalize();
    let right = DVec3::Z.cross(toward_eye).normalize();
    let up = toward_eye.cross(right);
    let (lo, hi) = members.iter().fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(lo, hi), m| (lo.min(m.lo), hi.max(m.hi)));
    let middle = (lo + hi) / 2.0;
    let mut polygons: Vec<Polygon> = Vec::new();
    // Each member's label and where its leader points: the middle of its biggest face toward you.
    let mut labels: Vec<((f64, f64), String, bool, usize)> = Vec::new();
    let mut candidates = Vec::new();
    // Every face drawn, by the member it's on, for leaders to keep clear of.
    let mut outlines: Vec<(usize, Vec<(f64, f64)>)> = Vec::new();
    let project = |p: DVec3| (p.dot(right), -p.dot(up));
    // A step: what's together already, and where it is.
    let together = step.map(|(done, _)| {
        let shown: Vec<&Member> = members.iter().enumerate().filter(|(i, _)| done[*i]).map(|(_, m)| m).collect();
        shown.iter().fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(lo, hi), m| (lo.min(m.lo), hi.max(m.hi)))
    });
    for (index, m) in members.iter().enumerate() {
        let new = step.is_some_and(|(_, put)| put.contains(&index));
        let old = step.is_some_and(|(done, _)| done[index]);
        if step.is_some() && !new && !old {
            continue;
        }
        let center = (m.lo + m.hi) / 2.0;
        let mut shift = (center - middle) * 0.6;
        if step.is_none() {
            // Something resting on top with nothing above it (a table top) lifts well clear.
            let resting = members.iter().any(|o| !std::ptr::eq(o, m) && touching(o, m) && m.lo.z >= o.hi.z - 1e-3);
            let covered = members.iter().any(|o| !std::ptr::eq(o, m) && o.lo.z >= m.hi.z - 1e-3 && touching(o, m));
            if resting && !covered && m.lo.z > middle.z {
                shift.z += 0.4 * (hi.z - lo.z);
            }
        } else if old {
            shift = DVec3::ZERO;
        } else if let Some((tlo, thi)) = together.filter(|(l, h)| l.x <= h.x) {
            // Out the way it goes in (a shelf out along its dados, an apron out of its mortises):
            // the red, green or blue way nothing together is in its path, nearest to away from them,
            // leaning toward the eye; else just away. A fifth of the whole piece's size.
            let away = (center - (tlo + thi) / 2.0).try_normalize().unwrap_or(DVec3::Z);
            let done = step.map_or(&[][..], |(done, _)| done);
            let way = slide_out(m, members.iter().enumerate().filter(|(j, _)| done.get(*j).copied().unwrap_or(false)).map(|(_, o)| o))
                .into_iter()
                .max_by(|a, b| (a.dot(away) + 0.1 * a.dot(toward_eye)).total_cmp(&(b.dot(away) + 0.1 * b.dot(toward_eye))))
                .unwrap_or(away);
            shift = way * (hi - lo).length() * 0.2;
        } else {
            shift = DVec3::ZERO;
        }
        // What's labeled, and how it's colored: a step's parts already together are gray.
        let labeled = step.is_none() || new;
        let owner = if labeled { candidates.len() } else { usize::MAX };
        let mut faces: Vec<Seen> = Vec::new();
        for (points, normal, color) in &m.faces {
            let facing = normal.dot(toward_eye);
            if facing <= 1e-6 {
                continue;
            }
            let moved: Vec<DVec3> = points.iter().map(|p| *p + shift).collect();
            let depth = moved.iter().map(|p| p.dot(toward_eye)).sum::<f64>() / moved.len() as f64;
            let flat: Vec<(f64, f64)> = moved.iter().map(|p| project(*p)).collect();
            faces.push((area(&flat), depth, flat.clone()));
            outlines.push((owner, flat.clone()));
            polygons.push((depth, flat, if old { [210, 210, 210] } else { *color }, facing));
        }
        faces.sort_by(|a, b| b.0.total_cmp(&a.0));
        // A part by its cut-list letter; a drawer or door by its name.
        let tag = m.label.clone().unwrap_or_else(|| m.name.clone());
        if labeled {
            candidates.push((faces, tag, project(center + shift)));
        }
    }
    polygons.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (_, points, _, _) in &polygons {
        for &(x, y) in points {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if !x0.is_finite() {
        return String::new();
    }
    let span = (x1 - x0).max(y1 - y0);
    let stroke = span / 600.0;
    // Labels the same size on the page in a step's smaller picture.
    let size = span / if step.is_some() { 18.0 } else { 40.0 };
    // Labels in a column either side of the drawing, in the order of what they point at, with a
    // leader line to it.
    let gap = 2.0 * size;
    let middle_x = (x0 + x1) / 2.0;
    let width = |tag: &str| if tag.chars().count() <= 2 { 1.8 * size } else { 0.6 * size * tag.chars().count() as f64 + size };
    // Each leader points at a spot you can see on its member (the middle of a face, or partway
    // toward a corner, not covered there by something nearer), from the column on one side; the
    // spot and side whose leader crosses the fewest other members, the biggest face first.
    let crossings = |owner: usize, from: (f64, f64), to: (f64, f64)| -> usize {
        let mut hit: Vec<usize> = Vec::new();
        for k in 1..24 {
            let t = f64::from(k) / 24.0;
            let p = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            for (o, outline) in &outlines {
                if *o != owner && !hit.contains(o) && inside(outline, p) {
                    hit.push(*o);
                }
            }
        }
        hit.len()
    };
    for (owner, (faces, tag, fallback)) in candidates.into_iter().enumerate() {
        let spots: Vec<(f64, f64)> = faces
            .iter()
            .flat_map(|(_, depth, outline)| {
                let n = outline.len() as f64;
                let middle = (outline.iter().map(|p| p.0).sum::<f64>() / n, outline.iter().map(|p| p.1).sum::<f64>() / n);
                std::iter::once(middle)
                    .chain(outline.iter().map(move |c| (middle.0 + (c.0 - middle.0) * 0.6, middle.1 + (c.1 - middle.1) * 0.6)))
                    .filter(|&p| inside(outline, p) && !polygons.iter().any(|(d, other, _, _)| *d > depth + 1e-6 && inside(other, p)))
                    .collect::<Vec<_>>()
            })
            .collect();
        let best = spots.iter().enumerate().flat_map(|(rank, &spot)| [true, false].map(|left| (rank, spot, left))).min_by_key(|&(rank, spot, left)| {
            let edge = if left { x0 } else { x1 };
            // Fewest crossings; then the nearer side; then the biggest face.
            (crossings(owner, (edge, spot.1), spot), (spot.0 < middle_x) != left, rank)
        });
        let (spot, left) = best.map_or((fallback, fallback.0 < middle_x), |(_, spot, left)| (spot, left));
        labels.push((spot, tag, left, owner));
    }
    let mut placed: Vec<Label> = Vec::new();
    let (mut bx0, mut by0, mut bx1, mut by1) = (x0, y0, x1, y1);
    for left in [true, false] {
        let mut side: Vec<&((f64, f64), String, bool, usize)> = labels.iter().filter(|(_, _, l, _)| *l == left).collect();
        side.sort_by(|a, b| a.0.1.total_cmp(&b.0.1));
        let mut next = f64::NEG_INFINITY;
        for (anchor, tag, _, owner) in side {
            let y = anchor.1.max(next);
            next = y + 2.2 * size;
            let w = width(tag);
            let x = if left { x0 - gap - w / 2.0 } else { x1 + gap + w / 2.0 };
            bx0 = bx0.min(x - w / 2.0);
            bx1 = bx1.max(x + w / 2.0);
            by0 = by0.min(y - size);
            by1 = by1.max(y + size);
            placed.push(((x, y), *anchor, tag, *owner));
        }
    }
    let pad = 0.03 * span;
    let (w, h) = (bx1 - bx0 + 2.0 * pad, by1 - by0 + 2.0 * pad);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{:.3} {:.3} {w:.3} {h:.3}" width="{size}" style="max-height:{size}px">"#,
        bx0 - pad,
        by0 - pad,
        size = if step.is_some() { 280 } else { 640 }
    );
    for (_, points, [r, g, b], facing) in &polygons {
        // Lit from the eye: faces turned away are darker.
        let shade = 0.72 + 0.28 * facing;
        let c = |v: u8| ((f64::from(v) * 0.8 + 255.0 * 0.2) * shade).clamp(0.0, 255.0) as u8;
        let path: Vec<String> = points.iter().map(|(x, y)| format!("{x:.3},{y:.3}")).collect();
        let _ = write!(
            svg,
            r##"<polygon points="{}" fill="rgb({},{},{})" stroke="#333" stroke-width="{stroke:.4}" stroke-linejoin="round"/>"##,
            path.join(" "),
            c(*r),
            c(*g),
            c(*b)
        );
    }
    for ((x, y), (ax, ay), tag, owner) in placed {
        let w = width(tag);
        let from = if x < middle_x { x + w / 2.0 } else { x - w / 2.0 };
        // Straight to its spot, unless a bend crosses fewer parts: across then down to it, down the
        // side first (clear of the drawing) then across, or over the top or under the bottom.
        let route = |points: &[(f64, f64)]| -> usize { points.windows(2).map(|w| crossings(owner, w[0], w[1])).sum() };
        let straight = vec![(from, y), (ax, ay)];
        let (above, below) = (y0 - 1.5 * size, y1 + 1.5 * size);
        let path = [
            vec![(from, y), (ax, y), (ax, ay)],
            vec![(from, y), (from, ay), (ax, ay)],
            vec![(from, y), (from, above), (ax, above), (ax, ay)],
            vec![(from, y), (from, below), (ax, below), (ax, ay)],
        ]
        .into_iter()
        .map(|p| (route(&p), p))
        .filter(|(n, _)| *n < route(&straight))
        .min_by_key(|(n, _)| *n)
        .map_or(straight, |(_, p)| p);
        let points: Vec<String> = path.iter().map(|(px, py)| format!("{px:.3},{py:.3}")).collect();
        let _ = write!(
            svg,
            r##"<g class="leader"><polyline points="{}" fill="none" stroke="#222" stroke-width="{:.4}"/><circle cx="{ax:.3}" cy="{ay:.3}" r="{:.3}" fill="#222"/></g>"##,
            points.join(" "),
            stroke * 1.2,
            size * 0.18
        );
        if tag.chars().count() <= 2 {
            let _ = write!(svg, r##"<circle cx="{x:.3}" cy="{y:.3}" r="{:.3}" fill="white" stroke="#222" stroke-width="{stroke:.4}"/>"##, size * 0.9);
        } else {
            let _ = write!(
                svg,
                r##"<rect x="{:.3}" y="{:.3}" width="{w:.3}" height="{:.3}" rx="{:.3}" fill="white" stroke="#222" stroke-width="{stroke:.4}"/>"##,
                x - w / 2.0,
                y - 0.9 * size,
                1.8 * size,
                0.4 * size
            );
        }
        let _ = write!(
            svg,
            r#"<text x="{x:.3}" y="{:.3}" style="font: bold {size:.3}px sans-serif" text-anchor="middle">{}</text>"#,
            y + size * 0.35,
            crate::buildsheet::esc(tag)
        );
    }
    svg.push_str("</svg>");
    svg
}

/// Whether `p` is inside a flat polygon on the page (even-odd).
fn inside(polygon: &[(f64, f64)], p: (f64, f64)) -> bool {
    let n = polygon.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            inside = !inside;
        }
    }
    inside
}

/// The area of a flat polygon on the page.
fn area(points: &[(f64, f64)]) -> f64 {
    let n = points.len();
    (0..n).map(|i| points[i].0 * points[(i + 1) % n].1 - points[(i + 1) % n].0 * points[i].1).sum::<f64>().abs() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;
    use crate::template::{Cabinet, Fill, Table, Template};

    /// An assembly's steps as one block of text, to read what it says.
    fn script(assembly: &Assembly) -> String {
        assembly.steps.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    /// Every joint named at any step of an assembly.
    fn at_steps(assembly: &Assembly) -> Vec<&JointAtStep> {
        assembly.steps.iter().flat_map(|s| &s.joints).collect()
    }

    /// A member made of one face (its loop and front) and the box given.
    fn member(points: &[DVec3], normal: DVec3, lo: DVec3, hi: DVec3) -> Member {
        let mut m = Member::new("Part".into(), false);
        m.faces.push((points.to_vec(), normal, [0, 0, 0]));
        (m.lo, m.hi) = (lo, hi);
        m
    }

    #[test]
    fn at_an_angle_parts_touch_only_where_their_faces_meet() {
        // A 4x4 square facing up at z = 1 and, below it, a 2x2 square facing down, half under it.
        let up = member(
            &[DVec3::new(0.0, 0.0, 1.0), DVec3::new(4.0, 0.0, 1.0), DVec3::new(4.0, 4.0, 1.0), DVec3::new(0.0, 4.0, 1.0)],
            DVec3::Z,
            DVec3::ZERO,
            DVec3::new(4.0, 4.0, 1.0),
        );
        let down = member(
            &[DVec3::new(3.0, 1.0, 1.0), DVec3::new(3.0, 3.0, 1.0), DVec3::new(5.0, 3.0, 1.0), DVec3::new(5.0, 1.0, 1.0)],
            -DVec3::Z,
            DVec3::new(3.0, 1.0, 1.0),
            DVec3::new(5.0, 3.0, 2.0),
        );
        assert!((face_contact(&up, &down) - 2.0).abs() < 1e-9, "1 x 2 of them meet");
        // A brace at 45 degrees: its box takes in the corner, but its face is clear of the first.
        let d = std::f64::consts::FRAC_1_SQRT_2;
        let brace = member(
            &[DVec3::new(1.0, 0.0, 3.0), DVec3::new(1.0, 4.0, 3.0), DVec3::new(3.0, 4.0, 1.5), DVec3::new(3.0, 0.0, 1.5)],
            DVec3::new(-d, 0.0, -d),
            DVec3::new(1.0, 0.0, 0.5),
            DVec3::new(3.0, 4.0, 3.0),
        );
        assert!(!square(&brace));
        assert!(!touching(&up, &brace), "boxes overlap, faces don't meet");
        assert!(touching(&up, &down));
    }

    #[test]
    fn a_shelf_slides_out_along_its_dados() {
        let part = |lo: DVec3, hi: DVec3| {
            let mut m = Member::new("Part".into(), false);
            (m.lo, m.hi) = (lo, hi);
            m
        };
        // Two sides 3/4" thick, 11 1/4" deep, 30" tall; a shelf let 1/4" into each.
        let left = part(DVec3::ZERO, DVec3::new(0.75, 11.25, 30.0));
        let right = part(DVec3::new(20.25, 0.0, 0.0), DVec3::new(21.0, 11.25, 30.0));
        let shelf = part(DVec3::new(0.5, 0.0, 12.0), DVec3::new(20.5, 11.25, 12.75));
        let both = slide_out(&shelf, [&left, &right].into_iter());
        assert_eq!(both, vec![DVec3::Y, -DVec3::Y], "front or back, not up, down or sideways");
        // With only the right side on, it also comes off to the left.
        let one = slide_out(&shelf, [&right].into_iter());
        assert!(one.contains(&-DVec3::X) && !one.contains(&DVec3::X), "{one:?}");
    }

    #[test]
    fn a_brace_slides_out_along_its_own_length() {
        // A box from its center, its axes and half sizes, with its six faces.
        let block = |center: DVec3, axes: [DVec3; 3], half: [f64; 3]| {
            let mut m = Member::new("Part".into(), false);
            for k in 0..3 {
                for sign in [1.0, -1.0] {
                    let (n, u, v) = (axes[k] * sign, axes[(k + 1) % 3], axes[(k + 2) % 3]);
                    let c = center + n * half[k];
                    let (hu, hv) = (half[(k + 1) % 3], half[(k + 2) % 3]);
                    let points = vec![c - u * hu - v * hv, c + u * hu - v * hv, c + u * hu + v * hv, c - u * hu + v * hv];
                    m.faces.push((points, n, [200, 150, 100]));
                }
            }
            let all: Vec<DVec3> = m.faces.iter().flat_map(|f| f.0.clone()).collect();
            (m.lo, m.hi) = all.iter().fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            m
        };
        let d = std::f64::consts::FRAC_1_SQRT_2;
        let (along, across) = (DVec3::new(d, 0.0, d), DVec3::new(-d, 0.0, d));
        let brace = block(DVec3::new(0.0, 0.5, 0.0), [along, across, DVec3::Y], [2.0, 0.5, 0.5]);
        // Blocks all round it, red, green and blue, but none along the brace's own length.
        let world = [DVec3::X, DVec3::Y, DVec3::Z];
        let blocks = [
            block(DVec3::new(10.5, 0.5, 0.0), world, [0.5, 3.0, 2.0]),
            block(DVec3::new(-10.5, 0.5, 0.0), world, [0.5, 3.0, 2.0]),
            block(DVec3::new(0.0, 0.5, 10.5), world, [2.0, 3.0, 0.5]),
            block(DVec3::new(0.0, 0.5, -10.5), world, [2.0, 3.0, 0.5]),
            block(DVec3::new(0.0, 5.5, 0.0), world, [2.0, 0.5, 2.0]),
            block(DVec3::new(0.0, -4.5, 0.0), world, [2.0, 0.5, 2.0]),
        ];
        let free = slide_out(&brace, blocks.iter());
        assert!(world.iter().all(|w| !free.contains(w) && !free.contains(&-*w)), "{free:?}");
        assert!(free.iter().any(|f| (*f - along).length() < 1e-9) && free.iter().any(|f| (*f + along).length() < 1e-9), "{free:?}");
    }

    #[test]
    fn a_leader_bends_around_parts_in_its_way() {
        // A short block between two tall walls, all facing the eye: from either side, a straight
        // leader to the block crosses a wall.
        let toward_eye = DVec3::new(-0.433, -0.75, 0.5).normalize();
        let slab = |x0: f64, x1: f64, z0: f64, z1: f64| {
            let r = DVec3::Z.cross(toward_eye).normalize();
            let u = toward_eye.cross(r);
            let points: Vec<DVec3> = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)].iter().map(|&(a, b)| r * a + u * b).collect();
            let mut m = Member::new("Part".into(), false);
            m.faces.push((points.clone(), toward_eye, [200, 150, 100]));
            (m.lo, m.hi) = points.iter().fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            m
        };
        let mut members = vec![slab(-10.0, -6.0, -20.0, 20.0), slab(-1.0, 1.0, -1.0, 1.0), slab(6.0, 10.0, -20.0, 20.0)];
        for (k, m) in members.iter_mut().enumerate() {
            m.label = Some(["A", "B", "C"][k].to_owned());
        }
        let svg = drawing(&members, None);
        // B's leader: the one ending at its middle (x = 0).
        let leaders: Vec<&str> = svg.split("<polyline points=\"").skip(1).map(|l| &l[..l.find('"').unwrap()]).collect();
        let b = leaders.iter().find(|l| l.rsplit(' ').next().is_some_and(|p| p.starts_with("0.000,") || p.starts_with("-0.000,"))).expect("B's leader");
        assert!(b.split(' ').count() > 2, "bent, not straight through a wall: {b}");
    }

    #[test]
    fn parts_with_no_joints_made_go_together_as_butt_joints() {
        use crate::board::Board;
        let mut doc = Document::default();
        let pine = doc.add_preset(crate::library::LIBRARY.iter().find(|p| p.name == "Pine").unwrap());
        let mut part = |name: &str, origin: DVec3, length_dir: DVec3, width_dir: DVec3, size: [f64; 3]| {
            let id = doc.add_board(&Board { origin, length_dir, width_dir, length: size[0], width: size[1], thickness: size[2] }, Some(pine)).unwrap();
            doc.rename_instance(id, name);
        };
        // A box: a bottom with a side standing on each end, butted, nothing joined.
        part("Bottom", DVec3::ZERO, DVec3::X, DVec3::Y, [12.0, 6.0, 0.75]);
        part("Side", DVec3::new(0.75, 0.0, 0.75), DVec3::Z, DVec3::Y, [8.0, 6.0, 0.75]);
        part("Side", DVec3::new(12.0, 0.0, 0.75), DVec3::Z, DVec3::Y, [8.0, 6.0, 0.75]);
        let list = crate::cutlist::cut_list(doc.scene());
        let all = assemblies(doc.scene(), &list);
        let last = all.last().unwrap();
        let text = script(last);
        assert!(at_steps(last).is_empty(), "nothing is jointed, so no joint sizes to give");
        assert!(text.contains("butt-joined"), "says what it assumes: {text}");
        assert!(text.contains("(butt joint).") && text.contains("Start with"), "an order: {text}");
        assert!(text.contains("Screw through A (Bottom) into B (Side)'s end"), "up through the bottom into the sides' end grain: {text}");
        assert!(!text.contains("Nothing here is joined yet") && !text.contains("Fasten"), "both sides glued: {text}");
    }

    #[test]
    fn a_table_glues_up_legs_and_aprons_then_fastens_its_top() {
        let mut doc = Document::default();
        let cherry = doc.add_preset(crate::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        doc.add_template(&Template::Table(Table::default()), Some(cherry)).unwrap();
        let list = crate::cutlist::cut_list(doc.scene());
        let all = assemblies(doc.scene(), &list);
        let table = all.iter().find(|a| a.name == "Table").expect("the table");
        let text = script(table);
        assert!(
            table.steps[0].text.starts_with("Glue up a frame") && table.steps[0].text.contains("Make 2"),
            "two frames of a long apron between two legs first\n{text}"
        );
        assert!(text.contains("Join the frames") && text.contains("Side apron") && text.contains("Do this 2 times"), "{text}");
        assert!(text.contains("mortise and tenon"), "{text}");
        assert!(text.contains("Fasten") && text.contains("Table top") && text.contains("move across its grain"), "the top goes on last, free to move\n{text}");
        assert!(table.svg.starts_with("<svg") && table.svg.contains("<polygon"), "an exploded drawing");
    }

    #[test]
    fn a_step_marks_out_the_dado_it_cuts_and_says_the_shelf_only_fits_it() {
        use crate::board::Board;
        use crate::part::{PartAxis, Side};
        let mut doc = Document::default();
        let oak = doc.add_preset(crate::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        let mut board = |origin: DVec3, length_dir: DVec3, width_dir: DVec3, [l, w, t]: [f64; 3]| {
            doc.add_board(&Board { origin, length_dir, width_dir, length: l, width: w, thickness: t }, Some(oak)).unwrap()
        };
        let side = board(DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.rename_instance(side, "Side");
        doc.rename_instance(shelf, "Shelf");
        doc.let_in(shelf, side, 0.25).unwrap();
        doc.edit_part(side, |p| {
            p.reference_face = Some(Side { axis: PartAxis::Z, positive: false });
            p.reference_edge = Some(Side { axis: PartAxis::Y, positive: false });
        });
        let list = crate::cutlist::cut_list(doc.scene());
        let all = assemblies(doc.scene(), &list);
        let joints = at_steps(all.last().expect("the case"));
        assert_eq!(joints.len(), 1, "one joint, at the step that makes it: {joints:#?}");
        let joint = joints[0];
        assert_eq!((joint.kind.as_str(), joint.detail.as_str()), ("Dado", "1/4\" deep"));
        // The shelf is sized for the dado, so it has nothing of its own to mark out.
        let [fits, cut] = [&joint.parts[0], &joint.parts[1]];
        assert_eq!((fits.part.as_str(), fits.cut.as_str(), &fits.place), ("Shelf", "made to size for the dado", &None));
        // The side's dado, measured off the drawing: 12" up a 30" side, 3/4" for the shelf's
        // thickness, across its full width, 1/4" deep from the face that was picked.
        assert_eq!(cut.part, "Side");
        assert_eq!(cut.cut, "dado");
        assert_eq!(cut.place.as_deref(), Some("12\" from the left end, 3/4\" long; across the full width; 1/4\" deep from the reference face"));
        assert_eq!((fits.label.as_deref(), cut.label.as_deref()), (Some("B"), Some("A")), "each part's cut-list letter");
    }

    #[test]
    fn a_step_gives_both_the_mortise_and_the_tenon_that_goes_in_it() {
        let mut doc = Document::default();
        let cherry = doc.add_preset(crate::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        doc.add_template(&Template::Table(Table::default()), Some(cherry)).unwrap();
        let list = crate::cutlist::cut_list(doc.scene());
        let all = assemblies(doc.scene(), &list);
        let table = all.iter().find(|a| a.name == "Table").expect("the table");
        // The frame step glues an apron between two legs: a tenon at each end of the apron, into a
        // mortise in each leg.
        let frame = &table.steps[0];
        assert!(frame.text.starts_with("Glue up a frame"), "{}", frame.text);
        assert_eq!(frame.joints.len(), 2, "both ends of the apron: {:#?}", frame.joints);
        assert!(frame.joints.iter().all(|j| j.kind == "Mortise and tenon"), "{:#?}", frame.joints);
        let at_end = |end: &str| {
            frame
                .joints
                .iter()
                .find(|j| j.parts.iter().any(|p| p.cut == "tenon" && p.place.as_deref().is_some_and(|w| w.starts_with(&format!("at the {end} end")))))
                .unwrap_or_else(|| panic!("the {end}-hand joint: {:#?}", frame.joints))
        };
        let joint = at_end("left");
        let tenon = joint.parts.iter().find(|p| p.cut == "tenon").expect("the tenon");
        let mortise = joint.parts.iter().find(|p| p.cut == "mortise").expect("the mortise");
        assert_eq!((tenon.part.as_str(), mortise.part.as_str()), ("Front and back apron", "Leg"));
        // Both are placed, which is the whole point: the pair is marked out from the model at the
        // step it is cut, rather than drawn by hand beside it. A 4" x 3/4" apron, 1/4" shoulders
        // all round, into a 1 1/2" square leg 29" long.
        assert_eq!(tenon.place.as_deref(), Some("at the left end, 3/4\" long; 1/4\" from the bottom edge, 3 1/2\" wide; 1/4\" to 1/2\" from the bottom face"));
        assert_eq!(
            mortise.place.as_deref(),
            Some("25 1/2\" from the left end, 3 1/2\" long; 3/4\" in from the other edge; 1/2\" to 3/4\" from the bottom face")
        );
        // And the two agree, which is what the joint being modeled once buys: the mortise is as
        // long as the tenon is wide (3 1/2"), as deep as the tenon is long (3/4", out of the face
        // the apron butts against), and as wide as the tenon is thick (1/4", between 1/2" and
        // 3/4" of the leg). It ends at 29", the leg's top, where the apron sits.
        let mortise = mortise.place.as_deref().expect("the mortise");
        assert!(mortise.contains("3 1/2\" long"), "as long as the tenon is wide: {mortise}");
        assert!(mortise.contains("3/4\" in from the other edge"), "as deep as the tenon is long: {mortise}");
        assert!(mortise.contains("1/2\" to 3/4\" from"), "1/4\" wide, as thick as the tenon: {mortise}");
        // The frame's other end goes into the leg's *other* mortise, since the four legs are
        // turned round the table: one leg takes the front apron in the face the next takes the
        // side apron in. Marking out from the model catches that; drawing it by hand is where it
        // gets missed. Both mortises are at the same height, 3 1/2" long.
        let other = at_end("right").parts.iter().find(|p| p.cut == "mortise").and_then(|p| p.place.clone()).expect("the other mortise");
        assert_ne!(other, mortise, "the apron's two ends are not the same mortise on the leg");
        assert!(other.starts_with("25 1/2\" from the left end, 3 1/2\" long;"), "same height, same length: {other}");
        assert!(other.contains("1/4\" wide; 3/4\" deep from the other face"), "1/4\" x 3/4\", on the leg's other inward face: {other}");
        // Four in all: both ends of the front-and-back apron, and both of the side apron. The
        // step's own wording ("Make 2", "Do this 2 times") covers the copies.
        assert_eq!(table.steps.iter().flat_map(|s| &s.joints).filter(|j| j.kind == "Mortise and tenon").count(), 4, "each end once, not once per leg");
    }

    /// A part's own sheet, cut out of the build-sheet page.
    fn sheet_of<'a>(html: &'a str, part: &str) -> Option<&'a str> {
        let at = html.find(&format!("</span>{part}</h2>"))?;
        let rest = &html[at..];
        Some(&rest[..rest.find("</section>").unwrap_or(rest.len())])
    }

    #[test]
    fn what_a_step_says_to_cut_is_word_for_word_what_the_part_sheet_says() {
        // Why the staged sequence was asked for (#15): a Domino layout drawn by hand beside the
        // model disagreed with it. Every place a step gives is read off the drawing by the same
        // reckoning the part's own sheet uses, so no cut can be told two ways. A table, where
        // every part has a sheet to itself.
        let mut doc = Document::default();
        let cherry = doc.add_preset(crate::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        doc.add_template(&Template::Table(Table::default()), Some(cherry)).unwrap();
        let list = crate::cutlist::cut_list(doc.scene());
        let html = crate::buildsheet::to_html(doc.scene(), &list, "Table");
        let mut checked = 0;
        for assembly in assemblies(doc.scene(), &list) {
            for joint in assembly.steps.iter().flat_map(|s| &s.joints) {
                for part in &joint.parts {
                    let Some(place) = part.place.as_deref() else { continue };
                    let sheet = sheet_of(&html, &part.part).unwrap_or_else(|| panic!("no sheet for {}", part.part));
                    // The sheet lists each place in a sentence, or, where a part has many cuts,
                    // splits it a clause to a cell.
                    let listed = sheet.contains(place);
                    let tabled = place.split("; ").all(|clause| sheet.contains(&format!("<td>{clause}</td>")));
                    assert!(listed || tabled, "{} is placed differently at a step than on its sheet:\n  step: {place}\n  sheet: {sheet}", part.part);
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 8, "both sides of the table's four mortise-and-tenon joints");
    }

    #[test]
    fn a_step_that_makes_a_joint_always_gives_something_to_mark_out() {
        // A cabinet brings dados, rabbets, grooves and a dovetailed drawer. Whatever the joint,
        // the step that makes it has to place it on at least one of the two parts, or there is
        // nothing to mark out and the step is no better than a sentence.
        let mut doc = Document::default();
        let cherry = doc.add_preset(crate::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        let mut c = Cabinet { shelves: 2, depth: 18.0, height: 34.0, ..Default::default() };
        c.fills[0] = Fill::Doors;
        c.fills[2] = Fill::Drawer;
        doc.add_template(&Template::Cabinet(c), Some(cherry)).unwrap();
        let list = crate::cutlist::cut_list(doc.scene());
        let mut kinds: Vec<String> = Vec::new();
        for assembly in assemblies(doc.scene(), &list) {
            for joint in assembly.steps.iter().flat_map(|s| &s.joints) {
                assert_eq!(joint.parts.len(), 2, "both sides of {}: {joint:#?}", joint.kind);
                assert!(joint.parts.iter().any(|p| p.place.is_some()), "{} places nothing: {joint:#?}", joint.kind);
                // A part with no cut of its own says how it is made to fit instead, and never
                // stands there with an empty place and no reason for it.
                for part in &joint.parts {
                    assert!(part.place.is_some() || part.cut.starts_with("made to size for"), "{}: {part:#?}", joint.kind);
                    assert!(!part.part.is_empty() && !part.cut.is_empty(), "{part:#?}");
                }
                kinds.push(joint.kind.clone());
            }
        }
        kinds.sort_unstable();
        kinds.dedup();
        let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
        assert!(kinds.contains(&"Dado") && kinds.contains(&"Rabbet") && kinds.contains(&"Dovetails"), "{kinds:?}");
        // A shelf's dado, measured off the model: a third of the way up a 34" side, 3/4" long for
        // the shelf's thickness, across the full width, 1/4" deep. Which face it is cut in is the
        // one that turns inward, and the two sides are mirror images, so it is the bottom face of
        // one and the other face of the other -- the step says which for the side in hand, where
        // the shared sheet can only describe one of them.
        let shelf = assemblies(doc.scene(), &list)
            .into_iter()
            .flat_map(|a| a.steps)
            .flat_map(|s| s.joints)
            .find(|j| j.kind == "Dado" && j.parts.iter().any(|p| p.part == "Shelf"))
            .expect("a shelf's dado");
        let side = shelf.parts.iter().find(|p| p.cut == "dado").expect("the dado");
        let place = side.place.as_deref().expect("where the dado is");
        assert!(place.starts_with("~ 11 1/16\" from the left end, 3/4\" long; across the full width; 1/4\" deep from "), "{place}");
        assert!(place.ends_with(" face"), "cut in a face, named: {place}");
        let fits = shelf.parts.iter().find(|p| p.part == "Shelf").expect("the shelf");
        assert_eq!((fits.cut.as_str(), &fits.place), ("made to size for the dado", &None));
    }

    /// `WOODSKETCH_SHEET_OUT=<file.html>`: build sheets for a table and a cabinet, to look at.
    #[test]
    fn write_sample_sheets() {
        let Ok(path) = std::env::var("WOODSKETCH_SHEET_OUT") else { return };
        let mut doc = Document::default();
        let cherry = doc.add_preset(crate::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        doc.add_template(&Template::Table(Table::default()), Some(cherry)).unwrap();
        let mut c = Cabinet { shelves: 2, depth: 18.0, height: 34.0, ..Default::default() };
        c.fills[2] = Fill::Drawer;
        c.fills[0] = Fill::Doors;
        doc.add_template(&Template::Cabinet(c), Some(cherry)).unwrap();
        // Reference faces and edges picked on every part: the far side of its thickness and width.
        doc.edit_scene(|scene, _| {
            let ids: Vec<DefinitionId> = scene.definitions().map(|(id, _)| id).collect();
            for id in ids {
                let Some(def) = scene.definition(id) else { continue };
                let Some(extents) = crate::part::extents(def, glam::DMat3::IDENTITY) else { continue };
                let [_, w, t] = crate::part::axes(extents, &def.part);
                let def = scene.definition_mut(id).unwrap();
                def.part.reference_face = Some(crate::part::Side { axis: crate::part::PartAxis::ALL[t], positive: true });
                def.part.reference_edge = Some(crate::part::Side { axis: crate::part::PartAxis::ALL[w], positive: false });
            }
        });
        let list = crate::cutlist::cut_list(doc.scene());
        std::fs::write(path, crate::buildsheet::to_html(doc.scene(), &list, "Samples")).unwrap();
    }

    #[test]
    fn a_cabinet_does_its_drawers_first_and_fits_them_last() {
        let mut doc = Document::default();
        let mut c = Cabinet { shelves: 1, depth: 20.0, ..Default::default() };
        c.fills[0] = Fill::Drawer;
        c.fills[1] = Fill::Doors;
        doc.add_template(&Template::Cabinet(c), None).unwrap();
        let list = crate::cutlist::cut_list(doc.scene());
        let all = assemblies(doc.scene(), &list);
        let names: Vec<&str> = all.iter().map(|a| a.name.as_str()).collect();
        let cabinet = names.iter().position(|n| *n == "Cabinet").unwrap();
        assert!(names.iter().position(|n| *n == "Drawer").unwrap() < cabinet, "the drawer is built before the cabinet: {names:?}");
        let text = script(&all[cabinet]);
        assert!(text.contains("Fit Drawer on its slides") && text.contains("Hang Door on its hinges"), "{text}");
        assert!(text.contains("Fasten") && text.contains("Back"), "the back is fastened: {text}");
        // Hardware at the step it's used: hinges as a door is hung, slides on the box's sides.
        assert!(text.contains("Hang Door on its hinges: ") && text.contains("Concealed hinge"), "{text}");
        let drawer = script(all.iter().find(|a| a.name == "Drawer").unwrap());
        assert!(
            drawer.contains("slides (pair) on both ") && drawer.lines().any(|l| l.contains("slides") && l.ends_with("(Drawer box side).")),
            "on both box sides, not its front: {drawer}"
        );
        assert!(drawer.lines().any(|l| l.contains("Bar pull") && l.ends_with("(Drawer front).")), "{drawer}");
        assert!(!text.contains("Install the hardware") && !drawer.contains("Install the hardware"), "nothing left over");
        // Each part or sub-assembly labeled, with a leader line to it.
        let svg = &all[cabinet].svg;
        assert_eq!(svg.matches("class=\"leader\"").count(), svg.matches("<text").count(), "a leader for every label");
        assert!(svg.contains(">Drawer</text>") && svg.contains(">Door</text>"), "sub-assemblies by name");
    }
}
