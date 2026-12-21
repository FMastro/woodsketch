//! Fitting a shadow map to the drawing.
//!
//! A shadow map is a picture of the drawing taken from the sun: what the light reaches, it can
//! see, and everything else is in shadow. Taking it needs a camera, and that camera is the one
//! thing about shadows that is arithmetic rather than a GPU -- so it lives here with the rest of
//! the view maths, where it can be checked by putting points through it and reading where they
//! come out.
//!
//! The sun is a point so far away that its rays arrive parallel, so the camera is orthographic:
//! a box rather than a cone. Where the box stands matters for nothing except how much of the
//! drawing it holds, and what a shadow map is short of is always resolution, so it is fitted to
//! the drawing as tightly as the drawing allows.

use glam::camera::rh::view::look_at_mat4;
use glam::{Mat4, Vec3};

/// Pulls a clip-space box into the 0 to 1 depth and -1 to 1 width wgpu samples in. Written out
/// rather than taken from `glam`'s orthographic helper so the depth range is beyond doubt: a
/// shadow is a depth comparison and nothing else, and a projection that put depth in -1 to 1
/// would read every surface as lit.
fn orthographic(min: Vec3, max: Vec3) -> Mat4 {
    let d = (max - min).max(Vec3::splat(1e-6));
    // Looking down -Z in view space, so what is nearest the sun has the greatest z and the far
    // plane is the smallest. Depth comes out 0 at the near plane and 1 at the far one.
    Mat4::from_cols_array_2d(&[
        [2.0 / d.x, 0.0, 0.0, 0.0],
        [0.0, 2.0 / d.y, 0.0, 0.0],
        [0.0, 0.0, -1.0 / d.z, 0.0],
        [-(max.x + min.x) / d.x, -(max.y + min.y) / d.y, max.z / d.z, 1.0],
    ])
}

/// The view-projection that takes the drawing's world and lays it out as the sun sees it, for a
/// drawing whose geometry lies between `min` and `max`.
///
/// `light` is the direction the sunlight *travels*, as [`woodsketch_doc::sun::direction`] gives
/// it, so it points down and away from the sun.
///
/// Two things widen the box beyond the geometry. A shadow falls away from what throws it, so the
/// ground it lands on reaches further than the piece does; and the sun has to see things standing
/// outside the box that throw shadows into it. Both are paid for with resolution, which is why
/// the padding is the box's own size rather than a length in inches -- a chair and a house then
/// get the same share of the map, and a drawing in millimetres is not quietly given a thousand
/// times less.
///
/// `ground` extends the box down to z = 0 when the ground is taking shadows, so a piece floating
/// above the ground plane still throws one onto it.
#[must_use]
pub fn sun_view_proj(light: Vec3, min: Vec3, max: Vec3, ground: bool) -> Option<Mat4> {
    let light = light.try_normalize()?;
    let (mut min, mut max) = (min.min(max), min.max(max));
    if ground {
        min.z = min.z.min(0.0);
        max.z = max.z.max(0.0);
    }
    // A drawing with no size at all (one point, or nothing) still needs a box to look at.
    let size = (max - min).max(Vec3::splat(1e-3));
    let center = (min + max) / 2.0;
    let reach = size.length();

    // Anywhere up the light's own line does as well as anywhere else, an orthographic camera
    // seeing the same thing from any distance; standing a full reach back keeps the near plane
    // clear of the drawing.
    let eye = center - light * reach;
    // The sun straight overhead would leave `look_at` with nothing to call up.
    let up = if light.z.abs() > 0.99 { Vec3::Y } else { Vec3::Z };
    let view = look_at_mat4(eye, center, up);

    // The eight corners, seen from the sun: their extent is the box to project into.
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for i in 0..8 {
        let corner = Vec3::new(if i & 1 == 0 { min.x } else { max.x }, if i & 2 == 0 { min.y } else { max.y }, if i & 4 == 0 { min.z } else { max.z });
        let seen = view.transform_point3(corner);
        low = low.min(seen);
        high = high.max(seen);
    }
    // A low sun throws a long shadow, and the lower it gets the further past the piece the far
    // end of that shadow lands. Padding by a fixed share of the drawing would cut it off with a
    // straight edge across the ground, which is the one shadow artifact nobody could mistake for
    // anything but a bug -- so the padding grows as the sun drops, and is capped, because a map
    // stretched to hold a shadow reaching the horizon would have no detail left for the piece
    // throwing it. At the cap the shadow still ends short, but by then the sun is within a few
    // degrees of setting and the shadow is a wash across the whole drawing anyway.
    let stretch = (1.0 / light.z.abs().max(0.1)).min(6.0);
    let pad = reach * 0.5 * stretch;
    low.x -= pad;
    low.y -= pad;
    high.x += pad;
    high.y += pad;
    // Toward the sun for the things standing outside the box that throw shadows into it, and
    // away from it for the ground the long ones land on.
    high.z += reach;
    low.z -= reach * stretch;

    Some(orthographic(low, high) * view)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Straight down on a box standing on the ground.
    fn overhead() -> Mat4 {
        sun_view_proj(-Vec3::Z, Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 20.0), true).expect("a real direction")
    }

    fn ndc(m: Mat4, p: Vec3) -> Vec3 {
        let clip = m * p.extend(1.0);
        clip.truncate() / clip.w
    }

    /// Everything the box holds has to land inside what the shadow map covers, or the piece
    /// would throw no shadow at all over whatever fell outside.
    #[test]
    fn the_whole_drawing_lands_inside_the_map() {
        let m = overhead();
        for corner in [Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 20.0), Vec3::new(-10.0, 10.0, 20.0), Vec3::ZERO] {
            let p = ndc(m, corner);
            assert!(p.x.abs() <= 1.0 && p.y.abs() <= 1.0, "{corner} comes out at {p}");
            assert!((0.0..=1.0).contains(&p.z), "{corner} comes out at depth {}", p.z);
        }
    }

    /// Depth has to run the way the comparison reads it: nearer the sun is a smaller number, so
    /// the thing that catches the light is the thing with the smallest depth. Get this backwards
    /// and the shadow lands on everything except what should have it.
    #[test]
    fn nearer_the_sun_is_nearer_the_near_plane() {
        let m = overhead();
        let top = ndc(m, Vec3::new(0.0, 0.0, 20.0)).z;
        let middle = ndc(m, Vec3::new(0.0, 0.0, 10.0)).z;
        let floor = ndc(m, Vec3::new(0.0, 0.0, 0.0)).z;
        assert!(top < middle && middle < floor, "top {top}, middle {middle}, floor {floor}");
    }

    /// With the sun overhead, two points one above the other are the same point to the sun: that
    /// is what makes the upper one shade the lower, and it is the whole mechanism in one line.
    #[test]
    fn the_sun_sees_a_stack_as_one_point() {
        let m = overhead();
        let high = ndc(m, Vec3::new(3.0, -4.0, 18.0));
        let low = ndc(m, Vec3::new(3.0, -4.0, 1.0));
        assert!((high.x - low.x).abs() < 1e-5 && (high.y - low.y).abs() < 1e-5, "{high} vs {low}");
        assert!(high.z < low.z, "and the upper one is nearer the sun");
    }

    /// The same, from an angle: a point and the point the light carries it to are one to the sun.
    #[test]
    fn a_point_and_its_shadow_are_one_point_to_the_sun() {
        let light = Vec3::new(1.0, 2.0, -3.0).normalize();
        let m = sun_view_proj(light, Vec3::splat(-20.0), Vec3::splat(20.0), false).expect("a real direction");
        let caster = Vec3::new(-2.0, 5.0, 8.0);
        let lands = caster + light * 4.0;
        let (a, b) = (ndc(m, caster), ndc(m, lands));
        assert!((a.x - b.x).abs() < 1e-5 && (a.y - b.y).abs() < 1e-5, "{a} vs {b}");
        assert!(a.z < b.z, "the caster is nearer the sun than where its shadow falls");
    }

    /// A piece hanging in the air still throws a shadow on the ground, which it would not if the
    /// box stopped at the geometry.
    #[test]
    fn the_ground_is_in_the_map_even_under_a_floating_piece() {
        let m = sun_view_proj(-Vec3::Z, Vec3::new(-2.0, -2.0, 30.0), Vec3::new(2.0, 2.0, 34.0), true).expect("a real direction");
        let on_the_ground = ndc(m, Vec3::new(0.0, 0.0, 0.0));
        assert!((0.0..=1.0).contains(&on_the_ground.z), "the ground is outside the map at {}", on_the_ground.z);
        assert!(on_the_ground.x.abs() <= 1.0 && on_the_ground.y.abs() <= 1.0);

        // And without the ground asked for, the box is the geometry's own: the floor is behind
        // the far plane rather than quietly widening the map and costing every piece its detail.
        let tight = sun_view_proj(-Vec3::Z, Vec3::new(-2.0, -2.0, 30.0), Vec3::new(2.0, 2.0, 34.0), false).expect("a real direction");
        assert!(ndc(tight, Vec3::new(0.0, 0.0, 34.0)).z >= 0.0);
        assert!(ndc(tight, Vec3::new(0.0, 0.0, 0.0)).z > 1.0, "the ground is out of a map that wasn't asked to hold it");
    }

    /// The shadow of a tall thing in a low sun runs a long way, and the map is padded for it.
    /// This is the one that fails as a straight edge drawn across the ground, so it is checked
    /// at the sun's height dropping rather than at one angle: the padding has to follow the sun
    /// down, and a fixed share of the drawing would pass at 45 degrees and fail at 15.
    #[test]
    fn a_long_shadow_has_somewhere_to_land() {
        for (run, elevation) in [(1.0_f32, "45 degrees"), (2.0, "27 degrees"), (3.7, "15 degrees")] {
            let light = Vec3::new(0.0, run, -1.0).normalize();
            let m = sun_view_proj(light, Vec3::new(-5.0, -5.0, 0.0), Vec3::new(5.0, 5.0, 10.0), true).expect("a real direction");
            // The top of the box is ten high, so its shadow lands `10 * run` north of it.
            let lands = Vec3::new(0.0, 5.0 + 10.0 * run, 0.0);
            let p = ndc(m, lands);
            assert!(p.x.abs() <= 1.0 && p.y.abs() <= 1.0, "at {elevation} the shadow falls off the map at {p}");
            assert!((0.0..=1.0).contains(&p.z), "at {elevation} the ground it lands on is outside the map at depth {}", p.z);
        }
    }

    /// A drawing with nothing in it, and one that is a single point, both still give a camera
    /// rather than a matrix full of infinities.
    #[test]
    fn an_empty_drawing_still_gives_a_camera() {
        let m = sun_view_proj(-Vec3::Z, Vec3::ZERO, Vec3::ZERO, false).expect("a real direction");
        assert!(m.to_cols_array().iter().all(|v| v.is_finite()), "{m}");
        let p = ndc(m, Vec3::ZERO);
        assert!(p.x.abs() <= 1.0 && p.y.abs() <= 1.0 && (0.0..=1.0).contains(&p.z), "{p}");
    }

    /// The sun straight overhead is the one direction `look_at` cannot be told which way is up
    /// in, and it is also the commonest setting anybody will try first.
    #[test]
    fn the_sun_straight_overhead_still_gives_a_camera() {
        for light in [-Vec3::Z, Vec3::Z, Vec3::new(0.0, 1e-7, -1.0)] {
            let m = sun_view_proj(light, Vec3::splat(-1.0), Vec3::splat(1.0), true).expect("a real direction");
            assert!(m.to_cols_array().iter().all(|v| v.is_finite()), "straight down gives {m}");
        }
        // A direction that isn't one at all has no camera, rather than a matrix of NaNs.
        assert!(sun_view_proj(Vec3::ZERO, Vec3::splat(-1.0), Vec3::splat(1.0), true).is_none());
    }

    /// Bounds handed over the wrong way round are the same box.
    #[test]
    fn the_box_does_not_care_which_corner_came_first() {
        let a = sun_view_proj(-Vec3::Z, Vec3::new(-3.0, -4.0, 0.0), Vec3::new(3.0, 4.0, 9.0), true).unwrap();
        let b = sun_view_proj(-Vec3::Z, Vec3::new(3.0, 4.0, 9.0), Vec3::new(-3.0, -4.0, 0.0), true).unwrap();
        assert_eq!(a.to_cols_array(), b.to_cols_array());
    }
}
