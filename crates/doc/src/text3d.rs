//! SketchUp's 3D Text: letters as real geometry, so they can be raised off a sign or cut into
//! a lid. Nothing else here can draw a letter, and carving a name is a woodworking job.
//!
//! The letters are built flat in the XY plane with the baseline at y = 0 and the first letter's
//! origin at x = 0, faces up (+Z), then pushed `thickness` thick. Where they go is the Move
//! tool's business, as it is for a template: the group is built at the origin and carried.
//!
//! A letter is a set of closed contours in the font's own units, some of them counters -- the
//! hole in an "o", the two in a "B" -- which is exactly `Model::add_face_with_holes`. Which
//! contours are holes is worked out by containment rather than by winding direction: a contour
//! inside an odd number of others is a hole, which holds for every letter whichever way round
//! the font drew it.

use glam::DVec3;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

use crate::{EPS, Model};

/// How many straight pieces a curve in a letter becomes. Six is enough that a 2" letter reads
/// as round and few enough that a word is not thousands of edges -- a drawing of furniture with
/// a carved name in it is still furniture.
const SEGMENTS_PER_CURVE: usize = 6;

/// Where the text sits relative to the point it is put down at, as SketchUp's Align does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

impl Align {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// The letter height, in inches: what a rule laid against a capital would read.
    pub height: f64,
    /// How far the letters stand up. Zero leaves them flat faces, to cut around or paint.
    pub thickness: f64,
    pub align: Align,
}

impl Default for Style {
    /// An inch tall and a quarter thick: a name on a box lid.
    fn default() -> Self {
        Self { height: 1.0, thickness: 0.25, align: Align::Left }
    }
}

/// The letters of `text` as geometry, in the font given as TrueType bytes.
pub fn model(font: &[u8], text: &str, style: &Style) -> Result<Model, String> {
    let contours = contours(font, text, style)?;
    let mut model = Model::default();
    for (outer, holes) in faces(contours) {
        let Some(face) = model.add_face_with_holes(&outer, &holes) else { continue };
        if style.thickness > EPS {
            // A letter that won't extrude (a hairline serif crossing itself, say) leaves its
            // face behind rather than taking the whole word down with it.
            let _ = model.push_pull(face, style.thickness);
        }
    }
    if model.faces().next().is_none() {
        return Err("Nothing in that text can be drawn in this font.".to_owned());
    }
    Ok(model)
}

/// Every closed contour in `text`, in inches, laid out along +X.
fn contours(font: &[u8], text: &str, style: &Style) -> Result<Vec<Vec<DVec3>>, String> {
    if text.trim().is_empty() {
        return Err("Type the words first.".to_owned());
    }
    if style.height <= EPS {
        return Err("Letters need a height.".to_owned());
    }
    let font = FontRef::new(font).map_err(|e| format!("That font can't be read: {e}"))?;
    let metrics = font.metrics(Size::unscaled(), LocationRef::default());
    // Measured on a capital, as a rule would be: the cap height, or a sensible share of the em
    // where the font doesn't say.
    let cap = f64::from(metrics.cap_height.filter(|h| *h > 0.0).unwrap_or(metrics.units_per_em as f32 * 0.7));
    let scale = style.height / cap;
    let charmap = font.charmap();
    let outlines = font.outline_glyphs();
    let widths = font.glyph_metrics(Size::unscaled(), LocationRef::default());

    let mut found = Vec::new();
    let mut pen_x = 0.0;
    for letter in text.chars() {
        let Some(glyph) = charmap.map(letter) else { continue };
        if let Some(outline) = outlines.get(glyph) {
            let mut pen = Letters::default();
            // Unscaled: the outline comes in font units and is scaled here, so a letter's
            // shape doesn't depend on a pixel size it is never drawn at.
            if outline.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).is_ok() {
                found.extend(pen.finish(pen_x, scale));
            }
        }
        pen_x += f64::from(widths.advance_width(glyph).unwrap_or_default()) * scale;
    }
    let shift = match style.align {
        Align::Left => 0.0,
        Align::Center => -pen_x * 0.5,
        Align::Right => -pen_x,
    };
    if shift != 0.0 {
        for contour in &mut found {
            for point in contour.iter_mut() {
                point.x += shift;
            }
        }
    }
    Ok(found)
}

/// Collects a glyph's outline as closed polygons in font units, flattening its curves.
#[derive(Default)]
struct Letters {
    closed: Vec<Vec<[f64; 2]>>,
    current: Vec<[f64; 2]>,
}

impl Letters {
    fn at(&self) -> [f64; 2] {
        self.current.last().copied().unwrap_or([0.0, 0.0])
    }

    fn push(&mut self, point: [f64; 2]) {
        // Repeated points would be zero-length edges, which no face wants.
        if self.current.last().is_none_or(|last| (last[0] - point[0]).abs() > 1e-6 || (last[1] - point[1]).abs() > 1e-6) {
            self.current.push(point);
        }
    }

    /// The contours, moved to `x` and scaled into inches.
    fn finish(mut self, x: f64, scale: f64) -> Vec<Vec<DVec3>> {
        self.close();
        self.closed
            .into_iter()
            .filter(|contour| contour.len() >= 3)
            .map(|contour| contour.into_iter().map(|p| DVec3::new(x + p[0] * scale, p[1] * scale, 0.0)).collect())
            .collect()
    }

    fn close(&mut self) {
        let mut contour = std::mem::take(&mut self.current);
        // A contour is closed by definition, so the repeated last point is dropped.
        if contour.len() > 1 && contour[0] == contour[contour.len() - 1] {
            contour.pop();
        }
        if contour.len() >= 3 {
            self.closed.push(contour);
        }
    }
}

impl OutlinePen for Letters {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.push([f64::from(x), f64::from(y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push([f64::from(x), f64::from(y)]);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let [x0, y0] = self.at();
        let (c, end) = ([f64::from(cx), f64::from(cy)], [f64::from(x), f64::from(y)]);
        for i in 1..=SEGMENTS_PER_CURVE {
            let t = i as f64 / SEGMENTS_PER_CURVE as f64;
            let u = 1.0 - t;
            self.push([u * u * x0 + 2.0 * u * t * c[0] + t * t * end[0], u * u * y0 + 2.0 * u * t * c[1] + t * t * end[1]]);
        }
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let [x0, y0] = self.at();
        let (a, b, end) = ([f64::from(cx0), f64::from(cy0)], [f64::from(cx1), f64::from(cy1)], [f64::from(x), f64::from(y)]);
        for i in 1..=SEGMENTS_PER_CURVE {
            let t = i as f64 / SEGMENTS_PER_CURVE as f64;
            let u = 1.0 - t;
            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.push([w0 * x0 + w1 * a[0] + w2 * b[0] + w3 * end[0], w0 * y0 + w1 * a[1] + w2 * b[1] + w3 * end[1]]);
        }
    }

    fn close(&mut self) {
        Letters::close(self);
    }
}

/// Sort contours into faces: each outer contour with the counters that belong to it. A contour
/// inside an odd number of others is a counter, and it belongs to the smallest one around it.
fn faces(contours: Vec<Vec<DVec3>>) -> Vec<(Vec<DVec3>, Vec<Vec<DVec3>>)> {
    let around: Vec<Vec<usize>> =
        (0..contours.len()).map(|i| (0..contours.len()).filter(|&j| j != i && inside(&contours[i], &contours[j])).collect()).collect();
    let mut built: Vec<(Vec<DVec3>, Vec<Vec<DVec3>>)> = Vec::new();
    for (i, contour) in contours.iter().enumerate() {
        if around[i].len() % 2 == 1 {
            continue;
        }
        // Counter-clockwise, so the face it makes looks up (+Z) and the letters are pushed up
        // out of the plane rather than down through it. A font draws its outer contours
        // clockwise, which would face every letter the wrong way.
        let mut contour = contour.clone();
        if turning(&contour) < 0.0 {
            contour.reverse();
        }
        // Its own counters: the contours one level in, which have this one as their smallest
        // container.
        let holes = (0..contours.len()).filter(|&j| around[j].len() == around[i].len() + 1 && around[j].contains(&i)).map(|j| contours[j].clone()).collect();
        built.push((contour, holes));
    }
    built
}

/// Twice the signed area of a contour in the XY plane: positive counter-clockwise.
fn turning(contour: &[DVec3]) -> f64 {
    (0..contour.len())
        .map(|i| {
            let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
            a.x * b.y - b.x * a.y
        })
        .sum()
}

/// Whether `inner`'s first corner is inside `outer` (contours of a letter never cross, so one
/// point answers for the whole contour). Ray casting in the XY plane.
fn inside(inner: &[DVec3], outer: &[DVec3]) -> bool {
    let Some(point) = inner.first() else { return false };
    let mut crossings = 0;
    for i in 0..outer.len() {
        let (a, b) = (outer[i], outer[(i + 1) % outer.len()]);
        if (a.y > point.y) != (b.y > point.y) {
            let at = a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if at > point.x {
                crossings += 1;
            }
        }
    }
    crossings % 2 == 1
}

impl crate::Document {
    /// SketchUp's 3D Text: the letters of `text` as a group of their own, at the origin of
    /// whatever is being edited, named after what it says. One undo step, and where it goes is
    /// the Move tool's business -- the window carries it as it carries a template.
    pub fn add_text_3d(&mut self, font: &[u8], text: &str, style: &Style) -> Result<crate::InstanceId, String> {
        let letters = model(font, text, style)?;
        self.as_one_step(|doc| {
            let mut container = crate::scene::Container::default();
            container.model = letters;
            let id = doc
                .edit_scene(|scene, path| scene.place_group(path, container, glam::DAffine3::IDENTITY, None))
                .ok_or_else(|| "There's nowhere to put that.".to_owned())?;
            doc.rename_instance(id, text);
            Ok(id)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app's own Japanese face, which carries the Latin letters too and is already in the
    /// binary: the window hands these functions the bytes it draws with.
    fn font() -> &'static [u8] {
        include_bytes!("../../../assets/fonts/NotoSansJP[wght].ttf")
    }

    #[test]
    fn a_letter_is_geometry_the_height_it_was_asked_for() {
        let style = Style { height: 2.0, thickness: 0.5, align: Align::Left };
        let model = model(font(), "H", &style).expect("an H");
        let (lo, hi) = model.bounds().expect("some geometry");
        assert!((hi.y - lo.y - 2.0).abs() < 0.05, "two inches tall: {} to {}", lo.y, hi.y);
        assert!(lo.y.abs() < 0.01, "standing on the baseline: {}", lo.y);
        assert!((hi.z - lo.z - 0.5).abs() < 1e-6, "half an inch thick: {} to {}", lo.z, hi.z);
        // Standing on the plane it was drawn in, not sunk through it: a letter is raised, and
        // cutting one in is pushing it the other way.
        assert!(lo.z.abs() < 1e-9 && (hi.z - 0.5).abs() < 1e-9, "standing up from zero: {} to {}", lo.z, hi.z);
        assert!(hi.x - lo.x > 0.5 && hi.x - lo.x < 2.5, "about as wide as it is tall: {}", hi.x - lo.x);
        // A solid: six sides to an H's prism is far too few, but it is closed either way.
        assert!(model.faces().count() > 6, "a letter's faces: {}", model.faces().count());
    }

    #[test]
    fn a_counter_is_a_hole_and_not_another_letter() {
        // An "o" is two contours, one inside the other; an "i" is two contours side by side.
        let style = Style { height: 1.0, thickness: 0.0, align: Align::Left };
        let o = model(font(), "o", &style).expect("an o");
        let faces: Vec<_> = o.faces().collect();
        assert_eq!(faces.len(), 1, "one face with a hole, not two faces");
        assert_eq!(faces[0].1.holes.len(), 1, "the counter is a hole");
        let i = model(font(), "i", &style).expect("an i");
        assert_eq!(i.faces().count(), 2, "the dot is its own face");
        assert!(i.faces().all(|(_, f)| f.holes.is_empty()), "and neither is a hole");
    }

    #[test]
    fn words_run_along_the_baseline_and_align_to_where_they_are_put() {
        let flat = Style { height: 1.0, thickness: 0.0, align: Align::Left };
        let left = model(font(), "Oak", &flat).expect("a word");
        let (lo, hi) = left.bounds().unwrap();
        assert!(lo.x.abs() < 0.2, "the first letter starts at the origin: {}", lo.x);
        assert!(hi.x > 1.5, "three letters wide: {}", hi.x);
        assert_eq!(left.faces().count(), 3, "a face per letter: the O's counter is a hole in it, and the a's");
        assert_eq!(left.faces().filter(|(_, f)| !f.holes.is_empty()).count(), 2, "the O and the a are the ones with counters");

        let middle = model(font(), "Oak", &Style { align: Align::Center, ..flat.clone() }).unwrap().bounds().unwrap();
        assert!((middle.0.x + middle.1.x).abs() < 0.2, "centred on the origin: {} to {}", middle.0.x, middle.1.x);
        let right = model(font(), "Oak", &Style { align: Align::Right, ..flat.clone() }).unwrap().bounds().unwrap();
        assert!(right.1.x < 0.2, "ending at the origin: {}", right.1.x);

        // A space is a gap, not a letter: it draws nothing and takes room.
        let together = model(font(), "AA", &flat).unwrap().bounds().unwrap().1.x;
        let spaced = model(font(), "A A", &flat).expect("two letters and a space");
        assert_eq!(spaced.faces().count(), 2, "two A's, each with its counter as a hole");
        assert!(spaced.bounds().unwrap().1.x > together + 0.15, "the space took room: {} against {together}", spaced.bounds().unwrap().1.x);
    }

    #[test]
    fn letters_arrive_as_one_group_named_after_what_it_says() {
        let mut document = crate::Document::default();
        let group = document.add_text_3d(font(), "Oak", &Style::default()).expect("the letters");
        assert_eq!(document.instance_name(group), Some("Oak"), "the group says what it says");
        assert_eq!(document.scene().definitions().count(), 1, "one group, not one per letter");
        document.undo();
        assert_eq!(document.scene().definitions().count(), 0, "and it took one step to put there");
    }

    #[test]
    fn nothing_to_draw_says_so() {
        let style = Style::default();
        assert!(model(font(), "   ", &style).is_err(), "no words");
        assert!(model(font(), "Oak", &Style { height: 0.0, ..style.clone() }).is_err(), "no height");
        assert!(model(b"not a font", "Oak", &style).is_err(), "no font");
    }
}
