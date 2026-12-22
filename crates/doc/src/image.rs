//! A photo or a drawing brought in to build over: a reference image.
//!
//! The pixels are not geometry, so they are not in a [`crate::Model`]. The drawing keeps the file
//! exactly as it arrived ([`Reference::bytes`], written into the saved drawing as base64) and a
//! [`crate::Definition`] points at it. What stands in the model is a plain rectangle the size the
//! picture is shown at, which is what makes a reference image pick, snap, scale, rotate, tag,
//! hide and lock like everything else in the drawing -- the renderer draws the picture over that
//! rectangle, and nothing downstream needs to know it is there. It is not a part, so the cut
//! list, the movement check and the build sheets leave it out.

use std::sync::Arc;

use base64::prelude::{BASE64_STANDARD, Engine};
use glam::{DAffine3, DMat3, DVec3};
use serde::{Deserialize, Serialize};

/// Which image in [`crate::Scene::images`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ImageId(pub(crate) u32);

/// The widest an image is handed to the graphics card, in pixels.
///
/// 2048 is `wgpu`'s own floor for a texture (`Limits::downlevel_defaults`), and the app falls
/// back to OpenGL on the machines that need it, so a bigger photo is scaled down to fit rather
/// than refused by the driver. The file itself is kept whole, so nothing is lost from the
/// drawing -- only from what is drawn.
pub const WIDEST: u32 = 2048;

/// A reference image: the file as it arrived, and the pixels to draw.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "Stored", into = "Stored")]
pub struct Reference {
    /// The PNG or JPEG itself. Kept so that saving the drawing writes back exactly what was
    /// brought in, rather than something re-encoded from pixels we read once.
    bytes: Arc<Vec<u8>>,
    /// What to draw. `None` where the bytes couldn't be read -- an older drawing written by a
    /// version that took a format this one doesn't, say. The drawing still opens and still saves
    /// the file it was given; there is simply nothing to put on screen.
    shown: Option<Shown>,
}

/// The decoded picture, ready for the graphics card: `RGBA8`, rows top to bottom.
#[derive(Clone, Debug)]
pub struct Shown {
    /// The file's own bytes, hashed: the same picture read twice is the same key, so a renderer
    /// can keep one texture for it and know when it is looking at a different image.
    pub key: u64,
    pub size: [u32; 2],
    pub rgba: Arc<Vec<u8>>,
}

/// How the bytes are written into a saved drawing.
#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    /// The file, base64. JSON has no bytes, and a drawing is JSON.
    data: String,
}

impl From<Reference> for Stored {
    fn from(image: Reference) -> Self {
        Self { data: BASE64_STANDARD.encode(image.bytes.as_slice()) }
    }
}

impl From<Stored> for Reference {
    fn from(stored: Stored) -> Self {
        // A drawing someone edited by hand, or one written by a version with a format we can't
        // read: keep whatever is there and draw nothing, rather than refuse to open the file.
        let bytes = BASE64_STANDARD.decode(stored.data).unwrap_or_default();
        let shown = decode(&bytes).ok();
        Self { bytes: Arc::new(bytes), shown }
    }
}

impl Reference {
    /// The file as it arrived, for saving and for writing out again.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The pixels to draw, where they could be read.
    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    /// The file back, to hand to whatever will place it. For reading a picture to learn its
    /// shape before anybody has said where it goes, without copying a photograph to do it.
    pub fn into_bytes(self) -> Vec<u8> {
        Arc::try_unwrap(self.bytes).unwrap_or_else(|shared| shared.as_ref().clone())
    }

    /// Width over height, as the file holds it. 1 where the picture couldn't be read, so a
    /// drawing never ends up with a rectangle of no size.
    pub fn aspect(&self) -> f64 {
        match &self.shown {
            Some(shown) => f64::from(shown.size[0].max(1)) / f64::from(shown.size[1].max(1)),
            None => 1.0,
        }
    }
}

/// Read a PNG or JPEG. The bytes are kept whole whatever their size; it is the pixels handed to
/// the card that are scaled down to [`WIDEST`].
pub fn read(bytes: Vec<u8>) -> Result<Reference, String> {
    let shown = decode(&bytes)?;
    Ok(Reference { bytes: Arc::new(bytes), shown: Some(shown) })
}

fn decode(bytes: &[u8]) -> Result<Shown, String> {
    if bytes.is_empty() {
        return Err("the file is empty".to_owned());
    }
    let picture = ::image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (::image::GenericImageView::width(&picture), ::image::GenericImageView::height(&picture));
    if w == 0 || h == 0 {
        return Err("the picture has no size".to_owned());
    }
    let picture = if w.max(h) > WIDEST { picture.resize(WIDEST, WIDEST, ::image::imageops::FilterType::Triangle) } else { picture };
    let rgba = picture.to_rgba8();
    let size = [rgba.width(), rgba.height()];
    Ok(Shown { key: hash(bytes), size, rgba: Arc::new(rgba.into_raw()) })
}

/// FNV-1a. Hashed here rather than with the standard hasher for the reason
/// [`crate::parametric`] gives: it is compared across runs, and `DefaultHasher`'s numbers are
/// allowed to change between Rust versions.
fn hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

impl crate::Document {
    /// Bring a picture in as a reference image to build over: a group `width` inches across,
    /// lying on the drawing's red/green plane with its lower corner at the axes' origin, in
    /// whatever container is being edited. `called` names it in the Outliner and Entity Info.
    ///
    /// For a program, which has no cursor to place two corners with. The window places one by
    /// its corners as it arrives ([`Self::add_reference_image_at`]).
    pub fn add_reference_image(&mut self, bytes: Vec<u8>, called: &str, width: f64) -> Result<crate::InstanceId, String> {
        let reference = read(bytes)?;
        let height = width / reference.aspect();
        if !(width.is_finite() && width > 0.0 && height.is_finite() && height > 0.0) {
            return Err("that width doesn't make a picture".to_owned());
        }
        let axes = self.axes();
        self.place_image(reference, called, axes.transform(), width, height)
    }

    /// The same, placed on the rectangle somebody dragged out: `corner` and the two edge vectors
    /// `across` (the picture's width) and `up` (its height), in the coordinates of whatever
    /// container is being edited.
    ///
    /// The picture always stands upright on that rectangle, its rows running back along `up`:
    /// which corner was clicked first decides where it lands, never whether it arrives mirrored
    /// or upside down, neither of which is a reference anybody could build over.
    pub fn add_reference_image_at(&mut self, bytes: Vec<u8>, called: &str, corner: DVec3, across: DVec3, up: DVec3) -> Result<crate::InstanceId, String> {
        let reference = read(bytes)?;
        let (width, height) = (across.length(), up.length());
        let normal = across.cross(up);
        if !(width > crate::EPS && height > crate::EPS && normal.length() > crate::EPS) {
            return Err("that rectangle doesn't make a picture".to_owned());
        }
        let (u, v, n) = (across / width, up / height, normal.normalize());
        self.place_image(reference, called, DAffine3::from_mat3_translation(DMat3::from_cols(u, v, n), corner), width, height)
    }

    /// The rectangle the picture is shown over, and the group that holds it.
    ///
    /// The rectangle is built at the group's own origin, running along its own red and green:
    /// the renderer reads the quad off the model's **bounds**, so the picture only lands square
    /// on it while the geometry is square in its own frame, and everything about where the
    /// picture stands in the drawing is in `place`.
    fn place_image(&mut self, reference: Reference, called: &str, place: DAffine3, width: f64, height: f64) -> Result<crate::InstanceId, String> {
        let called = called.to_owned();
        self.as_one_step(|doc| {
            let mut container = crate::scene::Container::default();
            container.model.add_rectangle(DVec3::ZERO, DVec3::X * width, DVec3::Y * height, DVec3::Z);
            let placed = doc.edit_scene(|scene, path| {
                let id = scene.add_image(reference);
                let instance = scene.place_group(path, container, place, None)?;
                let definition = scene.container(path)?.instance(instance)?.definition;
                scene.definition_mut(definition)?.image = Some(id);
                Some(instance)
            });
            let placed = placed.ok_or_else(|| "There's nowhere to put that.".to_owned())?;
            doc.rename_instance(placed, &called);
            Ok(placed)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny PNG: 2 wide, 1 high, written by the `image` crate so the test needs no fixture.
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let picture = ::image::RgbaImage::from_fn(w, h, |x, _| if x == 0 { ::image::Rgba([255, 0, 0, 255]) } else { ::image::Rgba([0, 0, 255, 255]) });
        ::image::DynamicImage::ImageRgba8(picture).write_to(&mut out, ::image::ImageFormat::Png).expect("the image crate can write a PNG");
        out.into_inner()
    }

    #[test]
    fn a_picture_arrives_with_its_pixels_and_its_shape() {
        let image = read(png(4, 2)).expect("a PNG is readable");
        let shown = image.shown().expect("its pixels were read");
        assert_eq!(shown.size, [4, 2]);
        assert_eq!(shown.rgba.len(), 4 * 2 * 4, "RGBA, four bytes a pixel");
        assert_eq!(image.aspect(), 2.0, "twice as wide as it is high");
    }

    #[test]
    fn what_isnt_a_picture_is_refused_rather_than_drawn() {
        assert!(read(b"this is not a PNG".to_vec()).is_err());
        assert!(read(Vec::new()).is_err(), "and neither is nothing");
    }

    #[test]
    fn the_file_is_saved_whole_and_comes_back_drawable() {
        let bytes = png(3, 3);
        let image = read(bytes.clone()).expect("a PNG is readable");
        let written = serde_json::to_string(&image).expect("it serializes");
        let back: Reference = serde_json::from_str(&written).expect("and comes back");
        assert_eq!(back.bytes(), bytes.as_slice(), "exactly the file that was brought in");
        assert_eq!(back.shown().expect("read again").key, image.shown().expect("read once").key, "the same picture, the same key");
    }

    #[test]
    fn a_drawing_whose_picture_cant_be_read_still_opens() {
        let stored = serde_json::json!({ "data": BASE64_STANDARD.encode("nonsense") });
        let image: Reference = serde_json::from_value(stored).expect("it opens");
        assert!(image.shown().is_none(), "with nothing to draw");
        assert_eq!(image.aspect(), 1.0);
        assert_eq!(image.bytes(), b"nonsense", "and the file is still there to save again");
    }

    #[test]
    fn a_big_photo_is_scaled_down_for_the_card_but_kept_whole_in_the_drawing() {
        let bytes = png(WIDEST + 400, (WIDEST + 400) / 4);
        let image = read(bytes.clone()).expect("a PNG is readable");
        let shown = image.shown().expect("its pixels were read");
        assert_eq!(shown.size[0], WIDEST, "no wider than the card's floor");
        assert_eq!(image.bytes().len(), bytes.len(), "the file is untouched");
        assert!((image.aspect() - 4.0).abs() < 0.01, "and the shape is the shape it was: {}", image.aspect());
    }

    /// The size of the one group in the drawing, measured in the world.
    fn placed(doc: &crate::Document) -> glam::DVec3 {
        let (lo, hi) = doc.bounds().expect("it is in the drawing");
        hi - lo
    }

    #[test]
    fn a_picture_lands_on_the_rectangle_it_was_dragged_out_on() {
        let mut doc = crate::Document::default();
        // 36" across, on the ground, its lower corner well away from the origin.
        let id = doc.add_reference_image_at(png(4, 2), "plan", DVec3::new(10.0, 5.0, 0.0), DVec3::X * 36.0, DVec3::Y * 18.0).expect("it goes in");
        let (lo, hi) = doc.bounds().expect("it is in the drawing");
        assert!(lo.abs_diff_eq(DVec3::new(10.0, 5.0, 0.0), 1e-9), "where it was put: {lo}");
        assert!(hi.abs_diff_eq(DVec3::new(46.0, 23.0, 0.0), 1e-9), "and 36 by 18 from there: {hi}");
        let definition = doc.scene().container(&[]).expect("the top level").instance(id).expect("placed").definition;
        assert!(doc.scene().definition(definition).expect("a definition").image.is_some(), "it points at a picture");
        doc.undo();
        assert!(doc.bounds().is_none(), "and placing one is one undo step");
    }

    #[test]
    fn a_picture_dragged_out_on_a_wall_stands_up_on_it() {
        let mut doc = crate::Document::default();
        // Red across, blue up: an elevation taped to a wall, not a plan on the floor.
        doc.add_reference_image_at(png(4, 2), "elevation", DVec3::ZERO, DVec3::X * 40.0, DVec3::Z * 20.0).expect("it goes in");
        assert!(placed(&doc).abs_diff_eq(DVec3::new(40.0, 0.0, 20.0), 1e-9), "{}", placed(&doc));
    }

    #[test]
    fn a_rectangle_with_no_size_doesnt_make_a_picture() {
        let mut doc = crate::Document::default();
        assert!(doc.add_reference_image_at(png(4, 2), "plan", DVec3::ZERO, DVec3::X * 36.0, DVec3::ZERO).is_err(), "no height");
        // Two edges along the same line: a rectangle with no plane to lie in.
        assert!(doc.add_reference_image_at(png(4, 2), "plan", DVec3::ZERO, DVec3::X * 36.0, DVec3::X * 18.0).is_err(), "no plane");
        assert!(doc.bounds().is_none(), "and nothing was put in the drawing");
    }

    #[test]
    fn an_image_is_a_group_that_can_be_moved_and_is_not_a_part() {
        let mut doc = crate::Document::default();
        let id = doc.add_reference_image(png(4, 2), "floorplan", 24.0).expect("it goes in");
        let (lo, hi) = doc.bounds().expect("it is in the drawing");
        assert!((hi.x - lo.x - 24.0).abs() < 1e-9, "24 inches across: {}", hi.x - lo.x);
        assert!((hi.y - lo.y - 12.0).abs() < 1e-9, "and half that high, as the picture is: {}", hi.y - lo.y);
        assert!((hi.z - lo.z).abs() < 1e-9, "flat on the ground");
        let definition = doc.scene().container(&[]).expect("the top level").instance(id).expect("placed").definition;
        assert!(doc.scene().definition(definition).expect("a definition").image.is_some(), "it points at a picture");
        assert_eq!(crate::cutlist::cut_list(doc.scene()).materials.len(), 0, "a picture is not a part to cut");
        doc.undo();
        assert!(doc.bounds().is_none(), "and bringing one in is one undo step");
    }
}
