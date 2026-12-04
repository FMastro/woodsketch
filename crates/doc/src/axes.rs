//! The drawing's own red, green and blue axes (SketchUp's Axes tool).
//!
//! Everything typed and every inference is read against these rather than against the world, so
//! a part built at an angle can be worked on square: `3,0,0` runs along the part, the arrow keys
//! lock to its own directions, and a rectangle drawn on it lies the way it does. The drawing
//! itself never moves -- only what "red" means does.
//!
//! The axes are **part of the drawing**: they are saved with it ([`crate::Scene::axes`]) and
//! changing them is an edit, one undo step, because a drawing dimensioned against moved axes
//! reads differently from the same geometry against the world ones. That is the opposite of the
//! camera, which is only how the drawing is looked at.
//!
//! Which way red points is a question asked all over `tools` -- by inference, by the arrow-key
//! locks, by Circle and Rotate for the plane to work in -- and threading an answer through every
//! one of them would be a parameter in thirty signatures for a thing that has one value at a
//! time. So it is kept per thread, as the drawing's units are and for the same reason
//! ([`crate::units::set_units`]): the window sets it from the drawing on screen each frame,
//! and a test sets it for itself. Nothing else reads it, so nothing else can disagree with it.

use std::cell::Cell;

use glam::{DAffine3, DMat3, DVec3};
use serde::{Deserialize, Serialize};

/// Where the axes stand and which way red and green point. Blue is the right-handed third, so a
/// drawing can never be turned inside out by moving its axes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Axes {
    pub origin: DVec3,
    pub red: DVec3,
    pub green: DVec3,
}

impl Default for Axes {
    fn default() -> Self {
        Self::WORLD
    }
}

impl Axes {
    pub const WORLD: Self = Self { origin: DVec3::ZERO, red: DVec3::X, green: DVec3::Y };

    /// Squared up from an origin and two directions: red as given, green turned square to it in
    /// the plane the two span. `None` where that leaves nothing to work with -- the two
    /// directions along one line, or either of them nothing at all.
    pub fn new(origin: DVec3, red: DVec3, green: DVec3) -> Option<Self> {
        let red = red.try_normalize()?;
        let blue = red.cross(green).try_normalize()?;
        let green = blue.cross(red);
        (origin.is_finite()).then_some(Self { origin, red, green })
    }

    /// Moved to `origin`, pointing the way they already point.
    pub fn at(self, origin: DVec3) -> Self {
        Self { origin, ..self }
    }

    pub fn blue(&self) -> DVec3 {
        self.red.cross(self.green)
    }

    /// Whether these are the world's own axes, which is what View > Axes and Reset ask.
    pub fn is_world(&self) -> bool {
        self.origin.length() < crate::EPS && (self.red - DVec3::X).length() < 1e-9 && (self.green - DVec3::Y).length() < 1e-9
    }

    /// A direction said in these axes (`1,0,0` is red), in the drawing's coordinates.
    pub fn vector(&self, v: DVec3) -> DVec3 {
        self.red * v.x + self.green * v.y + self.blue() * v.z
    }

    /// A point said in these axes, in the drawing's coordinates.
    pub fn point(&self, p: DVec3) -> DVec3 {
        self.origin + self.vector(p)
    }

    /// The other way about: what a point in the drawing is called in these axes.
    pub fn of_point(&self, world: DVec3) -> DVec3 {
        let from = world - self.origin;
        DVec3::new(from.dot(self.red), from.dot(self.green), from.dot(self.blue()))
    }

    /// These axes as a placement, for drawing them and for anything that wants one transform.
    pub fn transform(&self) -> DAffine3 {
        DAffine3::from_mat3_translation(DMat3::from_cols(self.red, self.green, self.blue()), self.origin)
    }
}

thread_local! {
    // Per thread: the window's thread follows the drawing on screen; tests running side by side
    // don't share it, and a program building a recipe never sets it and so works in the world's.
    static AXES: Cell<Axes> = const { Cell::new(Axes::WORLD) };
}

/// Read every direction and typed coordinate against `axes` (on this thread).
pub fn follow(axes: Axes) {
    AXES.with(|a| a.set(axes));
}

/// The axes in force. [`Axes::WORLD`] unless something has said otherwise.
pub fn current() -> Axes {
    AXES.with(Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_are_squared_up_and_right_handed() {
        let world = Axes::WORLD;
        assert!(world.is_world());
        assert_eq!(world.blue(), DVec3::Z);

        // Green need not be square to red: it says which side green is, and is turned square.
        let turned = Axes::new(DVec3::new(1.0, 2.0, 3.0), DVec3::new(1.0, 1.0, 0.0), DVec3::new(0.0, 4.0, 0.0)).expect("two directions");
        assert!((turned.red - DVec3::new(1.0, 1.0, 0.0).normalize()).length() < 1e-12, "red as given: {}", turned.red);
        assert!(turned.red.dot(turned.green).abs() < 1e-12, "green squared to it: {}", turned.green);
        assert!((turned.blue() - DVec3::Z).length() < 1e-12, "and blue still up: {}", turned.blue());
        assert!(!turned.is_world());

        // Nothing to work with.
        assert!(Axes::new(DVec3::ZERO, DVec3::X, DVec3::X).is_none(), "one line, not two directions");
        assert!(Axes::new(DVec3::ZERO, DVec3::ZERO, DVec3::Y).is_none(), "no red");
    }

    #[test]
    fn a_point_said_in_the_axes_is_a_point_in_the_drawing() {
        // Turned a quarter about blue and stood at (10, 0, 0): red now runs along green's old way.
        let axes = Axes::new(DVec3::new(10.0, 0.0, 0.0), DVec3::Y, -DVec3::X).expect("axes");
        assert!((axes.point(DVec3::new(3.0, 0.0, 0.0)) - DVec3::new(10.0, 3.0, 0.0)).length() < 1e-12);
        assert!((axes.vector(DVec3::new(0.0, 2.0, 0.0)) - DVec3::new(-2.0, 0.0, 0.0)).length() < 1e-12);
        // And back again, for reading a drawing's coordinates out.
        let point = DVec3::new(4.0, 5.0, 6.0);
        assert!((axes.point(axes.of_point(point)) - point).length() < 1e-12, "there and back");
        assert!((axes.transform().transform_point3(DVec3::new(3.0, 0.0, 0.0)) - axes.point(DVec3::new(3.0, 0.0, 0.0))).length() < 1e-12);
    }

    /// They are part of the drawing, so they are in the file -- and a file written before this
    /// opens in the world's own rather than failing to open.
    #[test]
    fn the_axes_are_saved_with_the_drawing() {
        let axes = Axes::new(DVec3::new(2.0, 3.0, 0.0), DVec3::new(1.0, 1.0, 0.0), DVec3::Y).unwrap();
        let mut document = crate::Document::default();
        document.set_axes(axes);
        let text = crate::file::to_string(document.scene());
        assert_eq!(crate::file::from_str(&text).expect("it reads back").axes, axes);

        // The same file with no axes in it at all, as every drawing saved before this has.
        let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(json["scene"].as_object_mut().unwrap().remove("axes").is_some(), "they were in there");
        let older = serde_json::to_string(&json).unwrap();
        assert!(crate::file::from_str(&older).expect("it still opens").axes.is_world(), "an older drawing is in the world's own");
    }

    #[test]
    fn the_axes_in_force_are_the_worlds_until_something_says_otherwise() {
        assert!(current().is_world(), "a thread of its own starts in the world's axes");
        let axes = Axes::new(DVec3::ZERO, DVec3::Y, -DVec3::X).unwrap();
        follow(axes);
        assert_eq!(current(), axes);
        follow(Axes::WORLD);
    }
}
