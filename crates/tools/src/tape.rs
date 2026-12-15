//! The Tape Measure tool (T), as in SketchUp: three modes, cycled by tapping Ctrl, each named
//! beside the pointer.
//!
//! - **Create Guide Lines** (the default). Start on an edge (anywhere on it) or a guide line
//!   and move away: the tape runs perpendicular from the edge to the cursor, and a guide line
//!   parallel to the edge follows at that distance. Started on a point instead, the guide line
//!   runs through both points.
//! - **Create Guide Points**: measures from the start to the end and leaves a guide point there.
//! - **Measure**: just measures; hovering an edge shows its length.
//!
//! Click, or type the distance; typing right after placing a guide moves it.

use glam::{DVec3, Vec2};
use woodsketch_doc::units::parse_length;
use woodsketch_doc::{Document, EPS, Guide};
use woodsketch_i18n::t;

use crate::infer::{self, Direction, Hints, Query, Target};
use crate::move_tool::parse_offset;
use crate::pick::{Screen, Snap, hit_edge, snap};
use crate::{Axis, Measurement, Overlay, SnapKind};

/// What the tape leaves behind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TapeMode {
    #[default]
    GuideLine,
    GuidePoint,
    Measure,
}

impl TapeMode {
    /// The next mode, for Ctrl.
    pub fn next(self) -> Self {
        match self {
            Self::GuideLine => Self::GuidePoint,
            Self::GuidePoint => Self::Measure,
            Self::Measure => Self::GuideLine,
        }
    }

    /// Beside the pointer (SketchUp shows a cursor for each mode).
    pub fn cursor_note(self) -> String {
        match self {
            Self::GuideLine => t!("tape-note-guide-line"),
            Self::GuidePoint => t!("tape-note-guide-point"),
            Self::Measure => t!("tape-note-measure"),
        }
    }
}

#[derive(Default)]
pub struct TapeTool {
    pub mode: TapeMode,
    start: Option<Start>,
    hover: Option<Snap>,
    /// Where the tape ends, and why.
    end: Option<Target>,
    /// Locked with an arrow key.
    lock: Option<Direction>,
    /// Locked by holding Shift while a direction showed.
    shift_lock: Option<Direction>,
    shift: bool,
    /// The edge and point the cursor last passed over.
    hints: Hints,
    /// The plane the tape started on (for "perpendicular").
    plane: DVec3,
    /// In Measure mode, the length of the edge under the cursor.
    edge_length: Option<f64>,
    /// The last measurement or guide, which typing can still change.
    last: Option<Done>,
}

#[derive(Clone, Copy)]
struct Start {
    point: DVec3,
    /// Started on an edge or guide line (making a guide line): its direction. The tape then
    /// measures straight across it.
    line: Option<DVec3>,
}

#[derive(Clone, Copy)]
struct Done {
    start: Start,
    mode: TapeMode,
    /// Offset from the start point (perpendicular to the line, for a guide line from an edge).
    offset: DVec3,
    /// The model version right after placing the guide; `None` if nothing was placed.
    model_version: Option<u64>,
    /// The model version when it was measured (typing a length then resizes the model).
    measured: u64,
}

impl TapeTool {
    pub fn is_busy(&self) -> bool {
        self.start.is_some()
    }

    pub fn cancel(&mut self) {
        self.start = None;
        self.end = None;
        self.lock = None;
        self.shift_lock = None;
        self.last = None;
    }

    /// Ctrl: Create Guide Lines → Create Guide Points → Measure → back.
    pub fn cycle_mode(&mut self) {
        self.mode = self.mode.next();
    }

    pub fn lock_axis(&mut self, axis: Axis) {
        let direction = Direction::axis(axis);
        self.lock = if self.lock == Some(direction) { None } else { Some(direction) };
    }

    /// Holding Shift locks the direction showing; letting go unlocks it.
    pub fn set_shift(&mut self, shift: bool) {
        self.shift = shift;
        if !shift {
            self.shift_lock = None;
        }
    }

    pub fn hover(&mut self, doc: &Document, screen: Screen<'_>, cursor: Vec2) {
        let model = doc.view().model();
        let Some(start) = self.start else {
            self.hover = snap(model, screen, cursor, None);
            self.hints.note(self.hover.as_ref());
            // Measure mode reads out the length of the edge under the cursor.
            self.edge_length = (self.mode == TapeMode::Measure).then(|| hit_edge(model, screen, cursor)).flatten().and_then(|id| model.edge(id)).map(|e| {
                let [a, b] = model.edge_points(e);
                a.distance(b)
            });
            return;
        };
        let base = start.point;
        let query =
            Query { base, hints: &self.hints, lock: self.lock.or(self.shift_lock), plane_normal: self.plane, current: self.end.map_or(base, |t| t.point) };
        let target = infer::target(
            model,
            screen,
            cursor,
            &query,
            |_| false,
            |ray| {
                let surface = snap(model, screen, cursor, None).filter(|s| s.kind == SnapKind::OnFace);
                // Off any face: a guide line's offset stays level when its edge is level (laying out
                // on the floor), otherwise the tape runs in the plane facing the camera.
                let level = start.line.is_some_and(|d| d.z.abs() < 1e-9);
                surface
                    .map(|s| (s.point, Some(s)))
                    .or_else(|| level.then(|| ray.hit_plane(base, DVec3::Z)).flatten().map(|p| (p, None)))
                    .or_else(|| ray.hit_plane(base, -screen.forward()).map(|p| (p, None)))
            },
        );
        if self.shift && self.shift_lock.is_none() {
            self.shift_lock = target.direction;
        }
        self.hints.note_target(&target);
        self.hover = target.snap;
        self.end = Some(target);
    }

    pub fn click(&mut self, doc: &mut Document, screen: Screen<'_>, cursor: Vec2) -> Result<(), String> {
        self.hover(doc, screen, cursor);
        match self.start {
            None => {
                let Some(hover) = self.hover else { return Ok(()) };
                self.last = None;
                // Guide lines started anywhere on an edge (its middle too) run parallel to it.
                let on_line = matches!(hover.kind, SnapKind::OnEdge | SnapKind::OnGuide | SnapKind::Midpoint);
                let line = hover.line.filter(|_| on_line && self.mode == TapeMode::GuideLine);
                self.start = Some(Start { point: hover.point, line });
                self.end = None;
                self.plane = hover.normal;
                // The edge it starts on is the one "perpendicular" refers to: the offset direction.
                if let Some(line) = line {
                    self.hints.edge = Some(line);
                }
                Ok(())
            }
            Some(start) => {
                let offset = self.offset();
                self.start = None;
                self.end = None;
                if offset.length() < EPS {
                    return Ok(());
                }
                self.place(doc, start, offset);
                Ok(())
            }
        }
    }

    /// A typed distance: places the guide being measured out, or moves the one just placed.
    pub fn enter(&mut self, doc: &mut Document, typed: &str) -> Result<(), String> {
        if let Some(start) = self.start {
            let offset = parse_offset(typed, self.direction(), start.point)?;
            let offset = Self::project(start, offset);
            if offset.length() < EPS {
                return Err(t!("tool-tape-show-direction"));
            }
            self.start = None;
            self.end = None;
            self.place(doc, start, offset);
            return Ok(());
        }
        // Just measured (Ctrl: Measure): a typed length resizes the model so that distance
        // becomes it.
        if let Some(last) = self.last.filter(|l| l.mode == TapeMode::Measure && l.measured == doc.model_version())
            && !typed.trim().starts_with('[')
        {
            let length = parse_length(typed).map_err(|e| e.to_string())?;
            let measured = last.offset.length();
            if measured < EPS || length <= EPS {
                return Err(t!("tool-tape-measure-first"));
            }
            doc.resize(length / measured).map_err(|e| e.to_string())?;
            self.last = None;
            return Ok(());
        }
        // `[x,y,z]` before the first click: measure from that point.
        if typed.trim().starts_with('[') {
            let point = parse_offset(typed, DVec3::ZERO, DVec3::ZERO)?;
            self.last = None;
            self.start = Some(Start { point, line: None });
            self.end = None;
            self.plane = DVec3::Z;
            return Ok(());
        }
        match self.last {
            Some(last) if last.model_version.is_some_and(|v| v == doc.model_version()) => {
                let offset = Self::project(last.start, parse_offset(typed, last.offset, last.start.point)?);
                if offset.length() < EPS {
                    return Err(t!("tool-tape-distance-positive"));
                }
                doc.undo();
                let mode = std::mem::replace(&mut self.mode, last.mode);
                self.place(doc, last.start, offset);
                self.mode = mode;
                Ok(())
            }
            _ => Err(t!("tool-tape-click-from")),
        }
    }

    pub fn status(&self) -> String {
        match (self.mode, self.start) {
            (TapeMode::GuideLine, None) => {
                t!("tool-tape-guide-lines")
            }
            (TapeMode::GuidePoint, None) => t!("tool-tape-guide-points"),
            (TapeMode::Measure, None) => t!("tool-tape-measure-mode"),
            (_, Some(Start { line: Some(_), .. })) => t!("tool-tape-move-away"),
            (TapeMode::Measure, Some(_)) => t!("tool-tape-click-to"),
            (_, Some(_)) => t!("tool-tape-click-to-or-type"),
        }
    }

    pub fn measured(&self) -> Measurement {
        if self.start.is_none()
            && let Some(length) = self.edge_length
        {
            return Measurement::Length(length);
        }
        let offset = if self.start.is_some() { self.offset() } else { self.last.map_or(DVec3::ZERO, |l| l.offset) };
        if self.start.is_none() && self.last.is_none() {
            return Measurement::Nothing;
        }
        Measurement::Length(offset.length())
    }

    pub fn overlay(&self, overlay: &mut Overlay) {
        overlay.snap = self.hover;
        overlay.cursor_note = Some(self.mode.cursor_note());
        let (Some(start), Some(end)) = (self.start, self.end) else { return };
        let offset = self.offset();
        // The tape stays pinned where it was clicked, whatever the cursor and the camera do
        // afterwards: the first point is the one thing a measurement has to be able to rely on.
        // From an edge it then runs straight across it, so its length is the offset the guide
        // line will sit at; the guide itself is previewed where it would land.
        let foot = start.point;
        let tip = foot + offset;
        overlay.lines.push([foot, tip]);
        let along = end.direction.map(|d| d.along);
        overlay.guide = Some(crate::Guide { from: foot, to: tip, along });
        overlay.alignment = end.from.map(|(anchor, axis)| (anchor, tip, axis));
        if offset.length() >= EPS
            && let Some(guide) = Self::guide(start, offset, self.mode)
        {
            overlay.guides.push((guide, true));
        }
    }

    /// The tape from the start point to the cursor; for a guide line from an edge, only the
    /// part across it.
    fn offset(&self) -> DVec3 {
        match (self.start, self.end) {
            (Some(start), Some(end)) => Self::project(start, end.point - start.point),
            _ => DVec3::ZERO,
        }
    }

    /// The direction typed distances go in.
    fn direction(&self) -> DVec3 {
        match self.end {
            Some(Target { point, direction: Some(d), .. }) if self.start.is_some_and(|s| (point - s.point).dot(d.dir) < 0.0) => -d.dir,
            Some(Target { direction: Some(d), .. }) => d.dir,
            _ => self.offset(),
        }
    }

    fn project(start: Start, offset: DVec3) -> DVec3 {
        match start.line {
            Some(dir) => offset - dir * offset.dot(dir),
            None => offset,
        }
    }

    /// The guide `mode` leaves for a tape from `start` across `offset`, if any.
    fn guide(start: Start, offset: DVec3, mode: TapeMode) -> Option<Guide> {
        match (mode, start.line) {
            (TapeMode::GuideLine, Some(dir)) => Some(Guide::Line { point: start.point + offset, dir }),
            (TapeMode::GuideLine, None) => Some(Guide::Line { point: start.point, dir: offset.normalize() }),
            (TapeMode::GuidePoint, _) => Some(Guide::Point(start.point + offset)),
            (TapeMode::Measure, _) => None,
        }
    }

    fn place(&mut self, doc: &mut Document, start: Start, offset: DVec3) {
        let measured = doc.model_version();
        let model_version = Self::guide(start, offset, self.mode).map(|guide| {
            doc.add_guide(guide);
            doc.model_version()
        });
        self.last = Some(Done { start, mode: self.mode, offset, model_version, measured });
    }
}

#[cfg(test)]
mod tests {
    use woodsketch_view::{OrbitCamera, StandardView};

    use super::*;

    const SIZE: Vec2 = Vec2::new(1000.0, 800.0);

    fn camera() -> OrbitCamera {
        let mut camera = OrbitCamera { target: glam::Vec3::new(5.0, 5.0, 0.0), distance: 40.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        camera
    }

    fn at(screen: Screen<'_>, x: f64, y: f64) -> Vec2 {
        screen.project(DVec3::new(x, y, 0.0)).unwrap()
    }

    fn board() -> Document {
        let mut doc = Document::default();
        doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 10.0, DVec3::Y * 10.0, DVec3::Z));
        doc
    }

    /// The Tape reaches every object, not just the one in hand: reported from the app as
    /// snapping "only to the object I have selected", with clicking into the air to deselect as
    /// the thing that made it work again. All three states are checked here -- nothing selected,
    /// another group selected, and inside a group looking out -- because the editing context is
    /// what deselecting changes, and it is the one that could plausibly narrow what is snappable.
    ///
    /// `View::build` is what makes the third case work: it brings everything outside the open
    /// container into that container's coordinates, so the snap is found in the frame the tool
    /// is working in. A selection is not part of that reckoning at all.
    #[test]
    fn the_tape_snaps_to_other_objects_selected_or_not_and_from_inside_a_group() {
        use woodsketch_doc::DefinitionKind;
        let mut doc = Document::default();
        let f = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 10.0, DVec3::Y * 10.0, DVec3::Z)).unwrap();
        doc.push_pull(f, 2.0, false).unwrap();
        doc.select_all();
        let a = doc.group_selection(DefinitionKind::Group).unwrap();
        doc.selection_mut().clear();
        // A second board well away from the first, left loose so it is "outside" group A.
        let f = doc.edit(|m| m.add_rectangle(DVec3::new(30.0, 0.0, 0.0), DVec3::X * 10.0, DVec3::Y * 10.0, DVec3::Z)).unwrap();
        doc.push_pull(f, 2.0, false).unwrap();

        let mut camera = camera();
        camera.distance = 200.0;
        camera.target = glam::Vec3::new(20.0, 5.0, 1.0);
        // A corner of the far board, in world coordinates.
        let corner = DVec3::new(30.0, 0.0, 2.0);
        let found = |doc: &Document| {
            let screen = Screen::in_context(&camera, SIZE, doc.context_transform());
            let local = doc.context_transform().inverse().transform_point3(corner);
            snap(doc.view().model(), screen, screen.project(local).unwrap(), None).map(|s| (s.kind, doc.context_transform().transform_point3(s.point)))
        };
        let reached = |doc: &Document, label: &str| {
            let (kind, point) = found(doc).unwrap_or_else(|| panic!("{label}: nothing to snap to"));
            assert_eq!(kind, SnapKind::Endpoint, "{label}");
            assert!(point.distance(corner) < 1e-6, "{label}: snapped to {point}, not {corner}");
        };

        reached(&doc, "top level, nothing selected");
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(a)]);
        reached(&doc, "top level, another group selected");
        doc.selection_mut().clear();
        assert!(doc.enter(a), "into board A");
        assert_eq!(doc.container().model.faces().count(), 6, "A's own six faces");
        assert_eq!(doc.view().model().faces().count(), 12, "and the board outside, brought in");
        reached(&doc, "inside group A, snapping at the board outside it");

        // And the tool itself, not just the snap: hovering there finds the same corner.
        let mut tool = TapeTool::default();
        let screen = Screen::in_context(&camera, SIZE, doc.context_transform());
        let local = doc.context_transform().inverse().transform_point3(corner);
        tool.hover(&doc, screen, screen.project(local).unwrap());
        let hover = tool.hover.as_ref().expect("the tape found it too");
        assert_eq!(hover.kind, SnapKind::Endpoint);
    }

    #[test]
    fn a_typed_start_point() {
        let mut doc = Document::default();
        let mut tool = TapeTool::default();
        tool.enter(&mut doc, "[3,4,0]").unwrap();
        assert!(tool.is_busy(), "measuring from there");
        tool.enter(&mut doc, "[3,10,0]").unwrap();
        let guides: Vec<Guide> = doc.model().guides().map(|(_, g)| g.clone()).collect();
        assert!(!guides.is_empty(), "placed: {guides:?}");
    }

    #[test]
    fn offsetting_from_an_edge_makes_a_parallel_guide_line() {
        let mut doc = board();
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = TapeTool::default();
        // On the bottom edge, away from its midpoint.
        tool.click(&mut doc, screen, at(screen, 2.5, 0.0) + Vec2::new(0.0, 2.0)).unwrap();
        tool.hover(&doc, screen, at(screen, 3.0, 4.0));
        tool.enter(&mut doc, "3 1/2").unwrap();
        let guides: Vec<Guide> = doc.model().guides().map(|(_, g)| g.clone()).collect();
        let [Guide::Line { point, dir }] = guides[..] else { panic!("{guides:?}") };
        assert!(dir.cross(DVec3::X).length() < 1e-9, "parallel to the edge");
        assert!((point.y - 3.5).abs() < 1e-9 && point.z.abs() < 1e-9, "{point}");
        assert_eq!(tool.measured().to_string(), "3 1/2\"");
        // Typing again moves it, in one undo step.
        tool.enter(&mut doc, "2").unwrap();
        let (_, &Guide::Line { point, .. }) = doc.model().guides().next().unwrap() else { panic!() };
        assert!((point.y - 2.0).abs() < 1e-9);
        assert_eq!(doc.model().guides().count(), 1);
    }

    #[test]
    fn measure_then_type_a_length_resizes_the_model() {
        let mut doc = board();
        let (lo, hi) = doc.bounds().unwrap();
        let mut tool = TapeTool { mode: TapeMode::Measure, ..Default::default() };
        tool.enter(&mut doc, &format!("[{},{},{}]", lo.x, lo.y, lo.z)).unwrap();
        tool.enter(&mut doc, &format!("[{},{},{}]", hi.x, lo.y, lo.z)).unwrap();
        let wide = hi.x - lo.x;
        tool.enter(&mut doc, &format!("{}", wide * 2.0)).unwrap();
        let (lo2, hi2) = doc.bounds().unwrap();
        assert!(((hi2.x - lo2.x) - wide * 2.0).abs() < 1e-9, "twice as wide");
        assert!(((hi2 - lo2) - (hi - lo) * 2.0).length() < 1e-9, "every way");
        doc.undo();
        assert!((doc.bounds().unwrap().1 - hi).length() < 1e-9, "one undo step");
    }

    #[test]
    fn a_guide_made_while_guides_are_hidden_shows_them() {
        let mut doc = board();
        doc.set_guides_hidden(true);
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = TapeTool::default();
        tool.click(&mut doc, screen, at(screen, 2.5, 0.0) + Vec2::new(0.0, 2.0)).unwrap();
        tool.hover(&doc, screen, at(screen, 3.0, 4.0));
        tool.enter(&mut doc, "2").unwrap();
        assert!(!doc.scene().guides_hidden, "shown, so the new guide is seen");
        doc.undo();
        assert!(doc.scene().guides_hidden, "one undo step puts it all back");
    }

    #[test]
    fn guide_lines_cross_edges_at_snappable_intersections() {
        let mut doc = board();
        doc.edit(|m| m.add_guide(Guide::Line { point: DVec3::new(0.0, 3.5, 0.0), dir: DVec3::X }));
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        // Near where the guide meets the right edge.
        let cursor = at(screen, 10.0, 3.5) + Vec2::new(4.0, 3.0);
        let found = snap(doc.view().model(), screen, cursor, None).unwrap();
        assert_eq!(found.kind, SnapKind::Intersection);
        assert!(found.point.abs_diff_eq(DVec3::new(10.0, 3.5, 0.0), 1e-9), "{}", found.point);
        // Further along it, the guide line itself.
        let along = at(screen, 13.0, 3.5) + Vec2::new(0.0, 3.0);
        assert_eq!(snap(doc.view().model(), screen, along, None).unwrap().kind, SnapKind::OnGuide);
    }

    #[test]
    fn ctrl_cycles_guide_lines_guide_points_and_measure() {
        let mut doc = board();
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = TapeTool::default();
        let note = |tool: &TapeTool| {
            let mut overlay = Overlay::default();
            tool.overlay(&mut overlay);
            overlay.cursor_note
        };
        assert_eq!(note(&tool).as_deref(), Some("+ Guide Line"));

        // Guide line from a corner: through both points.
        tool.click(&mut doc, screen, at(screen, 10.0, 10.0)).unwrap();
        tool.lock_axis(Axis::X);
        tool.hover(&doc, screen, at(screen, 14.0, 10.0));
        tool.enter(&mut doc, "24").unwrap();
        let guides: Vec<Guide> = doc.model().guides().map(|(_, g)| g.clone()).collect();
        assert_eq!(guides, vec![Guide::Line { point: DVec3::new(10.0, 10.0, 0.0), dir: DVec3::X }]);

        // Guide point.
        tool.cycle_mode();
        assert_eq!(note(&tool).as_deref(), Some("+ Guide Point"));
        tool.click(&mut doc, screen, at(screen, 10.0, 10.0)).unwrap();
        tool.hover(&doc, screen, at(screen, 14.0, 10.0));
        tool.enter(&mut doc, "24").unwrap();
        assert!(doc.model().guides().any(|(_, g)| *g == Guide::Point(DVec3::new(34.0, 10.0, 0.0))));

        // Measure: nothing added; hovering an edge reads its length.
        tool.cycle_mode();
        assert_eq!(note(&tool).as_deref(), Some("Measure"));
        let before = doc.model_version();
        tool.click(&mut doc, screen, at(screen, 0.0, 0.0)).unwrap();
        tool.click(&mut doc, screen, at(screen, 10.0, 0.0)).unwrap();
        assert_eq!(tool.measured().to_string(), "10\"");
        assert_eq!(doc.model_version(), before, "measuring changes nothing");
        tool.hover(&doc, screen, at(screen, 0.0, 6.0) + Vec2::new(2.0, 0.0));
        assert_eq!(tool.measured().to_string(), "10\"", "the hovered edge's length");

        tool.cycle_mode();
        assert_eq!(tool.mode, TapeMode::GuideLine);
    }

    #[test]
    fn from_an_edge_the_tape_runs_perpendicular_from_where_it_was_clicked() {
        let mut doc = board();
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = TapeTool::default();
        // Start on the bottom edge's midpoint: still a guide line parallel to the edge.
        tool.click(&mut doc, screen, at(screen, 5.0, 0.0)).unwrap();
        tool.hover(&doc, screen, at(screen, 8.0, 3.0));
        let mut overlay = Overlay::default();
        tool.overlay(&mut overlay);
        let [foot, tip] = overlay.lines[0];
        assert!((foot.y).abs() < 1e-9 && (foot.x - tip.x).abs() < 1e-9, "straight across from the edge: {foot} {tip}");
        assert!((foot.x - 5.0).abs() < 0.2, "from the point clicked, not from under the cursor: {foot}");
        tool.enter(&mut doc, "3").unwrap();
        let guide = doc.model().guides().next().unwrap().1.clone();
        let Guide::Line { point, dir } = guide else { panic!("{guide:?}") };
        assert!((point.y - 3.0).abs() < 1e-9 && dir.cross(DVec3::X).length() < 1e-9);
    }

    /// Reported from the app: "the tape's anchor moves all over the place" while looking for the
    /// far end of a measurement. Started on an edge, the anchor used to slide along it to stay
    /// under the cursor, so moving the mouse -- and orbiting, which moves where the far end
    /// lands -- dragged the point you had just clicked along with it. It stays put now.
    #[test]
    fn the_tape_stays_anchored_while_the_cursor_and_the_camera_move() {
        let mut doc = board();
        let mut camera = camera();
        let mut tool = TapeTool::default();
        let screen = Screen::new(&camera, SIZE);
        // A quarter along the bottom edge, clicked a little off it so it snaps to the edge
        // rather than to a corner or the midpoint.
        tool.click(&mut doc, screen, at(screen, 2.5, 0.0) + Vec2::new(0.0, 2.0)).unwrap();
        let anchor = |tool: &TapeTool| {
            let mut overlay = Overlay::default();
            tool.overlay(&mut overlay);
            overlay.lines.first().map(|line| line[0]).expect("a tape to look at")
        };
        tool.hover(&doc, screen, at(screen, 3.0, 4.0));
        let pinned = anchor(&tool);
        assert!(pinned.abs_diff_eq(DVec3::new(2.5, 0.0, 0.0), 0.05), "where it was clicked: {pinned}");

        for cursor in [at(screen, 9.0, 7.0), at(screen, 0.5, 9.5), at(screen, 2.6, 1.0)] {
            tool.hover(&doc, screen, cursor);
            let now = anchor(&tool);
            assert!(now.abs_diff_eq(pinned, 1e-9), "the cursor moved the anchor to {now}");
        }
        // And the camera: orbiting changes the plane the far end lands on, which is what used
        // to throw the anchor furthest.
        camera.orbit(Vec2::new(140.0, -60.0));
        let screen = Screen::new(&camera, SIZE);
        tool.hover(&doc, screen, at(screen, 6.0, 6.0));
        let now = anchor(&tool);
        assert!(now.abs_diff_eq(pinned, 1e-9), "orbiting moved the anchor to {now}");
    }

    #[test]
    fn guides_inside_a_closed_group_still_snap() {
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 4.0, DVec3::Y * 4.0, DVec3::Z)).unwrap();
        let board = doc.push_pull(face, 1.0, true).unwrap().unwrap();
        doc.enter(board);
        doc.edit(|m| m.add_guide(Guide::Line { point: DVec3::new(0.0, 8.0, 0.0), dir: DVec3::X }));
        doc.exit();
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let found = snap(doc.view().model(), screen, at(screen, 9.0, 8.0) + Vec2::new(0.0, 2.0), None).unwrap();
        assert_eq!(found.kind, SnapKind::OnGuide);
    }

    #[test]
    fn rectangles_start_at_guide_intersections() {
        let mut doc = Document::default();
        doc.edit(|m| m.add_guide(Guide::Line { point: DVec3::new(0.0, 2.0, 0.0), dir: DVec3::X }));
        doc.edit(|m| m.add_guide(Guide::Line { point: DVec3::new(3.0, 0.0, 0.0), dir: DVec3::Y }));
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let found = snap(doc.view().model(), screen, at(screen, 3.0, 2.0) + Vec2::new(3.0, 3.0), None).unwrap();
        assert_eq!(found.kind, SnapKind::Intersection);
        assert!(found.point.abs_diff_eq(DVec3::new(3.0, 2.0, 0.0), 1e-9));
    }
}
