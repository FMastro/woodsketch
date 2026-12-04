//! The Axes tool, as in SketchUp: move and turn the drawing's red, green and blue axes so a
//! part built at an angle can be worked on square.
//!
//! Three clicks: the origin, then which way red points, then which side green is on. Blue is
//! the right-handed third of the two, so the drawing can never be turned inside out. A
//! double-click moves the axes to that point and leaves them pointing the way they already
//! point, which is what SketchUp's does and the common case -- working at the corner of a part
//! that is square to the world after all.
//!
//! Each click snaps, so the axes land on real corners and run along real edges: axes set by eye
//! would be worse than none, since everything typed afterwards is read against them. Setting
//! them is an edit ([`Document::set_axes`]), so Ctrl+Z puts them back.

use glam::{DVec3, Vec2};
use woodsketch_doc::axes::Axes;
use woodsketch_doc::{Document, EPS};
use woodsketch_i18n::t;

use crate::pick::{Screen, Snap, snap};
use crate::{Axis, Overlay};

/// How far from the origin a click has to be to say which way an axis points.
const FAR_ENOUGH: f64 = 1e-6;

#[derive(Default)]
pub struct AxesTool {
    hover: Option<Snap>,
    /// Where the origin will be, once it has been clicked.
    origin: Option<DVec3>,
    /// Which way red points, once that has been clicked too.
    red: Option<DVec3>,
}

impl AxesTool {
    pub fn is_busy(&self) -> bool {
        self.origin.is_some()
    }

    pub fn cancel(&mut self) {
        self.origin = None;
        self.red = None;
    }

    pub fn hover(&mut self, doc: &Document, screen: Screen<'_>, cursor: Vec2) {
        self.hover = snap(doc.view().model(), screen, cursor, None);
    }

    pub fn click(&mut self, doc: &mut Document, screen: Screen<'_>, cursor: Vec2, count: u8) -> Result<(), String> {
        self.hover(doc, screen, cursor);
        let Some(at) = self.hover.map(|h| h.point) else { return Ok(()) };
        // A double-click takes the axes to that point and leaves them turned as they are.
        if count > 1 && self.origin.is_none() {
            doc.set_axes(doc.axes().at(at));
            return Ok(());
        }
        match (self.origin, self.red) {
            (None, _) => {
                self.origin = Some(at);
                self.red = None;
                Ok(())
            }
            (Some(origin), None) => {
                let red = at - origin;
                if red.length() < FAR_ENOUGH {
                    return Err(t!("tool-axes-move-away"));
                }
                self.red = Some(red.normalize());
                Ok(())
            }
            (Some(origin), Some(red)) => {
                let Some(axes) = Axes::new(origin, red, at - origin) else {
                    return Err(t!("tool-axes-green-elsewhere"));
                };
                doc.set_axes(axes);
                self.cancel();
                Ok(())
            }
        }
    }

    /// Back to the world's own axes (Tools > Reset Axes, SketchUp's right-click Reset).
    pub fn reset(&mut self, doc: &mut Document) {
        self.cancel();
        doc.set_axes(Axes::WORLD);
    }

    pub fn status(&self) -> String {
        match (self.origin, self.red) {
            (None, _) => t!("tool-axes-pick-origin"),
            (Some(_), None) => t!("tool-axes-pick-red"),
            (Some(_), Some(_)) => t!("tool-axes-pick-green"),
        }
    }

    pub fn overlay(&self, doc: &Document, overlay: &mut Overlay) {
        overlay.snap = self.hover;
        let Some(origin) = self.origin else { return };
        // How long to draw them: far enough to be read against the drawing, whatever its size.
        let reach = doc.bounds().map_or(24.0, |(lo, hi)| ((hi - lo).length() * 0.5).max(1.0));
        let at = self.hover.map(|h| h.point);
        match self.red {
            None => {
                // Choosing red: it runs to the cursor, and the axes it would make are drawn.
                if let Some(red) = at.map(|p| p - origin).filter(|r| r.length() > EPS).and_then(DVec3::try_normalize) {
                    draw(overlay, origin, red, red.cross(nearest_up(red)), reach);
                }
            }
            Some(red) => match at.and_then(|p| Axes::new(origin, red, p - origin)) {
                Some(axes) => draw(overlay, origin, axes.red, axes.green, reach),
                None => draw(overlay, origin, red, red.cross(nearest_up(red)), reach),
            },
        }
    }
}

/// The three axes as lines from the origin, each in its own colour.
fn draw(overlay: &mut Overlay, origin: DVec3, red: DVec3, green: DVec3, reach: f64) {
    for (dir, axis) in [(red, Axis::X), (green, Axis::Y), (red.cross(green), Axis::Z)] {
        overlay.axis_lines.push((origin, origin + dir * reach, axis));
    }
}

/// A sensible green while only red is known: square to red and as near to standing up as it can
/// be, so the drawn axes don't spin about red as the cursor moves.
fn nearest_up(red: DVec3) -> DVec3 {
    let up = if red.cross(DVec3::Z).length() > 0.1 { DVec3::Z } else { DVec3::Y };
    red.cross(up).try_normalize().unwrap_or(DVec3::Y)
}

#[cfg(test)]
mod tests {
    use glam::Vec2;
    use woodsketch_doc::axes::Axes;
    use woodsketch_view::{OrbitCamera, StandardView};

    use super::*;
    use crate::pick::Screen;

    const SIZE: Vec2 = Vec2::new(1000.0, 800.0);

    /// A board turned 30 degrees about blue, and axes set along it: red runs down the board, and
    /// `3,0,0` typed afterwards runs down it too.
    #[test]
    fn three_clicks_turn_the_axes_and_a_typed_vector_follows() {
        use glam::{DAffine3, DVec3};

        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 6.0, DVec3::Z)).unwrap();
        let board = doc.push_pull(face, 1.5, true).unwrap().unwrap();
        let turn = DAffine3::from_rotation_z(30f64.to_radians());
        doc.transform_entities(&[woodsketch_doc::Entity::Instance(board)], &[turn], false).unwrap();

        let mut camera = OrbitCamera { target: glam::Vec3::new(10.0, 3.0, 1.5), distance: 90.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let mut tool = AxesTool::default();
        let click = |tool: &mut AxesTool, doc: &mut Document, at: DVec3| {
            let screen = Screen::new(&camera, SIZE);
            let cursor = camera.project(at.as_vec3(), SIZE).expect("on screen");
            tool.click(doc, screen, cursor, 1)
        };
        // Three corners of the board's top face: the near one, then along its length, then
        // across it. The top rather than the bottom because seen from above they are the same
        // place on screen, and it is the top one the snap finds.
        let corner = turn.transform_point3(DVec3::new(0.0, 0.0, 1.5));
        let along = turn.transform_point3(DVec3::new(24.0, 0.0, 1.5));
        let across = turn.transform_point3(DVec3::new(0.0, 6.0, 1.5));
        click(&mut tool, &mut doc, corner).expect("the origin");
        click(&mut tool, &mut doc, along).expect("red");
        assert!(tool.is_busy(), "still choosing green");
        click(&mut tool, &mut doc, across).expect("green");
        assert!(!tool.is_busy(), "done in three clicks");

        let axes = doc.axes();
        assert!(!axes.is_world());
        assert!((axes.red - turn.transform_vector3(DVec3::X)).length() < 1e-9, "red runs down the board: {}", axes.red);
        assert!((axes.green - turn.transform_vector3(DVec3::Y)).length() < 1e-9, "green across it: {}", axes.green);
        assert!((axes.blue() - DVec3::Z).length() < 1e-9, "blue still up: {}", axes.blue());
        assert_eq!(axes.origin, corner);

        // What the axes are for: typed numbers read against the part, not the world.
        woodsketch_doc::axes::follow(axes);
        let typed = crate::move_tool::parse_offset("<3,0,0>", DVec3::ZERO, DVec3::ZERO).expect("a vector");
        assert!((typed - turn.transform_vector3(DVec3::X * 3.0)).length() < 1e-9, "three inches down the board: {typed}");
        assert!((Axis::X.dir() - axes.red).length() < 1e-9, "and red is the board's way now");
        woodsketch_doc::axes::follow(Axes::WORLD);

        // Undone in one step, axes being part of the drawing.
        doc.undo();
        assert!(doc.axes().is_world(), "Ctrl+Z puts them back");
    }

    /// A double-click moves them and leaves them pointing where they pointed.
    #[test]
    fn a_double_click_moves_the_axes_without_turning_them() {
        use glam::DVec3;

        let mut doc = Document::default();
        doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 6.0, DVec3::Z));
        let turned = Axes::new(DVec3::ZERO, DVec3::new(1.0, 1.0, 0.0), DVec3::Y).unwrap();
        doc.set_axes(turned);

        let mut camera = OrbitCamera { target: glam::Vec3::new(12.0, 3.0, 0.0), distance: 90.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let screen = Screen::new(&camera, SIZE);
        let corner = DVec3::new(24.0, 6.0, 0.0);
        let cursor = camera.project(corner.as_vec3(), SIZE).unwrap();
        let mut tool = AxesTool::default();
        tool.click(&mut doc, screen, cursor, 2).expect("a double-click");

        assert_eq!(doc.axes().origin, corner, "moved to the corner");
        assert_eq!(doc.axes().red, turned.red, "pointing the way they pointed");
        assert!(!tool.is_busy(), "and nothing left in hand");
    }

    /// Red and green along one line says so rather than making axes that are no axes.
    #[test]
    fn green_has_to_be_somewhere_else() {
        use glam::DVec3;

        let mut doc = Document::default();
        doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 6.0, DVec3::Z));
        let mut camera = OrbitCamera { target: glam::Vec3::new(12.0, 3.0, 0.0), distance: 90.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let mut tool = AxesTool::default();
        let click = |tool: &mut AxesTool, doc: &mut Document, at: DVec3| {
            let screen = Screen::new(&camera, SIZE);
            tool.click(doc, screen, camera.project(at.as_vec3(), SIZE).expect("on screen"), 1)
        };
        click(&mut tool, &mut doc, DVec3::ZERO).unwrap();
        click(&mut tool, &mut doc, DVec3::new(24.0, 0.0, 0.0)).unwrap();
        // The origin again: no green direction at all, and nothing is set.
        assert!(click(&mut tool, &mut doc, DVec3::ZERO).is_err(), "no green there");
        assert!(doc.axes().is_world(), "the drawing's axes are untouched");
        assert!(tool.is_busy(), "still asking for green");
    }
}
