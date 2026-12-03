//! The camera tools that are tools rather than bare drags: Zoom Window, Field of View,
//! Position Camera and Look Around, as SketchUp's Camera menu has them. Orbit, Pan and Zoom
//! take a drag and nothing else, so they stay in [`crate::Tools::pointer`] itself.
//!
//! Walk is the other way of standing in the drawing and is the viewport's, because it reads
//! held keys every frame. Position Camera and Look Around are the same eye placed by hand --
//! for a photograph of the finished piece rather than a walk through it -- so what the two
//! share lives here: how high an eye rides, and standing it on whatever is underneath.

use glam::{DVec3, Vec3};
use woodsketch_doc::Document;
use woodsketch_i18n::t;
use woodsketch_view::{MAX_FOV, MIN_FOV, OrbitCamera};

/// How high the eye rides above the floor: 5' 8", an average pair of eyes. Walk starts here
/// too, so the view from Position Camera and the view from walking over to the same spot are
/// the same view.
pub const EYE_HEIGHT: f64 = 68.0;

/// 35mm film is 24mm tall, so a focal length is a vertical field of view: half that height
/// over the focal length. SketchUp takes a focal length in the same box as an angle (`35mm` is
/// about 37.8°) because that is the number photographers think in, and so do we.
fn fov_of_focal_length(mm: f64) -> f64 {
    2.0 * (12.0 / mm).atan()
}

/// An angle in degrees (`35`, `35°`, `60 deg`) or a focal length (`35mm`). A comma is a decimal
/// point here as everywhere else in the app.
pub fn parse_fov(typed: &str) -> Result<f32, String> {
    let invalid = || t!("tool-fov-invalid", "typed" => typed.trim());
    let text = typed.trim().replace(',', ".").to_ascii_lowercase();
    let (number, focal) = match text.strip_suffix("mm") {
        Some(rest) => (rest.trim(), true),
        None => (text.trim_end_matches('°').trim_end_matches("deg").trim(), false),
    };
    let value: f64 = number.parse().map_err(|_| invalid())?;
    if !value.is_finite() || value <= 0.0 {
        return Err(invalid());
    }
    let radians = if focal { fov_of_focal_length(value) } else { value.to_radians() } as f32;
    if !(MIN_FOV..=MAX_FOV).contains(&radians) {
        return Err(t!("tool-fov-range"));
    }
    Ok(radians)
}

/// What the Measurements box shows for a field of view: degrees, like every other angle here.
pub fn format_fov(fov_y: f32) -> String {
    format!("{:.1}°", fov_y.to_degrees())
}

/// Put the eye `height` above whatever is under it, keeping where it looks (a typed height,
/// while the eye is being placed or looked around from).
pub fn stand_at(camera: &mut OrbitCamera, doc: &Document, height: f64) {
    let eye = camera.eye().as_dvec3();
    let floor = crate::pick::floor_under(doc, eye).unwrap_or(0.0);
    camera.raise((floor + height - eye.z) as f32);
}

/// Position Camera: stand on `on` with the eye `height` above it, looking at `at` -- or, with
/// nothing to aim at, level and the way the view already faces, which is SketchUp's answer to
/// a single click.
pub fn stand_on(camera: &mut OrbitCamera, on: DVec3, height: f64, at: Option<DVec3>) {
    let eye = (on + DVec3::Z * height).as_vec3();
    let look = match at {
        Some(at) => at.as_vec3(),
        None => {
            let facing = camera.forward();
            let mut ahead = Vec3::new(facing.x, facing.y, 0.0).normalize_or_zero();
            if ahead == Vec3::ZERO {
                // Looking straight down or up: face the way the top of the screen points.
                ahead = Vec3::new(-camera.yaw.cos(), -camera.yaw.sin(), 0.0);
            }
            eye + ahead * camera.distance.max(1.0)
        }
    };
    camera.place_eye(eye, look);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_of_view_is_degrees_or_a_focal_length() {
        assert!((parse_fov("60").unwrap().to_degrees() - 60.0).abs() < 1e-3);
        assert!((parse_fov(" 45° ").unwrap().to_degrees() - 45.0).abs() < 1e-3);
        assert!((parse_fov("30deg").unwrap().to_degrees() - 30.0).abs() < 1e-3);
        // Half the world writes a decimal comma, and the Measurements box is one box.
        assert!((parse_fov("37,5").unwrap().to_degrees() - 37.5).abs() < 1e-3);
        // A 35mm lens sees about 37.8° up and down; a 50mm about 27°.
        assert!((parse_fov("35mm").unwrap().to_degrees() - 37.8).abs() < 0.1, "{}", parse_fov("35mm").unwrap().to_degrees());
        assert!((parse_fov("50MM").unwrap().to_degrees() - 27.0).abs() < 0.2);
        assert_eq!(format_fov(35_f32.to_radians()), "35.0°");
        // Nothing that isn't a field of view.
        for typed in ["", "wide", "0", "-20", "300", "0.2mm"] {
            assert!(parse_fov(typed).is_err(), "{typed} is not a field of view");
        }
    }

    #[test]
    fn the_eye_stands_on_what_is_under_it_and_looks_where_it_is_aimed() {
        use woodsketch_doc::Document;
        let mut doc = Document::default();
        // A floor 2" thick: standing on it is standing on its top.
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 120.0, DVec3::Y * 120.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 2.0, false).unwrap();
        let mut camera = OrbitCamera::default();

        // Standing at (30, 40) on the floor, looking at a point 50" away at the same height.
        let at = DVec3::new(30.0, 90.0, 2.0 + EYE_HEIGHT);
        stand_on(&mut camera, DVec3::new(30.0, 40.0, 2.0), EYE_HEIGHT, Some(at));
        assert!((f64::from(camera.eye().z) - (2.0 + EYE_HEIGHT)).abs() < 1e-3, "{}", camera.eye());
        assert!(camera.forward().y > 0.999, "looking down the green axis at what it was aimed at: {}", camera.forward());
        assert!(camera.target.as_dvec3().abs_diff_eq(at, 1e-2), "and turns around it: {}", camera.target);

        // A typed height moves the eye, not where it looks.
        let facing = camera.forward();
        stand_at(&mut camera, &doc, 24.0);
        assert!((f64::from(camera.eye().z) - 26.0).abs() < 1e-3, "two inches of floor and two feet of eye: {}", camera.eye());
        assert!(camera.forward().abs_diff_eq(facing, 1e-5), "still looking the same way");

        // Clicked with nothing to aim at: level, the way the view already faces.
        stand_on(&mut camera, DVec3::new(10.0, 10.0, 2.0), EYE_HEIGHT, None);
        assert!(camera.forward().z.abs() < 1e-4, "level: {}", camera.forward());
        assert!((f64::from(camera.eye().z) - (2.0 + EYE_HEIGHT)).abs() < 1e-3);
    }
}
