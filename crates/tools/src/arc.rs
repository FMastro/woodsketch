//! The Arc tool (A), SketchUp's 2-point arc. Click the start, click the end (or type the chord
//! length), then move to bulge it out and click, or type the bulge. `5r` sets the radius
//! instead, `24s` the number of sides (12 by default). Typing right after drawing changes the
//! arc just drawn. An arc across a face's corner splits off the corner, ready to push away.

use glam::{DVec3, Vec2};
use woodsketch_doc::curves::{ARC_SEGMENTS, arc_points};
use woodsketch_doc::units::{format_length, parse_length};
use woodsketch_doc::{Document, EPS};
use woodsketch_i18n::t;

use crate::carry::Carry;
use crate::circle::parse_segments;
use crate::infer::{self, Hints, Query, Target};
use crate::move_tool::parse_offset;
use crate::pick::{Screen, Snap, snap};
use crate::{Guide, Measurement, Overlay};

pub struct ArcTool {
    stage: Stage,
    hover: Option<Snap>,
    segments: u32,
    last: Option<Drawn>,
    /// Points and edges passed over, for inferring the end (as Line does).
    hints: Hints,
    /// Where the end landed, and why.
    target: Option<Target>,
}

#[derive(Clone, Copy)]
enum Stage {
    Start,
    /// The first end is placed; `end` follows the cursor.
    End {
        a: DVec3,
        normal: DVec3,
        end: DVec3,
    },
    /// Both ends placed; `bulge` (signed across the chord) follows the cursor.
    Bulge {
        a: DVec3,
        b: DVec3,
        normal: DVec3,
        bulge: f64,
    },
}

#[derive(Clone, Copy)]
struct Drawn {
    a: DVec3,
    b: DVec3,
    normal: DVec3,
    bulge: f64,
    model_version: u64,
}

impl Default for ArcTool {
    fn default() -> Self {
        Self { stage: Stage::Start, hover: None, segments: ARC_SEGMENTS, last: None, hints: Hints::default(), target: None }
    }
}

/// The direction across the chord from `a` to `b` that a positive bulge goes.
fn across(a: DVec3, b: DVec3, normal: DVec3) -> DVec3 {
    normal.cross(b - a).normalize_or_zero()
}

fn points(a: DVec3, b: DVec3, normal: DVec3, bulge: f64, segments: u32) -> Vec<DVec3> {
    let side = across(a, b, normal) * bulge.signum();
    arc_points(a, b, normal, bulge.abs(), side, segments)
}

impl ArcTool {
    pub fn is_busy(&self) -> bool {
        !matches!(self.stage, Stage::Start)
    }

    pub fn cancel(&mut self) {
        self.stage = Stage::Start;
        self.last = None;
    }

    /// Say the arc being sized again in the container outside the group being closed, forgetting
    /// what hovering inside it found.
    pub fn migrate_context(&mut self, carry: &Carry) {
        self.hover = None;
        self.hints = Hints::default();
        self.target = None;
        // The arc drawn a moment ago is the old container's, and typing can't reshape it from
        // out here.
        self.last = None;
        match &mut self.stage {
            Stage::Start => {}
            Stage::End { a, normal, end } => {
                *a = carry.point(*a);
                *end = carry.point(*end);
                *normal = carry.normal(*normal);
            }
            Stage::Bulge { a, b, normal, bulge } => {
                *a = carry.point(*a);
                *b = carry.point(*b);
                *normal = carry.normal(*normal);
                // Signed across the chord, so it grows with the group but keeps its side: only
                // a hop that keeps its hand gets this far.
                *bulge = carry.length(*bulge);
            }
        }
    }

    pub fn hover(&mut self, doc: &Document, screen: Screen<'_>, cursor: Vec2) {
        let model = doc.view().model();
        match &mut self.stage {
            Stage::Start => {
                self.hover = snap(model, screen, cursor, None);
                self.hints.note(self.hover.as_ref());
            }
            Stage::End { a, normal, end } => {
                // Inferred like a line from the start: axes, parallel or perpendicular to an edge
                // passed over, lined up with a point; kept in the arc's plane.
                let (base, n) = (*a, *normal);
                let query = Query { base, hints: &self.hints, lock: None, plane_normal: n, current: *end };
                let target = infer::target(model, screen, cursor, &query, |_| false, |ray| ray.hit_plane(base, n).map(|p| (p, None)));
                self.hints.note_target(&target);
                let mut target = target;
                if target.direction.is_some_and(|d| d.dir.dot(n).abs() > 1e-6) {
                    // Out of the plane: just where the cursor meets it.
                    target = Target { point: screen.ray(cursor).hit_plane(base, n).unwrap_or(*end), ..Target::default() };
                }
                *end = target.point - n * (target.point - base).dot(n);
                self.hover = target.snap;
                self.target = Some(target);
            }
            Stage::Bulge { a, b, normal, bulge } => {
                self.hover = snap(model, screen, cursor, Some((*a, *normal)));
                if let Some(h) = self.hover {
                    *bulge = (h.point - (*a + *b) * 0.5).dot(across(*a, *b, *normal));
                }
            }
        }
    }

    pub fn click(&mut self, doc: &mut Document, screen: Screen<'_>, cursor: Vec2) -> Result<(), String> {
        self.hover(doc, screen, cursor);
        match self.stage {
            Stage::Start => {
                if let Some(h) = self.hover {
                    self.last = None;
                    self.stage = Stage::End { a: h.point, normal: h.normal, end: h.point };
                }
                Ok(())
            }
            Stage::End { a, normal, end } => self.set_end(a, normal, end),
            Stage::Bulge { a, b, normal, bulge } => self.draw(doc, a, b, normal, bulge),
        }
    }

    pub fn enter(&mut self, doc: &mut Document, typed: &str) -> Result<(), String> {
        if let Some(segments) = parse_segments(typed) {
            self.segments = segments?;
            return match self.last {
                Some(l) if l.model_version == doc.model_version() => {
                    doc.undo();
                    self.draw(doc, l.a, l.b, l.normal, l.bulge)
                }
                _ => Ok(()),
            };
        }
        // `[x,y,z]` before the first click: the arc starts there, lying flat.
        if matches!(self.stage, Stage::Start) && typed.trim().starts_with('[') {
            let a = parse_offset(typed, DVec3::ZERO, DVec3::ZERO)?;
            self.last = None;
            self.stage = Stage::End { a, normal: DVec3::Z, end: a };
            return Ok(());
        }
        match self.stage {
            Stage::Start => match self.last {
                Some(l) if l.model_version == doc.model_version() => {
                    let bulge = Self::typed_bulge(typed, l.a, l.b, l.bulge)?;
                    doc.undo();
                    self.draw(doc, l.a, l.b, l.normal, bulge)
                }
                _ => Err(t!("tool-arc-click-start-end")),
            },
            Stage::End { a, normal, end } => {
                let offset = parse_offset(typed, end - a, a)?;
                self.set_end(a, normal, a + offset)
            }
            Stage::Bulge { a, b, normal, bulge } => {
                let bulge = Self::typed_bulge(typed, a, b, bulge)?;
                self.draw(doc, a, b, normal, bulge)
            }
        }
    }

    /// A typed bulge, or with `r` a radius; on the side the arc currently bulges to.
    fn typed_bulge(typed: &str, a: DVec3, b: DVec3, current: f64) -> Result<f64, String> {
        let typed = typed.trim();
        let sign = if current < 0.0 { -1.0 } else { 1.0 };
        if let Some(radius) = typed.strip_suffix(['r', 'R']) {
            let radius = parse_length(radius).map_err(|e| e.to_string())?.abs();
            let half = a.distance(b) * 0.5;
            if radius < half - EPS {
                return Err(t!("tool-arc-radius-min", "half" => format_length(half)));
            }
            return Ok(sign * (radius - (radius * radius - half * half).max(0.0).sqrt()));
        }
        Ok(sign * parse_length(typed).map_err(|e| e.to_string())?.abs())
    }

    pub fn status(&self) -> String {
        let sides = self.segments;
        match self.stage {
            Stage::Start => t!("tool-arc-start", "sides" => sides),
            Stage::End { .. } => t!("tool-arc-end"),
            Stage::Bulge { .. } => t!("tool-arc-bulge"),
        }
    }

    pub fn measurement_label(&self) -> String {
        match self.stage {
            Stage::End { .. } => t!("measure-length"),
            _ => t!("measure-bulge"),
        }
    }

    pub fn measured(&self) -> Measurement {
        match (self.stage, self.last) {
            (Stage::End { a, end, .. }, _) => Measurement::Length(a.distance(end)),
            (Stage::Bulge { bulge, .. }, _) => Measurement::Length(bulge.abs()),
            (Stage::Start, Some(last)) => Measurement::Length(last.bulge.abs()),
            _ => Measurement::Nothing,
        }
    }

    pub fn overlay(&self, overlay: &mut Overlay) {
        overlay.snap = self.hover;
        match self.stage {
            Stage::Start => {}
            Stage::End { a, end, .. } => {
                let target = self.target.unwrap_or_default();
                overlay.guide = Some(Guide { from: a, to: end, along: target.direction.map(|d| d.along) });
                overlay.alignment = target.from.map(|(anchor, axis)| (anchor, end, axis));
            }
            Stage::Bulge { a, b, normal, bulge } => {
                for w in points(a, b, normal, bulge, self.segments).windows(2) {
                    overlay.lines.push([w[0], w[1]]);
                }
            }
        }
    }

    fn set_end(&mut self, a: DVec3, normal: DVec3, b: DVec3) -> Result<(), String> {
        if a.distance(b) < EPS {
            return Err(t!("tool-arc-end-away"));
        }
        self.stage = Stage::Bulge { a, b, normal, bulge: 0.0 };
        Ok(())
    }

    fn draw(&mut self, doc: &mut Document, a: DVec3, b: DVec3, normal: DVec3, bulge: f64) -> Result<(), String> {
        let points = points(a, b, normal, bulge, self.segments);
        doc.edit(|m| m.draw_polyline(&points, normal));
        self.stage = Stage::Start;
        self.last = Some(Drawn { a, b, normal, bulge, model_version: doc.model_version() });
        Ok(())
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

    #[test]
    fn a_typed_start_then_end_and_bulge() {
        let mut doc = Document::default();
        let mut tool = ArcTool::default();
        tool.enter(&mut doc, "[0,0,0]").unwrap();
        tool.enter(&mut doc, "[6,0,0]").unwrap();
        tool.enter(&mut doc, "1").unwrap();
        let xs: Vec<f64> = doc.model().vertices().map(|(_, p)| p.x).collect();
        assert!(xs.iter().any(|x| x.abs() < 1e-9) && xs.iter().any(|x| (x - 6.0).abs() < 1e-9), "{xs:?}");
    }

    #[test]
    fn the_end_follows_the_red_axis_from_the_start() {
        let mut doc = Document::default();
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = ArcTool::default();
        tool.click(&mut doc, screen, at(screen, 0.0, 0.0)).unwrap();
        tool.hover(&doc, screen, at(screen, 6.0, 0.15));
        let Stage::End { end, .. } = tool.stage else { panic!() };
        assert!(end.y.abs() < 1e-9 && (end.x - 6.0).abs() < 0.2, "on red: {end}");
        assert!(tool.target.unwrap().direction.is_some());
    }

    #[test]
    fn round_a_corner_with_a_typed_radius() {
        let mut doc = Document::default();
        doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 10.0, DVec3::Y * 10.0, DVec3::Z));
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = ArcTool::default();
        // Points 2" from the (10, 10) corner, on its two edges.
        tool.click(&mut doc, screen, at(screen, 8.0, 10.0)).unwrap();
        tool.click(&mut doc, screen, at(screen, 10.0, 8.0)).unwrap();
        tool.hover(&doc, screen, at(screen, 9.8, 9.8));
        tool.enter(&mut doc, "2r").unwrap();
        assert_eq!(doc.model().faces().count(), 2, "the corner is split off");
        let corner = DVec3::new(8.0, 8.0, 0.0);
        let on_arc = doc.model().vertices().filter(|(_, p)| (p.distance(corner) - 2.0).abs() < 1e-6).count();
        assert_eq!(on_arc, 13, "a quarter circle of radius 2 in 12 pieces");
        // 6 sides now, as one undo step.
        tool.enter(&mut doc, "6s").unwrap();
        let on_arc = doc.model().vertices().filter(|(_, p)| (p.distance(corner) - 2.0).abs() < 1e-6).count();
        assert_eq!(on_arc, 7);
        doc.undo();
        assert_eq!(doc.model().faces().count(), 1);
    }

    #[test]
    fn bulge_follows_the_mouse_side() {
        let mut doc = Document::default();
        let camera = camera();
        let screen = Screen::new(&camera, SIZE);
        let mut tool = ArcTool::default();
        tool.click(&mut doc, screen, at(screen, 0.0, 0.0)).unwrap();
        tool.click(&mut doc, screen, at(screen, 4.0, 0.0)).unwrap();
        tool.hover(&doc, screen, at(screen, 2.0, -1.0));
        tool.enter(&mut doc, "2").unwrap();
        let (lo, hi) = doc.model().bounds().unwrap();
        // The clicked end is only as exact as the mouse.
        assert!((lo.y + 2.0).abs() < 1e-3 && hi.y.abs() < 1e-3, "a half circle below: {lo} {hi}");
    }
}
