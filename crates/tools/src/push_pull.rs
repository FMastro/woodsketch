//! The Push/Pull tool (P). Click a face, move to set the distance, then click again (or
//! press-drag-release). Type a distance and Enter at any point; typing right after finishing
//! changes the last push/pull. Double-click a face to repeat the last distance.

use glam::{DVec3, Vec2};
use woodsketch_doc::units::parse_length;
use woodsketch_doc::{Document, Entity, FaceId, Model, Owner};
use woodsketch_i18n::t;

use crate::pick::{Screen, Snap, closest_on_line, hit_face, snap_feature};
use crate::{Measurement, Overlay};

pub struct PushPullTool {
    /// Make a board made from a free-standing face into a group (on by default).
    pub auto_group: bool,
    op: Option<Op>,
    /// The face under the cursor while idle.
    hover: Option<FaceId>,
    /// An endpoint the distance is snapped to.
    snap: Option<Snap>,
    /// The push/pull just finished, which a typed distance can still change.
    last: Option<Done>,
    /// The last distance used, for double-click repeat.
    repeat: Option<f64>,
    /// Ctrl: keep the face and make a new one (push/pull copy).
    copy: bool,
}

impl Default for PushPullTool {
    fn default() -> Self {
        Self { auto_group: true, op: None, hover: None, snap: None, last: None, repeat: None, copy: false }
    }
}

struct Op {
    face: FaceId,
    /// Where the face was picked; the distance is measured from here along `normal`.
    anchor: DVec3,
    normal: DVec3,
    distance: f64,
    /// Started by press-and-drag; finishes on release.
    dragging: bool,
    /// Pulling a free-standing face into a board: the standard thicknesses of the drawing's
    /// materials, which the distance snaps to.
    standards: Vec<f64>,
    /// The distance snapped to one of them.
    on_standard: bool,
}

struct Done {
    face: FaceId,
    distance: f64,
    model_version: u64,
}

impl PushPullTool {
    pub fn is_busy(&self) -> bool {
        self.op.is_some()
    }

    /// Ctrl: keep the face and make a new one, or not.
    pub fn toggle_copy(&mut self) {
        self.copy = !self.copy;
    }

    pub fn cancel(&mut self) {
        self.op = None;
        self.last = None;
        self.snap = None;
    }

    pub fn hover(&mut self, doc: &Document, screen: Screen<'_>, cursor: Vec2) {
        let Some(op) = &mut self.op else {
            // Faces inside closed groups highlight too: clicking one opens its group first.
            let view = doc.view();
            self.hover = hit_face(view.model(), &screen.ray(cursor)).map(|(id, _)| id).filter(|&id| view.owner(Entity::Face(id)) != Owner::Outside);
            return;
        };
        let (model, view) = (doc.model(), doc.view().model());
        // Corners, midpoints and edges elsewhere set the distance to their height, so faces can
        // be matched to other geometry. The face's own vertices don't count.
        let face = model.face(op.face);
        self.snap = snap_feature(view, screen, cursor, |v| face.is_some_and(|f| f.uses_vertex(v)));
        op.distance = match &self.snap {
            Some(s) => (s.point - op.anchor).dot(op.normal),
            None => closest_on_line(op.anchor, op.normal, &screen.ray(cursor)).unwrap_or(op.distance),
        };
        // Stopped where the geometry stops it, as SketchUp's Push/Pull stops at the opposite
        // face. Snapping to a point beyond the far side -- a joist below the foot of a post --
        // used to ask for a distance that could never be applied, and the click was refused
        // while the operation stayed running, so the face could not be put down at all.
        op.distance = clamped(op.distance, model.push_pull_range(op.face));
        op.on_standard = false;
        if self.snap.is_none()
            && let Some(t) = nearest_standard(op, screen)
        {
            op.distance = t;
            op.on_standard = true;
        }
    }

    pub fn click(&mut self, doc: &mut Document, screen: Screen<'_>, cursor: Vec2, count: u8) -> Result<(), String> {
        // The first click of a double-click started an operation; the second repeats the last
        // distance on that face instead.
        if count >= 2
            && let Some(repeat) = self.repeat
        {
            let face = match self.op.take() {
                Some(op) => Some(op.face),
                None => active_face(doc, screen, cursor)?.map(|(id, _)| id),
            };
            return match face {
                Some(face) => self.apply(doc, face, repeat),
                None => Ok(()),
            };
        }
        if self.op.is_some() {
            self.hover(doc, screen, cursor);
            self.finish(doc, None)
        } else {
            self.start(doc, screen, cursor, false)
        }
    }

    pub fn drag_start(&mut self, doc: &Document, screen: Screen<'_>, origin: Vec2) -> Result<(), String> {
        if self.op.is_none() {
            return self.start(doc, screen, origin, true);
        }
        Ok(())
    }

    pub fn drag_end(&mut self, doc: &mut Document, screen: Screen<'_>, cursor: Vec2) -> Result<(), String> {
        // Enter may already have finished it while the button was held.
        if !self.op.as_ref().is_some_and(|op| op.dragging) {
            return Ok(());
        }
        self.hover(doc, screen, cursor);
        self.finish(doc, None)
    }

    /// Apply a typed distance: to the push/pull in progress, or to the one just finished.
    pub fn enter(&mut self, doc: &mut Document, typed: &str) -> Result<(), String> {
        let typed = parse_length(typed).map_err(|e| e.to_string())?;
        // Typed distances follow the mouse's direction; negative values reverse it.
        let directed = |current: f64| if current < 0.0 { -typed } else { typed };
        if let Some(op) = &self.op {
            let distance = directed(op.distance);
            return self.finish(doc, Some(distance));
        }
        match self.last.take() {
            Some(last) if last.model_version == doc.model_version() => {
                let distance = directed(last.distance);
                doc.undo();
                let result = self.apply(doc, last.face, distance);
                if result.is_err() {
                    // Put the previous result back.
                    doc.redo();
                    self.last = Some(Done { model_version: doc.model_version(), ..last });
                }
                result
            }
            _ => Err(t!("tool-pushpull-click-then-type")),
        }
    }

    pub fn status(&self) -> String {
        match (self.op.is_some(), self.copy) {
            (true, false) => t!("tool-pushpull-move"),
            (true, true) => t!("tool-pushpull-keeping"),
            (false, false) => t!("tool-pushpull-pick"),
            (false, true) => t!("tool-pushpull-keeping-pick"),
        }
    }

    pub fn measured(&self) -> Measurement {
        match (&self.op, &self.last) {
            (Some(op), _) => Measurement::Length(op.distance.abs()),
            (None, Some(last)) => Measurement::Length(last.distance.abs()),
            (None, None) => Measurement::Nothing,
        }
    }

    pub fn overlay(&self, model: &Model, overlay: &mut Overlay) {
        overlay.snap = self.snap;
        if self.copy {
            overlay.cursor_note = Some("+".to_owned());
        }
        if self.op.as_ref().is_some_and(|op| op.on_standard) {
            overlay.cursor_note = Some(t!("tool-pushpull-standard-thickness"));
        }
        let face_id = self.op.as_ref().map(|op| op.face).or(self.hover);
        let Some(face) = face_id.and_then(|id| model.face(id)) else { return };
        let loops: Vec<Vec<DVec3>> = face.loops().map(|l| model.loop_points(l)).collect();
        for points in &loops {
            for (i, &a) in points.iter().enumerate() {
                overlay.highlight.push([a, points[(i + 1) % points.len()]]);
            }
        }
        // Preview the extrusion: the moved cap and the walls' edges.
        if let Some(op) = &self.op {
            let offset = op.normal * op.distance;
            for points in &loops {
                for (i, &a) in points.iter().enumerate() {
                    let b = points[(i + 1) % points.len()];
                    overlay.lines.push([a + offset, b + offset]);
                    overlay.lines.push([a, a + offset]);
                }
            }
        }
    }

    fn start(&mut self, doc: &Document, screen: Screen<'_>, cursor: Vec2, dragging: bool) -> Result<(), String> {
        let Some((face, anchor)) = active_face(doc, screen, cursor)? else { return Ok(()) };
        let normal = doc.model().face(face).expect("hit a live face").normal;
        self.last = None;
        let model = doc.model();
        let free = model.face_edges(face).into_iter().all(|e| model.edge_faces(e).len() <= 1);
        let standards = if free { standard_thicknesses(doc) } else { Vec::new() };
        self.op = Some(Op { face, anchor, normal, distance: 0.0, dragging, standards, on_standard: false });
        Ok(())
    }

    fn finish(&mut self, doc: &mut Document, typed: Option<f64>) -> Result<(), String> {
        let Some(op) = &self.op else { return Ok(()) };
        // A typed distance is held to the same limit the mouse is, so Enter can't ask for what
        // dragging can't. It is still said, below, when the limit is what stopped it.
        let wanted = typed.unwrap_or(op.distance);
        let (face, distance) = (op.face, clamped(wanted, doc.model().push_pull_range(op.face)));
        self.apply(doc, face, distance)?;
        self.op = None;
        self.snap = None;
        Ok(())
    }

    /// Push/pull as one undo step (auto-grouping a new board if enabled), leaving the document
    /// untouched on failure.
    fn apply(&mut self, doc: &mut Document, face: FaceId, distance: f64) -> Result<(), String> {
        if self.copy {
            doc.push_pull_copy(face, distance).map_err(crate::Tools::push_pull_refusal)?;
        } else {
            doc.push_pull(face, distance, self.auto_group).map_err(crate::Tools::push_pull_refusal)?;
        }
        self.last = Some(Done { face, distance, model_version: doc.model_version() });
        self.repeat = Some(distance);
        self.hover = None;
        Ok(())
    }
}

/// The face of the container being edited under the cursor, and where it was hit. (Clicking a
/// closed group's face opens the group first; see `Tools::open_group_to_draw_on`.)
/// `distance` held inside `(back, forward)`, the travel the geometry allows, and kept a whisker
/// clear of the ends: landing exactly on a fixed vertex is only legal where a pocket closes up
/// flush, and a cap that reached its own opposite side would have collapsed the solid.
fn clamped(distance: f64, (back, forward): (f64, f64)) -> f64 {
    const CLEAR: f64 = 1e-4;
    let low = if back.is_finite() { back + CLEAR } else { back };
    let high = if forward.is_finite() { forward - CLEAR } else { forward };
    if low > high { distance } else { distance.clamp(low, high) }
}

/// Screen distance (points) within which a pull snaps to a standard thickness.
const STANDARD_SNAP_POINTS: f32 = 8.0;

/// Every thickness the drawing's materials come in: sheet and solid-wood thicknesses, and
/// both sides of lumber sections (a 2x4 pulled up flat is 1 1/2", on edge 3 1/2").
fn standard_thicknesses(doc: &Document) -> Vec<f64> {
    let mut all: Vec<f64> = doc
        .scene()
        .materials()
        .flat_map(|(_, m)| {
            let s = &m.standard;
            s.thicknesses.iter().copied().chain(s.sections.iter().flat_map(|&(t, w)| [t, w])).collect::<Vec<_>>()
        })
        .collect();
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    all
}

/// The standard thickness the free distance is near on screen, in its direction.
fn nearest_standard(op: &Op, screen: Screen<'_>) -> Option<f64> {
    let at = |d: f64| screen.project(op.anchor + op.normal * d);
    let here = at(op.distance)?;
    let sign = if op.distance < 0.0 { -1.0 } else { 1.0 };
    op.standards
        .iter()
        .filter_map(|&t| Some((t * sign, at(t * sign)?.distance(here))))
        .filter(|&(_, gap)| gap <= STANDARD_SNAP_POINTS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t)
}

fn active_face(doc: &Document, screen: Screen<'_>, cursor: Vec2) -> Result<Option<(FaceId, DVec3)>, String> {
    let view = doc.view();
    match hit_face(view.model(), &screen.ray(cursor)) {
        None => Ok(None),
        Some((face, point)) => match view.owner(Entity::Face(face)) {
            Owner::Active => Ok(Some((face, point))),
            _ => Err(t!("tool-pushpull-in-group")),
        },
    }
}

#[cfg(test)]
mod tests {
    use woodsketch_view::{OrbitCamera, StandardView};

    use super::*;

    const SIZE: Vec2 = Vec2::new(1000.0, 800.0);

    /// A 2x4 profile on the ground, seen from the front-left so vertical motion is visible.
    fn setup() -> (Document, OrbitCamera, FaceId) {
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let mut camera = OrbitCamera { target: glam::Vec3::new(0.75, 1.75, 0.0), distance: 40.0, ..Default::default() };
        camera.set_view(StandardView::Iso);
        (doc, camera, face)
    }

    fn at(screen: Screen<'_>, p: DVec3) -> Vec2 {
        screen.project(p).unwrap()
    }

    fn height(doc: &Document) -> f64 {
        let (lo, hi) = doc.bounds().unwrap();
        hi.z - lo.z
    }

    /// Snapping to a point below the foot of a post asked for a push that could never be
    /// applied: the click was refused and the operation left running, so the face followed the
    /// mouse and every further click failed the same way -- "I can't get its height to set
    /// anywhere" (reported from the app). It is still refused, because a post cannot be shorter
    /// than nothing, but it now says so in a sentence that names the way out.
    #[test]
    fn a_push_past_the_far_side_says_so_instead_of_leaving_you_clicking() {
        let (mut doc, camera, face) = setup();
        doc.push_pull(face, 96.0, true).unwrap();
        // A joist off to the side, below the post's foot, to snap to.
        let joist = doc.edit(|m| m.add_rectangle(DVec3::new(20.0, 0.0, -4.0), DVec3::X * 1.5, DVec3::Y * 48.0, DVec3::Z)).unwrap();
        doc.push_pull(joist, 1.5, true).unwrap();
        let mut camera = camera;
        camera.distance = 300.0;
        camera.target = glam::Vec3::new(10.0, 2.0, 40.0);
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        let post = doc.container().instances().next().unwrap().0;
        assert!(doc.enter(post));

        tool.click(&mut doc, screen, at(screen, DVec3::new(0.75, 1.75, 96.0)), 1).unwrap();
        let below = DVec3::new(20.75, 10.0, -2.5);
        tool.hover(&doc, screen, at(screen, below));
        let error = tool.click(&mut doc, screen, at(screen, below), 1).expect_err("a post cannot be shorter than nothing");
        assert!(error.contains("Move"), "says the way out: {error}");
        // Inside the group, so this is the post itself and not the joist beside it.
        let post_height = |doc: &Document| {
            let (lo, hi) = doc.model().bounds().unwrap();
            hi.z - lo.z
        };
        assert_eq!(post_height(&doc), 96.0, "and above all the post is still a post, not a hair");

        // A height inside the post still sets, so nothing is stuck.
        let somewhere_real = DVec3::new(0.75, 1.75, 30.0);
        tool.hover(&doc, screen, at(screen, somewhere_real));
        tool.click(&mut doc, screen, at(screen, somewhere_real), 1).unwrap();
        assert!((post_height(&doc) - 30.0).abs() < 0.5, "set to about 30: {}", post_height(&doc));
    }

    /// Where stopping *is* a real landing -- a pocket's floor pushed back up flush with the
    /// surface around it, which closes the pocket -- the face stops there instead of sailing
    /// past and being refused. That is SketchUp's Push/Pull running into the opposite face.
    #[test]
    fn a_pocket_floor_stops_flush_with_the_top_rather_than_sailing_past_it() {
        let mut doc = Document::default();
        // A 12 x 12 x 2 block with a 1/2" pocket in its top.
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 12.0, DVec3::Y * 12.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 2.0, false).unwrap();
        let square = [DVec3::new(4.0, 4.0, 2.0), DVec3::new(8.0, 4.0, 2.0), DVec3::new(8.0, 8.0, 2.0), DVec3::new(4.0, 8.0, 2.0)];
        let pocket = doc.edit(|m| m.draw_polygon(&square, DVec3::Z)).expect("a square drawn on the top");
        doc.push_pull(pocket, -0.5, false).unwrap();

        // Its floor sits at 1.5 and may come back up 1/2" to the surface around it, and no
        // further: that is a landing the model accepts, so it is reported as the limit.
        let floor = doc
            .model()
            .faces()
            .find(|(_, f)| f.normal.z > 0.9 && (doc.model().vertex(f.outer[0]).z - 1.5).abs() < 1e-6)
            .map(|(id, _)| id)
            .expect("the pocket floor");
        let (_, forward) = doc.model().push_pull_range(floor);
        assert!((forward - 0.5).abs() < 1e-6, "stops flush with the top, 1/2 up: {forward}");
        assert!((clamped(9.0, (f64::NEG_INFINITY, forward)) - 0.5).abs() < 1e-3, "an overshoot is held there");
    }

    #[test]
    fn click_type_enter_makes_a_board() {
        let (mut doc, camera, _) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        let center = DVec3::new(0.75, 1.75, 0.0);
        tool.click(&mut doc, screen, at(screen, center), 1).unwrap();
        assert!(tool.is_busy());
        tool.hover(&doc, screen, at(screen, center + DVec3::Z * 5.0));
        tool.enter(&mut doc, "96").unwrap();
        assert!(!tool.is_busy());
        assert_eq!(height(&doc), 96.0);
        // The new board is its own group (auto-grouping is on by default).
        assert!(doc.model().is_empty());
        assert_eq!(doc.container().instances().count(), 1);
        assert_eq!(doc.view().model().faces().count(), 6);
        assert_eq!(tool.measured().to_string(), "96\"");
    }

    #[test]
    fn pulling_a_new_board_snaps_to_its_materials_thicknesses() {
        let (mut doc, camera, _) = setup();
        doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name.starts_with("Baltic")).unwrap());
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        let center = DVec3::new(0.75, 1.75, 0.0);
        tool.click(&mut doc, screen, at(screen, center), 1).unwrap();
        tool.hover(&doc, screen, at(screen, center + DVec3::Z * 0.78));
        assert_eq!(tool.measured().to_string(), "3/4\"", "near 3/4\": snaps to it");
        tool.hover(&doc, screen, at(screen, center + DVec3::Z * 2.3));
        assert_ne!(tool.measured().to_string(), "3/4\"", "far from any standard: free");
        tool.hover(&doc, screen, at(screen, center + DVec3::Z * 0.49));
        tool.click(&mut doc, screen, at(screen, center + DVec3::Z * 0.49), 1).unwrap();
        assert_eq!(height(&doc), 0.5);
    }

    #[test]
    fn auto_group_off_leaves_loose_geometry() {
        let (mut doc, camera, _) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool { auto_group: false, ..Default::default() };
        let center = DVec3::new(0.75, 1.75, 0.0);
        tool.click(&mut doc, screen, at(screen, center), 1).unwrap();
        tool.hover(&doc, screen, at(screen, center + DVec3::Z * 5.0));
        tool.enter(&mut doc, "96").unwrap();
        assert_eq!(doc.model().faces().count(), 6);
        assert_eq!(doc.container().instances().count(), 0);
    }

    #[test]
    fn ctrl_keeps_the_face_and_adds_a_length_with_a_seam() {
        let (mut doc, camera, _) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool { auto_group: false, ..Default::default() };
        let center = DVec3::new(0.75, 1.75, 0.0);
        tool.click(&mut doc, screen, at(screen, center), 1).unwrap();
        tool.enter(&mut doc, "10").unwrap();
        let faces = doc.model().faces().count();
        // Ctrl, then the top end up another 5": the old end stays as a seam.
        tool.toggle_copy();
        assert!(tool.status().contains("Keeping the face"));
        let top = DVec3::new(0.75, 1.75, 10.0);
        tool.click(&mut doc, screen, at(screen, top), 1).unwrap();
        tool.enter(&mut doc, "5").unwrap();
        assert_eq!(height(&doc), 15.0);
        assert_eq!(doc.model().faces().count(), faces + 5, "the old end kept, four walls and a new end");
    }

    #[test]
    fn mouse_distance_follows_the_cursor_up_the_normal() {
        let (mut doc, camera, _) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        let center = DVec3::new(0.75, 1.75, 0.0);
        tool.click(&mut doc, screen, at(screen, center), 1).unwrap();
        tool.hover(&doc, screen, at(screen, center + DVec3::Z * 6.0));
        tool.click(&mut doc, screen, at(screen, center + DVec3::Z * 6.0), 1).unwrap();
        assert!((height(&doc) - 6.0).abs() < 0.01, "{}", height(&doc));
    }

    #[test]
    fn retyping_after_finishing_changes_the_length() {
        let (mut doc, camera, _) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        let center = DVec3::new(0.75, 1.75, 0.0);
        tool.click(&mut doc, screen, at(screen, center), 1).unwrap();
        tool.hover(&doc, screen, at(screen, center + DVec3::Z * 5.0));
        tool.enter(&mut doc, "96").unwrap();
        tool.enter(&mut doc, "8'").unwrap();
        assert_eq!(height(&doc), 96.0);
        tool.enter(&mut doc, "92 5/8").unwrap();
        assert_eq!(height(&doc), 92.625);
        // Still a single undo step back to the flat profile.
        doc.undo();
        assert_eq!(height(&doc), 0.0);
    }

    #[test]
    fn typing_pushes_the_way_the_mouse_went() {
        let (mut doc, camera, _) = setup();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        let center = DVec3::new(0.75, 1.75, 0.0);
        tool.click(&mut doc, screen, at(screen, center), 1).unwrap();
        tool.hover(&doc, screen, at(screen, center - DVec3::Z * 5.0));
        tool.enter(&mut doc, "10").unwrap();
        let (lo, _) = doc.bounds().unwrap();
        assert_eq!(lo.z, -10.0);
    }

    #[test]
    fn double_click_repeats_the_last_distance() {
        let mut doc = Document::default();
        let (a, b) = doc.edit(|m| {
            let a = m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z).unwrap();
            let b = m.add_rectangle(DVec3::new(5.0, 0.0, 0.0), DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z).unwrap();
            (a, b)
        });
        let mut camera = OrbitCamera { target: glam::Vec3::new(3.0, 1.75, 0.0), distance: 40.0, ..Default::default() };
        camera.set_view(StandardView::Iso);
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        let first = DVec3::new(0.75, 1.75, 0.0);
        tool.click(&mut doc, screen, at(screen, first), 1).unwrap();
        tool.hover(&doc, screen, at(screen, first + DVec3::Z));
        tool.enter(&mut doc, "12").unwrap();
        // Double-click the second profile: its first click starts, the second repeats 12".
        let second = at(screen, DVec3::new(5.75, 1.75, 0.0));
        tool.click(&mut doc, screen, second, 1).unwrap();
        tool.click(&mut doc, screen, second, 2).unwrap();
        assert!(!tool.is_busy());
        // Both profiles became 12" boards, each auto-grouped.
        let view = doc.view().model();
        let tops = view.faces().filter(|(_, f)| (view.vertex(f.outer[0]).z - 12.0).abs() < 1e-9).count();
        assert_eq!(tops, 2);
        assert_eq!(doc.container().instances().count(), 2);
        assert!(doc.model().face(a).is_none() && doc.model().face(b).is_none());
    }

    #[test]
    fn faces_inside_groups_need_the_group_opened_first() {
        let (mut doc, camera, face) = setup();
        let group = doc.push_pull(face, 10.0, true).unwrap().unwrap();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        let top = DVec3::new(0.75, 1.75, 10.0);
        let error = tool.click(&mut doc, screen, at(screen, top), 1).unwrap_err();
        assert!(error.contains("Double-click the group"), "{error}");
        // Inside the group, the top face can be pulled; the board stays one group.
        doc.enter(group);
        let screen = Screen::in_context(&camera, SIZE, doc.context_transform());
        tool.click(&mut doc, screen, at(screen, top), 1).unwrap();
        tool.hover(&doc, screen, at(screen, top + DVec3::Z * 3.0));
        tool.enter(&mut doc, "2").unwrap();
        assert_eq!(doc.bounds().unwrap().1.z, 12.0);
        assert_eq!(doc.scene().root.instances().count(), 1);
    }

    #[test]
    fn failed_push_leaves_the_model_and_tool_ready() {
        let (mut doc, camera, face) = setup();
        doc.edit(|m| m.push_pull(face, 10.0)).unwrap();
        let version = doc.model_version();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = PushPullTool::default();
        // Click the top face, then try to push it through the bottom.
        let top = DVec3::new(0.75, 1.75, 10.0);
        tool.click(&mut doc, screen, at(screen, top), 1).unwrap();
        tool.hover(&doc, screen, at(screen, top - DVec3::Z * 3.0));
        assert!(tool.enter(&mut doc, "20").is_err());
        assert_eq!(doc.model_version(), version);
        assert!(tool.is_busy());
        tool.enter(&mut doc, "4").unwrap();
        assert_eq!(height(&doc), 6.0);
    }
}
