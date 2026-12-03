//! The Move tool (M). Moves the selection, or whatever is under the cursor when nothing is
//! selected. Click a base point, then the destination (or press-drag-release).
//!
//! - Inference: endpoints snap; near a red/green/blue axis line through the base point, the
//!   move locks to it. Arrow keys lock an axis: Right = red, Left = green, Up/Down = blue.
//! - Tap Ctrl to toggle copying.
//! - Type a distance (along the current direction) or a vector `x,y,z` / `<x,y,z>`; after a
//!   copy, `3x` (or `*3`, `x3`) makes an array of 3 and `/3` divides the distance into 3.
//!   Typing right after finishing changes the move just made.

use std::collections::BTreeSet;

use glam::{DAffine3, DVec3, Vec2};
use woodsketch_doc::units::{format_length, parse_length, parse_lengths};
use woodsketch_doc::{Document, EPS, Entity, Model, VertexId};
use woodsketch_i18n::t;

use crate::infer::{self, Direction, Hints, Query, Target};
use crate::pick::{Screen, Snap};
use crate::{Array, Axis, Guide, Overlay, Protractor, highlight_entity, parse_array, pick_resolved};

/// How close, in points, the cursor must be to a rotation grip.
const GRIP_RADIUS: f32 = 9.0;

/// Where a carried paste can be held: the eight corners of its bounding box, each pulled onto
/// the nearest corner of the geometry itself. The box's own corners are what a paste used to be
/// held by, and for anything that isn't a square board sitting square to the axes -- a leg
/// turned to a corner, a drawer with its front proud, a whole carcass -- the lowest of them is a
/// point in mid-air beside the piece, so lining the piece up with something was impossible
/// (reported from the app). Pulling each onto real geometry means what is in hand is always a
/// corner you can see. Nearest the box's lowest corner comes first, which is where a paste has
/// always been held, so nothing moves for the boards where the old answer was already right.
fn grab_points(model: &Model, vertices: &BTreeSet<VertexId>) -> Vec<DVec3> {
    let points: Vec<DVec3> = vertices.iter().map(|&v| model.vertex(v)).collect();
    let Some(&first) = points.first() else { return Vec::new() };
    let (lo, hi) = points.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    // Round the bottom, then round the top, so Tab steps in an order that can be followed.
    let corners = [
        DVec3::new(lo.x, lo.y, lo.z),
        DVec3::new(hi.x, lo.y, lo.z),
        DVec3::new(hi.x, hi.y, lo.z),
        DVec3::new(lo.x, hi.y, lo.z),
        DVec3::new(lo.x, lo.y, hi.z),
        DVec3::new(hi.x, lo.y, hi.z),
        DVec3::new(hi.x, hi.y, hi.z),
        DVec3::new(lo.x, hi.y, hi.z),
    ];
    let mut grabs: Vec<DVec3> = Vec::new();
    for corner in corners {
        let Some(nearest) = points.iter().copied().min_by(|a, b| a.distance_squared(corner).total_cmp(&b.distance_squared(corner))) else { continue };
        if !grabs.iter().any(|g| g.abs_diff_eq(nearest, EPS)) {
            grabs.push(nearest);
        }
    }
    grabs
}

/// SketchUp's rotation grips: red crosses on the faces of the bounding box of what Move would
/// move. Clicking one rotates about that face's center line instead of moving.
pub struct Grips {
    pub entities: Vec<Entity>,
    pub vertices: BTreeSet<VertexId>,
    /// Faces of the bounding box that face the camera.
    pub faces: Vec<GripFace>,
    /// The grip under the cursor: (face index, grip index).
    pub hovered: Option<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct GripFace {
    pub center: DVec3,
    pub normal: DVec3,
    /// Two or four: a pair too close together on screen is left out.
    pub grips: Vec<DVec3>,
}

#[derive(Default)]
pub struct MoveTool {
    op: Option<Op>,
    /// What the move would pick up when nothing is selected.
    hover: Option<Entity>,
    grips: Option<Grips>,
    snap: Option<Snap>,
    /// Locked with an arrow key.
    lock: Option<Direction>,
    /// Locked by holding Shift while a direction showed.
    shift_lock: Option<Direction>,
    shift: bool,
    /// The edge and point the cursor last passed over.
    hints: Hints,
    copy: bool,
    last: Option<Done>,
    /// Carrying what was just pasted: putting it down joins the paste's undo step; Esc takes it
    /// out again.
    pasting: bool,
}

struct Op {
    entities: Vec<Entity>,
    vertices: BTreeSet<VertexId>,
    base: DVec3,
    offset: DVec3,
    /// The direction the move currently follows, by inference or lock.
    direction: Option<Direction>,
    /// "From Point": the remembered point the move lines up with.
    from: Option<(DVec3, Axis)>,
    dragging: bool,
    /// Where a carried paste can be held, and which of them is in hand (Tab steps round them).
    /// Empty for an ordinary move, which is held by the point you clicked on.
    grabs: Vec<DVec3>,
    held: usize,
}

#[derive(Clone)]
struct Done {
    entities: Vec<Entity>,
    offset: DVec3,
    copy: Option<Array>,
    model_version: u64,
}

impl MoveTool {
    pub fn is_busy(&self) -> bool {
        self.op.is_some()
    }

    pub fn cancel(&mut self) {
        self.op = None;
        self.snap = None;
        self.lock = None;
        self.shift_lock = None;
        self.last = None;
        self.grips = None;
        self.pasting = false;
    }

    /// Start carrying `entities` (just pasted) by a corner of their own: they follow the cursor
    /// until a click puts them down, and Tab holds them by the next corner round. `base` is the
    /// fallback for something with no corners at all, like a guide.
    pub fn carry(&mut self, doc: &Document, entities: Vec<Entity>, base: DVec3) {
        self.cancel();
        let view = doc.view();
        let vertices = view.vertices_of(&entities);
        let grabs = grab_points(view.model(), &vertices);
        let base = grabs.first().copied().unwrap_or(base);
        self.op = Some(Op { entities, vertices, base, offset: DVec3::ZERO, direction: None, from: None, dragging: false, grabs, held: 0 });
        self.pasting = true;
    }

    /// Page Down (`forward`) and Page Up while carrying: hold the piece by the next corner round,
    /// so it can be lined up by the one that matters rather than by whichever happened to be
    /// nearest the origin. The point under the cursor stays where it is and the piece swings to
    /// meet it. `false` when there is nothing to step to.
    ///
    /// Not Tab, which was the first answer: SketchUp refuses to let Tab be bound to a tool at all,
    /// because the window system wants it for moving the focus, and this app has the same plan for
    /// it (`docs/BACKLOG.md` 15.14). Page Up and Page Down are wanted by nothing else outside Walk.
    pub fn step_grab_point(&mut self, forward: bool) -> bool {
        if !self.pasting {
            return false;
        }
        let Some(op) = &mut self.op else { return false };
        let corners = op.grabs.len();
        if corners < 2 {
            return false;
        }
        op.held = if forward { op.held + 1 } else { op.held + corners - 1 } % corners;
        let destination = op.base + op.offset;
        op.base = op.grabs[op.held];
        op.offset = destination - op.base;
        true
    }

    /// Whether it's carrying what was just pasted.
    pub fn is_pasting(&self) -> bool {
        self.pasting && self.op.is_some()
    }

    /// Holding Shift locks the direction showing; letting go unlocks it.
    pub fn set_shift(&mut self, shift: bool) {
        self.shift = shift;
        if !shift {
            self.shift_lock = None;
        }
    }

    pub fn toggle_copy(&mut self) {
        self.copy = !self.copy;
    }

    /// Lock moves to `axis`, or unlock if it's already locked.
    pub fn lock_axis(&mut self, axis: Axis) {
        let direction = Direction::axis(axis);
        self.lock = if self.lock == Some(direction) { None } else { Some(direction) };
    }

    pub fn hover(&mut self, doc: &Document, screen: Screen<'_>, cursor: Vec2) {
        let view = doc.view();
        if self.op.is_none() {
            // Grips can sit off the geometry; keep them while the cursor is on one.
            if let Some(grips) = &mut self.grips {
                grips.hovered = grip_at(grips, screen, cursor);
                if grips.hovered.is_some() {
                    self.snap = None;
                    return;
                }
            }
            self.hover = if doc.selection().is_empty() { pick_resolved(doc, screen, cursor) } else { None };
            self.snap = crate::pick::snap(view.model(), screen, cursor, None);
            self.hints.note(self.snap.as_ref());
            let target: Vec<Entity> = match self.hover {
                Some(Entity::Instance(id)) => vec![Entity::Instance(id)],
                // Loose geometry: grips go around the whole connected piece, like a board.
                Some(entity) => doc.model().connected(entity).into_iter().collect(),
                None => doc.selection().iter().collect(),
            };
            self.grips = grips_for(doc, screen, target);
            if let Some(grips) = &mut self.grips {
                grips.hovered = grip_at(grips, screen, cursor);
            }
            return;
        }
        let target = self.target(view.model(), screen, cursor);
        if self.shift && self.shift_lock.is_none() {
            self.shift_lock = target.direction;
        }
        self.hints.note_target(&target);
        self.snap = target.snap;
        if let Some(op) = &mut self.op {
            op.offset = target.point - op.base;
            op.direction = target.direction;
            op.from = target.from;
        }
    }

    /// The rotation grip under the cursor, if any: (what to rotate, the vertices, center, axis,
    /// starting direction).
    pub fn grip_under(&mut self, doc: &Document, screen: Screen<'_>, cursor: Vec2) -> Option<GripRotation> {
        if self.op.is_some() {
            return None;
        }
        self.hover(doc, screen, cursor);
        let grips = self.grips.as_ref()?;
        let (f, g) = grips.hovered?;
        let face = &grips.faces[f];
        Some(GripRotation {
            entities: grips.entities.clone(),
            vertices: grips.vertices.clone(),
            center: face.center,
            normal: face.normal,
            from: (face.grips[g] - face.center).normalize(),
        })
    }

    pub fn click(&mut self, doc: &mut Document, screen: Screen<'_>, cursor: Vec2) -> Result<(), String> {
        if self.op.is_some() {
            self.hover(doc, screen, cursor);
            return self.finish(doc, None);
        }
        self.start(doc, screen, cursor, false)
    }

    pub fn drag_start(&mut self, doc: &Document, screen: Screen<'_>, origin: Vec2) -> Result<(), String> {
        if self.op.is_none() {
            return self.start(doc, screen, origin, true);
        }
        Ok(())
    }

    pub fn drag_end(&mut self, doc: &mut Document, screen: Screen<'_>, cursor: Vec2) -> Result<(), String> {
        if !self.op.as_ref().is_some_and(|op| op.dragging) {
            return Ok(());
        }
        self.hover(doc, screen, cursor);
        self.finish(doc, None)
    }

    pub fn enter(&mut self, doc: &mut Document, typed: &str) -> Result<(), String> {
        let typed = typed.trim();
        if let Some(array) = parse_array(typed) {
            let Some(last) = self.last.take().filter(|l| l.model_version == doc.model_version()) else {
                return Err(t!("tool-move-copy-first"));
            };
            if last.copy.is_none() {
                self.last = Some(last);
                return Err(t!("tool-move-arrays-need-copy"));
            }
            return self.redo_last(doc, last, |done| done.copy = Some(array));
        }

        if let Some(op) = &self.op {
            // Along an axis, use its exact direction so typed lengths come out exact.
            let direction = match op.direction {
                Some(d) if op.offset.dot(d.dir) < 0.0 => -d.dir,
                Some(d) => d.dir,
                None => op.offset,
            };
            let offset = parse_offset(typed, direction, op.base)?;
            return self.finish(doc, Some(offset));
        }
        // `[x,y,z]` with something selected and nothing to retype: the base point there.
        let fresh = !self.last.as_ref().is_some_and(|l| l.model_version == doc.model_version());
        if fresh && typed.starts_with('[') && !doc.selection().is_empty() {
            let base = parse_offset(typed, DVec3::ZERO, DVec3::ZERO)?;
            let entities: Vec<Entity> = doc.selection().iter().collect();
            let vertices = doc.view().vertices_of(&entities);
            self.last = None;
            self.hover = None;
            self.op = Some(Op { entities, vertices, base, offset: DVec3::ZERO, direction: self.lock, from: None, dragging: false, grabs: Vec::new(), held: 0 });
            return Ok(());
        }
        match self.last.take().filter(|l| l.model_version == doc.model_version()) {
            Some(last) => {
                let offset = parse_offset(typed, last.offset, DVec3::ZERO)?;
                self.redo_last(doc, last, |done| done.offset = offset)
            }
            None => Err(t!("tool-move-click-base")),
        }
    }

    pub fn status(&self) -> String {
        if self.is_pasting() {
            let corners = self.op.as_ref().is_some_and(|op| op.grabs.len() > 1);
            return if corners { t!("tool-move-pasting-corners") } else { t!("tool-move-pasting") };
        }
        if self.op.is_some() {
            if self.copy { t!("tool-move-destination-copying") } else { t!("tool-move-destination") }
        } else if self.copy {
            t!("tool-move-base-copying")
        } else {
            t!("tool-move-base")
        }
    }

    pub fn measurement(&self) -> String {
        match (&self.op, &self.last) {
            (Some(op), _) => format_length(op.offset.length()),
            (None, Some(last)) => match last.copy {
                Some(Array { count, divide: false }) if count > 1 => format!("{count}x"),
                Some(Array { count, divide: true }) if count > 1 => format!("/{count}"),
                _ => format_length(last.offset.length()),
            },
            (None, None) => String::new(),
        }
    }

    pub fn overlay(&self, doc: &Document, overlay: &mut Overlay) {
        let view = doc.view();
        let model = view.model();
        overlay.snap = self.snap;
        let Some(op) = &self.op else {
            if let Some(entity) = self.hover {
                highlight_entity(view, entity, overlay);
            }
            if let Some(grips) = &self.grips {
                for (f, face) in grips.faces.iter().enumerate() {
                    for (g, &p) in face.grips.iter().enumerate() {
                        overlay.grips.push((p, grips.hovered == Some((f, g))));
                    }
                }
                // Hovering a grip previews the protractor it would rotate with.
                if let Some((f, g)) = grips.hovered {
                    let face = &grips.faces[f];
                    overlay.protractor = Some(Protractor { center: face.center, normal: face.normal, from: Some(face.grips[g]), to: None });
                    overlay.snap = None;
                }
            }
            return;
        };
        overlay.guide = Some(Guide { from: op.base, to: op.base + op.offset, along: op.direction.map(|d| d.along) });
        overlay.alignment = op.from.map(|(anchor, axis)| (anchor, op.base + op.offset, axis));
        // Preview: every edge touching a moved vertex, with those ends moved. When copying,
        // only the copied geometry moves.
        for (_, edge) in model.edges() {
            let (a_moves, b_moves) = (op.vertices.contains(&edge.a), op.vertices.contains(&edge.b));
            if !(a_moves || b_moves) || (self.copy && !(a_moves && b_moves)) {
                continue;
            }
            let [a, b] = model.edge_points(edge);
            let shift = |p: DVec3, moves: bool| if moves { p + op.offset } else { p };
            overlay.lines.push([shift(a, a_moves), shift(b, b_moves)]);
        }
    }

    fn start(&mut self, doc: &Document, screen: Screen<'_>, cursor: Vec2, dragging: bool) -> Result<(), String> {
        let model = doc.model();
        let entities: Vec<Entity> = if doc.selection().is_empty() {
            match pick_resolved(doc, screen, cursor) {
                // A face moves with its edges.
                Some(Entity::Face(id)) => std::iter::once(Entity::Face(id)).chain(model.face_edges(id).into_iter().map(Entity::Edge)).collect(),
                Some(entity) => vec![entity],
                None => return Err(t!("tool-move-select")),
            }
        } else {
            doc.selection().iter().collect()
        };
        let Some(base) = crate::pick::snap(doc.view().model(), screen, cursor, None).map(|s| s.point) else {
            return Ok(());
        };
        let vertices = doc.view().vertices_of(&entities);
        self.last = None;
        self.hover = None;
        self.op = Some(Op { entities, vertices, base, offset: DVec3::ZERO, direction: self.lock, from: None, dragging, grabs: Vec::new(), held: 0 });
        Ok(())
    }

    /// Where the cursor puts the moved base point ([`crate::infer`]): a lock, a snapped point,
    /// an inferred direction, else the horizontal plane through the base point; lined up with
    /// the last point hovered.
    fn target(&self, model: &Model, screen: Screen<'_>, cursor: Vec2) -> Target {
        let op = self.op.as_ref().expect("only called while moving");
        let base = op.base;
        let query = Query { base, hints: &self.hints, lock: self.lock.or(self.shift_lock), plane_normal: DVec3::Z, current: base + op.offset };
        // Don't snap to the geometry being moved, unless copying (the original stays put).
        infer::target(
            model,
            screen,
            cursor,
            &query,
            |v| !self.copy && op.vertices.contains(&v),
            |ray| ray.hit_plane(base, DVec3::Z).or_else(|| ray.hit_plane(base, -screen.forward())).map(|p| (p, None)),
        )
    }

    fn finish(&mut self, doc: &mut Document, typed: Option<DVec3>) -> Result<(), String> {
        let Some(op) = &self.op else { return Ok(()) };
        let offset = typed.unwrap_or(op.offset);
        if offset.length() < EPS {
            return Err(t!("tool-move-away-from-base"));
        }
        let done = Done { entities: op.entities.clone(), offset, copy: self.copy.then_some(Array { count: 1, divide: false }), model_version: 0 };
        self.apply(doc, done)?;
        self.op = None;
        self.snap = None;
        if self.pasting {
            // Pasting and putting it down are one step; there's no move to retype.
            doc.join_last_step();
            self.pasting = false;
            self.last = None;
        }
        // Copy mode lasts one move, as in SketchUp; `3x` or `/3` can still extend this copy.
        self.copy = false;
        Ok(())
    }

    /// Undo the last move and redo it changed by `change`; restores it if that fails.
    fn redo_last(&mut self, doc: &mut Document, last: Done, change: impl FnOnce(&mut Done)) -> Result<(), String> {
        let mut changed = last.clone();
        change(&mut changed);
        doc.undo();
        match self.apply(doc, changed) {
            Ok(()) => Ok(()),
            Err(e) => {
                doc.redo();
                self.last = Some(Done { model_version: doc.model_version(), ..last });
                Err(e)
            }
        }
    }

    /// Move or copy as one undo step; on failure the document is untouched.
    fn apply(&mut self, doc: &mut Document, mut done: Done) -> Result<(), String> {
        let translate = |offset: DVec3| DAffine3::from_translation(offset);
        let transforms: Vec<DAffine3> = match done.copy {
            None => vec![translate(done.offset)],
            Some(Array { count, divide }) => {
                let step = if divide { done.offset / f64::from(count) } else { done.offset };
                (1..=count).map(|i| translate(step * f64::from(i))).collect()
            }
        };
        let copies = doc.transform_entities(&done.entities, &transforms, done.copy.is_some()).map_err(|e| e.to_string())?;
        // SketchUp selects what was copied.
        if done.copy.is_some() {
            let selection = doc.selection_mut();
            selection.clear();
            selection.extend(copies);
        }
        done.model_version = doc.model_version();
        self.last = Some(done);
        Ok(())
    }
}

/// What a grip rotates and how.
pub struct GripRotation {
    pub entities: Vec<Entity>,
    pub vertices: BTreeSet<VertexId>,
    pub center: DVec3,
    pub normal: DVec3,
    pub from: DVec3,
}

/// Grips for the bounding box of `entities`: on each box face that faces the camera, four
/// grips halfway between the face's center and its sides. Flat boxes keep only their two big
/// faces (one of them visible). A single group or component gets a box along its own axes, so
/// a rotated board's grips stay on its faces.
/// How far apart, in points, a face's opposite rotation grips must be on screen to show them.
const MIN_GRIP_SPREAD: f32 = 12.0;

fn grips_for(doc: &Document, screen: Screen<'_>, entities: Vec<Entity>) -> Option<Grips> {
    if entities.is_empty() {
        return None;
    }
    let view = doc.view();
    let vertices = view.vertices_of(&entities);
    // The box's frame: the instance's placement for a single instance, else the model axes.
    let frame = match entities[..] {
        [Entity::Instance(id)] => doc.container().instance(id)?.transform,
        _ => DAffine3::IDENTITY,
    };
    let to_box = frame.inverse();
    let (lo, hi) = vertices
        .iter()
        .map(|&v| to_box.transform_point3(view.model().vertex(v)))
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
    if !lo.is_finite() {
        return None;
    }
    let (center, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    let eye = to_box.transform_point3(screen.eye());
    let mut faces = Vec::new();
    for axis in Axis::ALL {
        let n = axis.dir();
        // The two in-plane axes of the box faces perpendicular to `axis`.
        let (u, v) = match axis {
            Axis::X => (DVec3::Y, DVec3::Z),
            Axis::Y => (DVec3::X, DVec3::Z),
            Axis::Z => (DVec3::X, DVec3::Y),
        };
        let (hu, hv) = (half.dot(u), half.dot(v));
        if hu < EPS || hv < EPS {
            continue;
        }
        for side in [1.0, -1.0] {
            let normal = n * side;
            let face_center = center + normal * half.dot(n);
            if (eye - face_center).dot(normal) <= 0.0 {
                continue;
            }
            let grips = [face_center + u * hu * 0.5, face_center - u * hu * 0.5, face_center + v * hv * 0.5, face_center - v * hv * 0.5];
            // A pair close together on screen (across a thin board's edge) would crowd: left out.
            let on_screen = |a: DVec3, b: DVec3| match (screen.project(frame.transform_point3(a)), screen.project(frame.transform_point3(b))) {
                (Some(a), Some(b)) => a.distance(b),
                _ => 0.0,
            };
            let kept: Vec<DVec3> = [[grips[0], grips[1]], [grips[2], grips[3]]]
                .into_iter()
                .filter(|&[a, b]| on_screen(a, b) >= MIN_GRIP_SPREAD)
                .flatten()
                .map(|g| frame.transform_point3(g))
                .collect();
            if kept.is_empty() {
                continue;
            }
            faces.push(GripFace { center: frame.transform_point3(face_center), normal: frame.transform_vector3(normal).normalize(), grips: kept });
        }
    }
    Some(Grips { entities, vertices, faces, hovered: None })
}

fn grip_at(grips: &Grips, screen: Screen<'_>, cursor: Vec2) -> Option<(usize, usize)> {
    grips
        .faces
        .iter()
        .enumerate()
        .flat_map(|(f, face)| face.grips.iter().enumerate().map(move |(g, &p)| (f, g, p)))
        .filter_map(|(f, g, p)| Some((screen.project(p)?.distance(cursor), f, g)))
        .filter(|(d, ..)| *d <= GRIP_RADIUS)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, f, g)| (f, g))
}

/// A typed move: a length along `current`'s direction (negative reverses), a relative vector
/// `x,y,z` or `<x,y,z>`, or an absolute position `[x,y,z]` relative to `base`.
pub(crate) fn parse_offset(typed: &str, current: DVec3, base: DVec3) -> Result<DVec3, String> {
    let t = typed.trim();
    let vector = |inner: &str| -> Result<DVec3, String> {
        let values = parse_lengths(inner).map_err(|e| e.to_string())?;
        let [x, y, z] = values[..] else { return Err(t!("tool-move-vector")) };
        Ok(DVec3::new(x.unwrap_or(0.0), y.unwrap_or(0.0), z.unwrap_or(0.0)))
    };
    if let Some(inner) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        return Ok(vector(inner)? - base);
    }
    if let Some(inner) = t.strip_prefix('<').and_then(|r| r.strip_suffix('>')) {
        return vector(inner);
    }
    if t.contains([',', ';']) {
        return vector(t);
    }
    let length = parse_length(t).map_err(|e| e.to_string())?;
    if current.length() < EPS {
        return Err(t!("tool-move-show-direction"));
    }
    Ok(current.normalize() * length)
}

#[cfg(test)]
mod tests {
    use woodsketch_view::{OrbitCamera, StandardView};

    use super::*;

    const SIZE: Vec2 = Vec2::new(1000.0, 800.0);

    /// Where the comma can't be a decimal point, and why it is left that way.
    ///
    /// Move takes either one length or `x,y,z`, so a lone `38,5` is two things at once: thirty
    /// eight and a half, or a vector one part short. Reading it as the number would turn an
    /// English user's mistyped `1,2` into a silent 1.2" move, which is worse than being told.
    /// The semicolon is the way to say which is meant, and it is unambiguous: `38,5;0;0`.
    #[test]
    fn a_lone_comma_number_is_not_a_move() {
        let along = DVec3::X;
        assert!(parse_offset("38,5", along, DVec3::ZERO).is_err());
        assert_eq!(parse_offset("38.5", along, DVec3::ZERO).unwrap(), DVec3::X * 38.5);
        // Said with a semicolon, it is read as the vector it looks like.
        assert_eq!(parse_offset("38,5;0;0", along, DVec3::ZERO).unwrap(), DVec3::X * 38.5);
    }

    /// A paste used to be held by the lowest corner of its bounding box, which for anything not
    /// sitting square to the axes is a point in mid-air beside the piece: you could not line the
    /// piece up with anything, because what was under the cursor was not on it (reported from
    /// the app). Every corner it can be held by is now a corner of the geometry itself.
    #[test]
    fn a_carried_paste_is_held_by_a_corner_of_itself_not_of_the_air_around_it() {
        let mut doc = Document::default();
        // A board turned 30 degrees about blue, so its box is bigger than it is and the box's
        // own lowest corner stands off the wood.
        doc.edit(|m| {
            let face = m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 6.0, DVec3::Z).unwrap();
            m.push_pull(face, 1.5).unwrap();
        });
        doc.select_all();
        let turn = DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_6);
        let all: Vec<Entity> = doc.selection().iter().collect();
        doc.transform_entities(&all, &[turn], false).unwrap();

        let entities: Vec<Entity> = doc.selection().iter().collect();
        let corners: Vec<DVec3> = doc.view().vertices_of(&entities).iter().map(|&v| doc.view().model().vertex(v)).collect();
        let box_corner = corners.iter().copied().fold(corners[0], DVec3::min);
        assert!(corners.iter().all(|c| c.distance(box_corner) > 1.0), "the box's lowest corner really is off the wood");

        let mut tool = MoveTool::default();
        tool.carry(&doc, entities, box_corner);
        let on_wood = |tool: &MoveTool| {
            let held = tool.op.as_ref().expect("carrying").base;
            corners.iter().any(|c| c.abs_diff_eq(held, EPS))
        };
        assert!(on_wood(&tool), "held by a corner of the board");

        // Page Down steps round the corners, and every one of them is on the wood. The piece
        // swings so that the new corner meets the same point the old one was at.
        let mut seen = vec![tool.op.as_ref().unwrap().base];
        for _ in 0..7 {
            let destination = tool.op.as_ref().map(|op| op.base + op.offset).unwrap();
            assert!(tool.step_grab_point(true));
            assert!(on_wood(&tool), "every corner it offers is on the board");
            let op = tool.op.as_ref().unwrap();
            assert!((op.base + op.offset).abs_diff_eq(destination, EPS), "what is under the cursor stays put");
            seen.push(op.base);
        }
        assert_eq!(seen.len(), 8, "a board has eight corners to hold it by");
        assert!(tool.step_grab_point(true), "and round again");
        assert!(seen[0].abs_diff_eq(tool.op.as_ref().unwrap().base, EPS), "back to the first after eight");

        // Page Up goes back the way it came, for overshooting by one.
        assert!(tool.step_grab_point(false));
        assert!(seen[7].abs_diff_eq(tool.op.as_ref().unwrap().base, EPS), "the last one, not the second");
        assert!(tool.step_grab_point(false));
        assert!(seen[6].abs_diff_eq(tool.op.as_ref().unwrap().base, EPS));
    }

    /// A board square to the axes was already held by a real corner, and still is: the fix is
    /// for the turned case and must not move the common one.
    #[test]
    fn a_square_board_is_still_picked_up_where_it_always_was() {
        let (doc, _) = setup();
        let entities: Vec<Entity> = doc.selection().iter().collect();
        let mut tool = MoveTool::default();
        tool.carry(&doc, entities, DVec3::ZERO);
        assert!(tool.op.as_ref().unwrap().base.abs_diff_eq(DVec3::ZERO, EPS), "its lowest corner, as before");
    }

    #[test]
    fn a_typed_base_point_then_a_typed_target() {
        let (mut doc, _) = setup();
        let mut tool = MoveTool::default();
        tool.enter(&mut doc, "[0,0,0]").unwrap();
        tool.enter(&mut doc, "[5,0,0]").unwrap();
        let min = doc.model().vertices().map(|(_, p)| p.x).fold(f64::MAX, f64::min);
        assert!((min - 5.0).abs() < 1e-9, "moved 5\" along red: {min}");
    }

    /// An 8' 2x4 standing at the origin, fully selected, seen from the front-left.
    fn setup() -> (Document, OrbitCamera) {
        let mut doc = Document::default();
        doc.edit(|m| {
            let face = m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z).unwrap();
            m.push_pull(face, 96.0).unwrap();
        });
        doc.select_all();
        let mut camera = OrbitCamera { target: glam::Vec3::new(10.0, 2.0, 0.0), distance: 120.0, ..Default::default() };
        camera.set_view(StandardView::Iso);
        (doc, camera)
    }

    fn at(screen: Screen<'_>, p: DVec3) -> Vec2 {
        screen.project(p).unwrap()
    }

    fn bounds(doc: &Document) -> (DVec3, DVec3) {
        doc.model().bounds().unwrap()
    }

    #[test]
    fn move_along_red_by_typing() {
        let (mut doc, camera) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = MoveTool::default();
        tool.click(&mut doc, screen, at(screen, DVec3::ZERO)).unwrap();
        tool.hover(&doc, screen, at(screen, DVec3::X * 20.0));
        assert_eq!(tool.op.as_ref().unwrap().direction, Some(Direction::axis(Axis::X)));
        tool.enter(&mut doc, "16").unwrap();
        assert_eq!(bounds(&doc), (DVec3::new(16.0, 0.0, 0.0), DVec3::new(17.5, 3.5, 96.0)));
        assert_eq!(doc.model().faces().count(), 6);
    }

    #[test]
    fn arrow_key_lock_moves_straight_up() {
        let (mut doc, camera) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = MoveTool::default();
        tool.lock_axis(Axis::Z);
        tool.click(&mut doc, screen, at(screen, DVec3::ZERO)).unwrap();
        // Even with the mouse off to the side, the lock keeps the move vertical.
        tool.hover(&doc, screen, at(screen, DVec3::new(30.0, -20.0, 10.0)));
        tool.enter(&mut doc, "12").unwrap();
        assert_eq!(bounds(&doc).0, DVec3::new(0.0, 0.0, 12.0));
    }

    #[test]
    fn vector_entry_moves_exactly() {
        let (mut doc, camera) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = MoveTool::default();
        tool.click(&mut doc, screen, at(screen, DVec3::ZERO)).unwrap();
        tool.enter(&mut doc, "<3,4,5>").unwrap();
        assert_eq!(bounds(&doc).0, DVec3::new(3.0, 4.0, 5.0));
        // Retyping changes that same move.
        tool.enter(&mut doc, "1,0,0").unwrap();
        assert_eq!(bounds(&doc).0, DVec3::new(1.0, 0.0, 0.0));
        doc.undo();
        assert_eq!(bounds(&doc).0, DVec3::ZERO);
    }

    #[test]
    fn ctrl_copy_then_array_makes_a_row_of_studs() {
        let (mut doc, camera) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = MoveTool::default();
        tool.toggle_copy();
        tool.click(&mut doc, screen, at(screen, DVec3::ZERO)).unwrap();
        tool.hover(&doc, screen, at(screen, DVec3::X * 20.0));
        tool.enter(&mut doc, "16").unwrap();
        assert_eq!(doc.model().faces().count(), 12);
        // The copy is selected, like SketchUp.
        assert_eq!(doc.selection().len(), 18);
        tool.enter(&mut doc, "4x").unwrap();
        // Original plus four copies, 16" on center.
        assert_eq!(doc.model().faces().count(), 30);
        assert_eq!(bounds(&doc).1.x, 64.0 + 1.5);
        assert_eq!(tool.measurement(), "4x");
        doc.undo();
        assert_eq!(doc.model().faces().count(), 6);
    }

    #[test]
    fn divide_spreads_copies_evenly() {
        let (mut doc, camera) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = MoveTool::default();
        tool.toggle_copy();
        tool.click(&mut doc, screen, at(screen, DVec3::ZERO)).unwrap();
        tool.hover(&doc, screen, at(screen, DVec3::X * 20.0));
        tool.enter(&mut doc, "48").unwrap();
        tool.enter(&mut doc, "/3").unwrap();
        // Corners of the four boards' bottom-front edges, in half inches (boards are 1.5" wide).
        let mut half_inches: Vec<i64> = doc.model().vertices().filter(|(_, p)| p.y == 0.0 && p.z == 0.0).map(|(_, p)| (p.x * 2.0).round() as i64).collect();
        half_inches.sort();
        half_inches.dedup();
        assert_eq!(half_inches, [0, 3, 32, 35, 64, 67, 96, 99]);
    }

    #[test]
    fn nothing_selected_moves_the_face_under_the_cursor() {
        let (mut doc, camera) = setup();
        doc.selection_mut().clear();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = MoveTool::default();
        // The board's long left face (x = 0), big enough on screen to hit away from its edges.
        let side = DVec3::new(0.0, 1.75, 48.0);
        tool.hover(&doc, screen, at(screen, side));
        assert!(matches!(tool.hover, Some(Entity::Face(_))), "{:?}", tool.hover);
        tool.lock_axis(Axis::X);
        tool.click(&mut doc, screen, at(screen, side)).unwrap();
        tool.hover(&doc, screen, at(screen, side - DVec3::X * 5.0));
        tool.enter(&mut doc, "4").unwrap();
        // Only that face moved: the board is now 5.5" wide.
        assert_eq!(bounds(&doc), (DVec3::new(-4.0, 0.0, 0.0), DVec3::new(1.5, 3.5, 96.0)));
    }

    #[test]
    fn bending_move_is_refused_and_tool_stays_ready() {
        let (mut doc, camera) = setup();
        let screen = Screen::new(&camera, SIZE);
        let corner = doc
            .model()
            .edges()
            .find(|(_, e)| {
                let [a, b] = doc.model().edge_points(e);
                a.z == 96.0 && b.z == 96.0
            })
            .map(|(id, _)| Entity::Edge(id))
            .unwrap();
        let selection = doc.selection_mut();
        selection.clear();
        selection.extend([corner]);
        let version = doc.model_version();
        let mut tool = MoveTool::default();
        // Sliding the top front edge along red twists the x = 0 end face.
        tool.lock_axis(Axis::X);
        tool.click(&mut doc, screen, at(screen, DVec3::new(0.0, 0.0, 96.0))).unwrap();
        tool.hover(&doc, screen, at(screen, DVec3::new(4.0, 0.0, 96.0)));
        assert!(tool.enter(&mut doc, "1").unwrap_err().contains("bend"));
        assert_eq!(doc.model_version(), version);
        assert!(tool.is_busy());
    }

    #[test]
    fn array_parsing() {
        assert_eq!(parse_array("3x"), Some(Array { count: 3, divide: false }));
        assert_eq!(parse_array("x3"), Some(Array { count: 3, divide: false }));
        assert_eq!(parse_array("*3"), Some(Array { count: 3, divide: false }));
        assert_eq!(parse_array("/4"), Some(Array { count: 4, divide: true }));
        assert_eq!(parse_array("16"), None);
        assert_eq!(parse_array("0x"), None);
    }
}
