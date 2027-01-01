//! Joinery between two parts (groups or components side by side in the same container, square
//! to each other). What can be made depends on how they sit ([`Fit`]):
//!
//! - **Butted** (one part's end against the other): let it in (a dado, or a rabbet at an edge),
//!   mortise and tenon, or dowels; at a corner, a box joint.
//! - **Overlapping** (modeled the way many SketchUp woodworkers do, a shelf reaching 1/4" into
//!   the side): cut the overlap out of one; boards crossing through each other's thickness can
//!   be half-lapped; overlapping at a corner, box-jointed.
//!
//! Parts that grow (a let-in shelf, a tenon) grow in their cut-list size too. Every joint is a
//! rectangle or circle drawn on a face and pushed or pulled, so parts stay closed solids; each
//! is one undo step and is recorded in [`crate::Scene::joints`] for listing.

use std::fmt;

use glam::{DAffine3, DVec3};
use serde::{Deserialize, Serialize};

use crate::curves::circle_points;
use crate::solid::Rod;
use crate::units::format_length;
use crate::{DefinitionId, Document, EPS, InstanceId, Model, Scene};

/// Distances closer than this count as touching (1/1000").
const TOUCH: f64 = 1e-3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JointKind {
    Dado,
    Groove,
    Rabbet,
    Notch,
    Mortise,
    HalfLap,
    MortiseAndTenon,
    Dowels,
    BoxJoint,
    Biscuits,
    LooseTenons,
    PocketScrews,
    Dovetails,
    Splines,
}

impl JointKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dado => "Dado",
            Self::Groove => "Groove",
            Self::Rabbet => "Rabbet",
            Self::Notch => "Notch",
            Self::Mortise => "Mortise",
            Self::HalfLap => "Half-lap",
            Self::MortiseAndTenon => "Mortise and tenon",
            Self::Dowels => "Dowels",
            Self::BoxJoint => "Box joint",
            Self::Biscuits => "Biscuits",
            Self::LooseTenons => "Loose tenons",
            Self::PocketScrews => "Pocket screws",
            Self::Dovetails => "Dovetails",
            Self::Splines => "Spline",
        }
    }

    /// What the joint is called on a sheet or in the window, in the language it is set to. `name`
    /// stays English because it is data: the glue-up order asks whether a joint is a "Groove" to
    /// know a panel floats, the read-back's facts are compared by it, and a note to a program is
    /// written in it. Capitals belong to the translator, so the lower-case form is its own key
    /// rather than this one put through `to_lowercase` (German capitalises its nouns).
    pub fn said(self) -> String {
        match self {
            Self::Dado => woodsketch_i18n::t!("joint-dado"),
            Self::Groove => woodsketch_i18n::t!("joint-groove"),
            Self::Rabbet => woodsketch_i18n::t!("joint-rabbet"),
            Self::Notch => woodsketch_i18n::t!("joint-notch"),
            Self::Mortise => woodsketch_i18n::t!("joint-mortise"),
            Self::HalfLap => woodsketch_i18n::t!("joint-half-lap"),
            Self::MortiseAndTenon => woodsketch_i18n::t!("joint-mortise-and-tenon"),
            Self::Dowels => woodsketch_i18n::t!("joint-dowels"),
            Self::BoxJoint => woodsketch_i18n::t!("joint-box-joint"),
            Self::Biscuits => woodsketch_i18n::t!("joint-biscuits"),
            Self::LooseTenons => woodsketch_i18n::t!("joint-loose-tenons"),
            Self::PocketScrews => woodsketch_i18n::t!("joint-pocket-screws"),
            Self::Dovetails => woodsketch_i18n::t!("joint-dovetails"),
            Self::Splines => woodsketch_i18n::t!("joint-spline"),
        }
    }

    /// The same, to stand inside a sentence: `Glue A to B (mortise and tenon)`.
    pub fn said_lower(self) -> String {
        match self {
            Self::Dado => woodsketch_i18n::t!("joint-dado-lower"),
            Self::Groove => woodsketch_i18n::t!("joint-groove-lower"),
            Self::Rabbet => woodsketch_i18n::t!("joint-rabbet-lower"),
            Self::Notch => woodsketch_i18n::t!("joint-notch-lower"),
            Self::Mortise => woodsketch_i18n::t!("joint-mortise-lower"),
            Self::HalfLap => woodsketch_i18n::t!("joint-half-lap-lower"),
            Self::MortiseAndTenon => woodsketch_i18n::t!("joint-mortise-and-tenon-lower"),
            Self::Dowels => woodsketch_i18n::t!("joint-dowels-lower"),
            Self::BoxJoint => woodsketch_i18n::t!("joint-box-joint-lower"),
            Self::Biscuits => woodsketch_i18n::t!("joint-biscuits-lower"),
            Self::LooseTenons => woodsketch_i18n::t!("joint-loose-tenons-lower"),
            Self::PocketScrews => woodsketch_i18n::t!("joint-pocket-screws-lower"),
            Self::Dovetails => woodsketch_i18n::t!("joint-dovetails-lower"),
            Self::Splines => woodsketch_i18n::t!("joint-spline-lower"),
        }
    }

    /// Whether the joint is a recess cut in one part that the other is simply made to fit: a shelf
    /// let into a dado grows to fill it rather than being cut for it, so it has no cut of its own
    /// to mark out. The rest cut both parts (a mortise and its tenon, pins and tails).
    pub fn lets_in(self) -> bool {
        matches!(self, Self::Dado | Self::Groove | Self::Rabbet | Self::Notch | Self::Mortise)
    }
}

/// A joint made between two parts, for listing: `cut` was shaped to fit `into` (the shelf and
/// the side; the tenoned rail and the mortised stile).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Joint {
    pub kind: JointKind,
    pub cut: DefinitionId,
    pub into: DefinitionId,
    /// Sizes, like `1/4" deep`.
    pub detail: String,
    /// What it takes besides glue: dowels, biscuits, screws.
    #[serde(default)]
    pub hardware: Option<Hardware>,
    /// The cuts and additions it made to each part, to take it out again.
    #[serde(default)]
    pub ops: Vec<JointOp>,
    /// The parts' shapes before it, for joints made by rebuilding them (at an angle; see
    /// [`crate::angled`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<(DefinitionId, Model)>,
    /// And their shapes just after, to tell whether they were changed by hand since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<(DefinitionId, Model)>,
    /// The numbers it was made with, in the Joinery panel's order (to Change it from them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sizes: Vec<f64>,
}

/// One of a part's joints as listed ([`Document::joint_rows`]): its index in `Scene::joints`, the
/// other part's name, and where it is on this part when that tells two apart.
#[derive(Clone, Debug, PartialEq)]
pub struct JointRow {
    pub index: usize,
    pub joint: Joint,
    pub other: String,
    pub at: Option<String>,
}

impl PartialEq for Joint {
    /// The same joint: everything but the shapes kept from before it (which only says whether there are some).
    fn eq(&self, other: &Self) -> bool {
        (self.kind, self.cut, self.into, &self.detail, &self.hardware, &self.ops, self.before.len(), &self.sizes)
            == (other.kind, other.cut, other.into, &other.detail, &other.hardware, &other.ops, other.before.len(), &other.sizes)
    }
}

/// Pieces a joint uses, for the shopping list: `3 x 3/8" x 2" dowel`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hardware {
    pub name: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JoineryError {
    NotParts,
    NotSquare,
    NoOverlap,
    NotTouching,
    NotCorner,
    NoSurface,
    Size(&'static str),
    Geometry(String),
}

impl fmt::Display for JoineryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotParts => f.write_str("Pick two different groups or components in the same place."),
            Self::NotSquare => f.write_str("The parts need to be square to each other."),
            Self::NoOverlap => f.write_str("The parts don't overlap."),
            Self::NotTouching => f.write_str("Butt one part's end against the other (no gap, no overlap)."),
            Self::NotCorner => f.write_str("Put the two parts' ends together at a corner, butted or overlapping."),
            Self::NoSurface => f.write_str("There's no surface to cut from there."),
            Self::Size(why) => f.write_str(why),
            Self::Geometry(e) => write!(f, "That cut didn't work: {e}"),
        }
    }
}

impl std::error::Error for JoineryError {}

/// Mortise and tenon sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tenon {
    pub length: f64,
    pub thickness: f64,
    /// How far the tenon is set in from the rail's edges (across its width).
    pub shoulder: f64,
    /// A haunch: a short stub of tenon filling the shoulder at the stile's end, as deep as this
    /// (0 for none), to fill a panel groove there.
    pub haunch: f64,
    /// How much bigger the mortise is cut than the tenon: wider, thicker and deeper (0 for a
    /// tight fit).
    pub fit: f64,
}

/// Dowel joint sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dowels {
    pub count: u32,
    pub diameter: f64,
    /// Hole depth in each part.
    pub depth: f64,
    /// How much bigger the holes are than the dowels (0 for a tight fit).
    pub fit: f64,
}

/// How two parts sit, and suggested sizes for the joints that fit.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// They overlap: one's overlap can be cut out of the other.
    pub overlap: bool,
    /// They cross through each other's thickness: a half-lap.
    pub half_lap: bool,
    /// One's end touches the other: `(that part, the other)`.
    pub butt: Option<(InstanceId, InstanceId)>,
    /// Their ends meet at a corner (butted or overlapping): a box joint.
    pub corner: bool,
    pub let_in_depth: f64,
    pub tenon: Tenon,
    pub dowels: Dowels,
    pub finger: f64,
    /// How deep the other part is behind a butt joint (a through tenon's length).
    pub depth: f64,
    /// Where they butt: the butting part's thickness and width there.
    pub contact: (f64, f64),
    /// The joints these two designs already have (made on these parts, or on other copies of
    /// the same components), as `(kind, detail)`.
    pub joined: Vec<(JointKind, String)>,
}

/// An axis-aligned box, `lo` to `hi`.
type Box3 = (DVec3, DVec3);

fn intersect((alo, ahi): Box3, (blo, bhi): Box3) -> Option<Box3> {
    let lo = alo.max(blo);
    let hi = ahi.min(bhi);
    ((hi - lo).min_element() > TOUCH).then_some((lo, hi))
}

fn longest((lo, hi): Box3) -> usize {
    let s = hi - lo;
    (0..3).max_by(|&a, &b| s[a].total_cmp(&s[b])).unwrap_or(0)
}

fn thinnest((lo, hi): Box3) -> usize {
    let s = hi - lo;
    (0..3).min_by(|&a, &b| s[a].total_cmp(&s[b])).unwrap_or(0)
}

/// The axis a half lap would be cut along: the thin way through both parts, where their overlap
/// `o` covers the whole of each. Both halves then reach a face and the parts interlock flush.
/// Where the overlap stops short, halving it buries a slot in the middle of the wood instead,
/// which is not a joint anybody can put together (#66). One rule, asked by `joint_fit` for what
/// the Joinery panel offers and by `half_lap` for what it will cut, so a recipe can't make what
/// the panel refuses.
fn half_lap_axis(ab: Box3, bb: Box3, o: Box3) -> Option<usize> {
    let k = thinnest(ab);
    let spans = |(lo, hi): Box3| (lo[k] - o.0[k]).abs() < TOUCH && (hi[k] - o.1[k]).abs() < TOUCH;
    (thinnest(bb) == k && spans(ab) && spans(bb)).then_some(k)
}

/// Round to the nearest 1/16".
fn sixteenth(x: f64) -> f64 {
    (x * 16.0).round() / 16.0
}

/// Where a part's end touches another, in the other's coordinates.
#[derive(Clone, Copy)]
struct Butt {
    /// The axis they meet along.
    k: usize,
    /// +1 when the other part lies toward +k from the contact.
    side: f64,
    /// The touching rectangle (flat along `k`).
    contact: Box3,
}

/// Two parts' places, read from a scene.
struct Parts<'a> {
    scene: &'a Scene,
    path: &'a [InstanceId],
}

impl Parts<'_> {
    fn definition(&self, id: InstanceId) -> Result<DefinitionId, JoineryError> {
        Ok(self.scene.container(self.path).and_then(|c| c.instance(id)).ok_or(JoineryError::NotParts)?.definition)
    }

    /// Maps `from`'s own coordinates into `to`'s. Errors unless their axes line up.
    fn relative(&self, from: InstanceId, to: InstanceId) -> Result<DAffine3, JoineryError> {
        let container = self.scene.container(self.path).ok_or(JoineryError::NotParts)?;
        let (f, t) = (container.instance(from).ok_or(JoineryError::NotParts)?, container.instance(to).ok_or(JoineryError::NotParts)?);
        let m = t.transform.inverse() * f.transform;
        for col in [m.matrix3.x_axis, m.matrix3.y_axis, m.matrix3.z_axis] {
            let len = col.length();
            if len <= EPS || (col.abs().max_element() - len).abs() > 1e-6 * len.max(1.0) {
                return Err(JoineryError::NotSquare);
            }
        }
        Ok(m)
    }

    /// `part`'s bounding box in `frame`'s coordinates.
    fn part_box(&self, part: InstanceId, frame: InstanceId) -> Result<Box3, JoineryError> {
        let local = self.scene.definition_bounds(self.definition(part)?).ok_or(JoineryError::NotParts)?;
        Ok(transform_box(&self.relative(part, frame)?, local))
    }

    /// Where `rail`'s end or edge touches `other`, wholly on it: a rail's end against a stile, or
    /// a panel's edge against a post. Its smallest touching face counts (not its broad face).
    fn butt(&self, rail: InstanceId, other: InstanceId) -> Result<Option<Butt>, JoineryError> {
        let (r, o) = (self.part_box(rail, other)?, self.part_box(other, other)?);
        let size = r.1 - r.0;
        let area = |k: usize| size[(k + 1) % 3] * size[(k + 2) % 3];
        let mut axes: Vec<usize> = (0..3).collect();
        axes.sort_by(|&a, &b| area(a).total_cmp(&area(b)));
        for &k in &axes[..2] {
            if let Some(butt) = self.butt_along(r, o, k) {
                return Ok(Some(butt));
            }
        }
        Ok(None)
    }

    fn butt_along(&self, r: Box3, o: Box3, k: usize) -> Option<Butt> {
        let size = r.1 - r.0;
        for (rail_at, other_at, side) in [(r.1[k], o.0[k], 1.0), (r.0[k], o.1[k], -1.0)] {
            if (rail_at - other_at).abs() > TOUCH {
                continue;
            }
            let (mut lo, mut hi) = (r.0.max(o.0), r.1.min(o.1));
            lo[k] = rail_at;
            hi[k] = rail_at;
            // A rail's whole end has to land on the other part -- except that an edge may run
            // past its ends by up to that part's own thickness, because a door panel let into
            // its stiles reaches into their grooves and so is wider than the rail it is grooved
            // into as well (which way round the panel is grooved first shouldn't decide whether
            // it can be). Further past than that is two parts crossing rather than meeting, and
            // the slack is deliberately too small to make a stile butt the rail it carries.
            let other = o.1 - o.0;
            let slack = 2.0 * other[thinnest(o)] + TOUCH;
            let whole = (0..3).filter(|&i| i != k).all(|i| {
                let covered = hi[i] - lo[i];
                (covered - size[i]).abs() < TOUCH || (covered - other[i]).abs() < TOUCH && size[i] - covered < slack
            });
            if whole {
                return Some(Butt { k, side, contact: (lo, hi) });
            }
        }
        None
    }

    /// `rail` (butting `other`) is flush with `other`'s end: they meet at a corner.
    fn flush_at_end(&self, rail: InstanceId, other: InstanceId, butt: &Butt) -> Result<bool, JoineryError> {
        let (r, o) = (self.part_box(rail, other)?, self.part_box(other, other)?);
        let l = longest(o);
        Ok(l != butt.k && ((r.0[l] - o.0[l]).abs() < TOUCH || (r.1[l] - o.1[l]).abs() < TOUCH))
    }
}

impl Document {
    fn parts(&self) -> Parts<'_> {
        Parts { scene: self.scene(), path: self.path() }
    }

    /// How `a` and `b` (instances in the container being edited) sit, and suggested sizes.
    pub fn joint_fit(&self, a: InstanceId, b: InstanceId) -> Result<Fit, JoineryError> {
        let p = self.parts();
        if a == b || p.definition(a)? == p.definition(b)? && p.relative(a, b)?.translation.length() < TOUCH {
            return Err(JoineryError::NotParts);
        }
        let (ab, bb) = (p.part_box(a, b)?, p.part_box(b, b)?);
        let mut fit = Fit {
            overlap: false,
            half_lap: false,
            butt: None,
            corner: false,
            let_in_depth: 0.25,
            tenon: Tenon { length: 1.0, thickness: 0.25, shoulder: 0.25, haunch: 0.0, fit: 0.0 },
            dowels: Dowels { count: 2, diameter: 0.375, depth: 1.0, fit: 0.0 },
            finger: 0.5,
            depth: 0.0,
            contact: (0.0, 0.0),
            joined: Vec::new(),
        };
        // The thinner part's thickness sets the finger size.
        let mut thick = (ab.1 - ab.0)[thinnest(ab)].min((bb.1 - bb.0)[thinnest(bb)]);
        if let Some(o) = intersect(ab, bb) {
            fit.overlap = true;
            fit.half_lap = half_lap_axis(ab, bb, o).is_some();
            let at_end = |part: Box3| {
                let l = longest(part);
                (o.0[l] - part.0[l]).abs() < TOUCH || (o.1[l] - part.1[l]).abs() < TOUCH
            };
            fit.corner = at_end(ab) && at_end(bb) && !fit.half_lap;
        }
        for (rail, other) in [(a, b), (b, a)] {
            let Some(butt) = p.butt(rail, other)? else { continue };
            fit.butt = Some((rail, other));
            fit.corner |= p.flush_at_end(rail, other, &butt)?;
            let o = p.part_box(other, other)?;
            let (thin, wide) = across(butt);
            let size = butt.contact.1 - butt.contact.0;
            let (rail_thick, rail_wide) = (size[thin], size[wide]);
            let depth = o.1[butt.k] - o.0[butt.k];
            thick = rail_thick.min(depth);
            fit.depth = depth;
            fit.contact = (rail_thick, rail_wide);
            fit.let_in_depth = sixteenth((depth / 3.0).min(0.5)).max(0.125);
            fit.tenon = Tenon {
                haunch: 0.0,
                fit: 0.0,
                length: sixteenth((depth * 2.0 / 3.0).min(1.5)).max(0.25),
                thickness: sixteenth(rail_thick / 3.0).max(0.125),
                shoulder: if rail_wide > 1.5 { 0.25 } else { 0.0 },
            };
            let diameter = if rail_thick >= 1.25 {
                0.5
            } else if rail_thick >= 0.6 {
                0.375
            } else {
                0.25
            };
            fit.dowels =
                Dowels { count: ((rail_wide / 3.0).round() as u32).max(1), diameter, depth: sixteenth((depth * 2.0 / 3.0).min(1.0)).max(0.25), fit: 0.0 };
            break;
        }
        fit.finger = sixteenth(thick.min(0.75)).max(0.125);
        let (da, db) = (p.definition(a)?, p.definition(b)?);
        fit.joined =
            self.scene().joints.iter().filter(|j| (j.cut, j.into) == (da, db) || (j.cut, j.into) == (db, da)).map(|j| (j.kind, j.detail.clone())).collect();
        fit.joined.dedup();
        Ok(fit)
    }

    /// Cut the overlap of `cut` out of `into` (a dado, groove, rabbet, notch or mortise).
    pub fn cut_overlap(&mut self, cut: InstanceId, into: InstanceId) -> Result<JointKind, JoineryError> {
        self.joint_edit(|scene, path| {
            let p = Parts { scene, path };
            let region = intersect(p.part_box(cut, into)?, p.part_box(into, into)?).ok_or(JoineryError::NoOverlap)?;
            let (kind, depth) = cut_box_in(scene, path, into, region)?;
            record(scene, path, kind, cut, into, format!("{} deep", format_length(depth)))?;
            Ok(kind)
        })
    }

    /// Let `part`'s end (butted against `into`) into it by `depth`: the part grows by `depth`
    /// and `into` gets a dado, or a rabbet at its edge, to take it.
    pub fn let_in(&mut self, part: InstanceId, into: InstanceId, depth: f64) -> Result<JointKind, JoineryError> {
        let before = self.scene().joints.len();
        let made = self.let_in_made(part, into, depth)?;
        self.note_sizes_if_new(before, vec![depth]);
        Ok(made)
    }

    fn let_in_made(&mut self, part: InstanceId, into: InstanceId, depth: f64) -> Result<JointKind, JoineryError> {
        self.joint_edit(|scene, path| {
            let p = Parts { scene, path };
            let Some(butt) = p.butt(part, into)? else {
                return repeat(scene, path, part, into, |k| {
                    !matches!(k, JointKind::MortiseAndTenon | JointKind::Dowels | JointKind::BoxJoint | JointKind::HalfLap)
                });
            };
            let o = p.part_box(into, into)?;
            if depth <= EPS || depth > o.1[butt.k] - o.0[butt.k] + TOUCH {
                return Err(JoineryError::Size("The depth must be more than zero and no more than the other part's thickness."));
            }
            let region = extrude(butt, depth);
            grow_into(scene, path, part, into, butt, region)?;
            let (kind, depth) = cut_box_in(scene, path, into, region)?;
            record(scene, path, kind, part, into, format!("{} deep", format_length(depth)))?;
            Ok(kind)
        })
    }

    /// A half-lap: each of two crossing parts loses half the overlap, `top` its upper half.
    pub fn half_lap(&mut self, top: InstanceId, bottom: InstanceId) -> Result<(), JoineryError> {
        self.joint_edit(|scene, path| {
            let p = Parts { scene, path };
            let (top_box, bottom_box) = (p.part_box(top, bottom)?, p.part_box(bottom, bottom)?);
            let overlap = intersect(top_box, bottom_box).ok_or(JoineryError::NoOverlap)?;
            if p.definition(top)? == p.definition(bottom)? {
                return Err(JoineryError::Size("Half-lapping two copies of one component would cut both halves from each."));
            }
            let k = half_lap_axis(top_box, bottom_box, overlap).ok_or(JoineryError::Size(
                "A half lap needs the parts to cross right through each other, so each half reaches a face. These only overlap part way.",
            ))?;
            let middle = (overlap.0[k] + overlap.1[k]) / 2.0;
            let (mut upper, mut lower) = (overlap, overlap);
            upper.0[k] = middle;
            lower.1[k] = middle;
            let upper_in_top = transform_box(&p.relative(bottom, top)?, upper);
            cut_box_in(scene, path, top, upper_in_top)?;
            cut_box_in(scene, path, bottom, lower)?;
            let detail = format!("{} deep", format_length((overlap.1 - overlap.0)[k] / 2.0));
            record(scene, path, JointKind::HalfLap, top, bottom, detail)
        })
    }

    /// A mortise and tenon: `rail`'s end (butted against `stile`) grows a tenon, and `stile`
    /// gets a mortise to take it.
    pub fn mortise_and_tenon(&mut self, rail: InstanceId, stile: InstanceId, tenon: Tenon) -> Result<(), JoineryError> {
        let before = self.scene().joints.len();
        self.mortise_and_tenon_made(rail, stile, tenon)?;
        self.note_sizes_if_new(before, vec![tenon.length, tenon.thickness, tenon.shoulder, tenon.fit, 0.0, f64::from(u8::from(tenon.haunch > 0.0))]);
        Ok(())
    }

    fn mortise_and_tenon_made(&mut self, rail: InstanceId, stile: InstanceId, tenon: Tenon) -> Result<(), JoineryError> {
        if tenon.length <= EPS || tenon.thickness <= EPS || tenon.shoulder < 0.0 {
            return Err(JoineryError::Size("The tenon needs a length and a thickness."));
        }
        self.joint_edit(|scene, path| {
            let p = Parts { scene, path };
            let Some(butt) = p.butt(rail, stile)? else {
                return repeat(scene, path, rail, stile, |k| k == JointKind::MortiseAndTenon).map(|_| ());
            };
            let o = p.part_box(stile, stile)?;
            if tenon.length > o.1[butt.k] - o.0[butt.k] + TOUCH {
                return Err(JoineryError::Size("The tenon is longer than the other part is deep."));
            }
            let (thin, wide) = across(butt);
            let size = butt.contact.1 - butt.contact.0;
            if tenon.thickness >= size[thin] - EPS || 2.0 * tenon.shoulder >= size[wide] - EPS {
                return Err(JoineryError::Size("The tenon must be thinner and narrower than the rail."));
            }
            let mut region = extrude(butt, tenon.length);
            let mid = (region.0[thin] + region.1[thin]) / 2.0;
            region.0[thin] = mid - tenon.thickness / 2.0;
            region.1[thin] = mid + tenon.thickness / 2.0;
            region.0[wide] += tenon.shoulder;
            region.1[wide] -= tenon.shoulder;
            // A haunch fills the shoulder toward the stile's nearer end (a panel groove runs out there):
            // the tenon and haunch come out together as deep as the haunch, then the tenon goes on.
            let haunched = tenon.haunch > EPS && tenon.shoulder > EPS && tenon.haunch < tenon.length;
            if haunched {
                let k = butt.k;
                let mut both = region;
                if butt.contact.0[wide] - o.0[wide] < o.1[wide] - butt.contact.1[wide] {
                    both.0[wide] = butt.contact.0[wide];
                } else {
                    both.1[wide] = butt.contact.1[wide];
                }
                let c = butt.contact.0[k];
                let step = c + butt.side * tenon.haunch;
                let toward = DVec3::AXES[k] * butt.side;
                push_polygon_in(scene, path, rail, stile, &face_rect(both, k, c), toward, -tenon.haunch)?;
                push_polygon_in(scene, path, rail, stile, &face_rect(region, k, step), toward, -(tenon.length - tenon.haunch))?;
                // Its mortise, bigger by the fit allowance: wider and thicker by it (within the
                // stile), and deeper by it past the tenon's end.
                let room = |(mut lo, mut hi): Box3| {
                    if tenon.fit > EPS {
                        for axis in [thin, wide] {
                            lo[axis] = (lo[axis] - tenon.fit / 2.0).max(o.0[axis]);
                            hi[axis] = (hi[axis] + tenon.fit / 2.0).min(o.1[axis]);
                        }
                    }
                    (lo, hi)
                };
                push_polygon_in(scene, path, stile, stile, &face_rect(room(both), k, c), -toward, tenon.haunch)?;
                push_polygon_in(scene, path, stile, stile, &face_rect(room(region), k, step), -toward, tenon.length - tenon.haunch + tenon.fit.max(0.0))?;
            } else {
                grow_into(scene, path, rail, stile, butt, region)?;
                // The mortise, bigger than the tenon by the fit allowance (deeper too), within the stile.
                let mut mortise = region;
                if tenon.fit > EPS {
                    let k = butt.k;
                    for axis in [thin, wide] {
                        mortise.0[axis] -= tenon.fit / 2.0;
                        mortise.1[axis] += tenon.fit / 2.0;
                    }
                    if butt.side > 0.0 {
                        mortise.1[k] += tenon.fit;
                    } else {
                        mortise.0[k] -= tenon.fit;
                    }
                    mortise.0 = mortise.0.max(o.0);
                    mortise.1 = mortise.1.min(o.1);
                }
                cut_box_in(scene, path, stile, mortise)?;
            }
            let detail = format!(
                "{} long, {} x {} tenon{}{}",
                format_length(tenon.length),
                format_length(tenon.thickness),
                format_length(size[wide] - 2.0 * tenon.shoulder),
                if haunched { format!(", {} haunch", format_length(tenon.haunch)) } else { String::new() },
                if tenon.fit > EPS { format!(", mortise {} roomier", format_length(tenon.fit)) } else { String::new() }
            );
            record(scene, path, JointKind::MortiseAndTenon, rail, stile, detail)
        })
    }

    /// Dowels across a butt joint: matching holes in `part`'s end and `into`'s face, spread
    /// evenly across the part's width.
    pub fn dowels(&mut self, part: InstanceId, into: InstanceId, dowels: Dowels) -> Result<(), JoineryError> {
        let before = self.scene().joints.len();
        let sizes = vec![f64::from(dowels.count), dowels.diameter, dowels.depth, dowels.fit];
        self.dowels_made(part, into, dowels)?;
        self.note_sizes_if_new(before, sizes);
        Ok(())
    }

    fn dowels_made(&mut self, part: InstanceId, into: InstanceId, dowels: Dowels) -> Result<(), JoineryError> {
        if dowels.count == 0 || dowels.diameter <= EPS || dowels.depth <= EPS {
            return Err(JoineryError::Size("Dowels need a count, a diameter and a depth."));
        }
        self.joint_edit(|scene, path| {
            let p = Parts { scene, path };
            let Some(butt) = p.butt(part, into)? else {
                return repeat(scene, path, part, into, |k| k == JointKind::Dowels).map(|_| ());
            };
            let (thin, wide) = across(butt);
            let size = butt.contact.1 - butt.contact.0;
            let o = p.part_box(into, into)?;
            if dowels.diameter >= size[thin] - EPS {
                return Err(JoineryError::Size("The dowels must be thinner than the part."));
            }
            if dowels.depth >= o.1[butt.k] - o.0[butt.k] - EPS {
                return Err(JoineryError::Size("The holes would go right through the other part."));
            }
            let spacing = size[wide] / f64::from(dowels.count);
            if spacing < dowels.diameter + EPS {
                return Err(JoineryError::Size("Too many dowels for the width."));
            }
            let to_part = p.relative(into, part)?;
            // `into`'s face, toward the part; the part's end faces the other way.
            let face_normal = DVec3::AXES[butt.k] * -butt.side;
            let end_normal = to_part.transform_vector3(-face_normal).normalize();
            // Holes bigger than the dowels by the fit allowance.
            let radius = (dowels.diameter + dowels.fit.max(0.0)) / 2.0;
            for i in 0..dowels.count {
                let mut c = butt.contact.0;
                c[thin] = (butt.contact.0[thin] + butt.contact.1[thin]) / 2.0;
                c[wide] = butt.contact.0[wide] + spacing * (f64::from(i) + 0.5);
                drill_in(scene, path, into, c, face_normal, radius, dowels.depth)?;
                drill_in(scene, path, part, to_part.transform_point3(c), end_normal, radius, dowels.depth)?;
            }
            let detail = format!("{} x {} dowels, {} deep each side", dowels.count, format_length(dowels.diameter), format_length(dowels.depth));
            let hardware = Hardware { name: format!("{} x {} dowel", format_length(dowels.diameter), format_length(2.0 * dowels.depth)), count: dowels.count };
            record_with(scene, path, JointKind::Dowels, part, into, detail, Some(hardware))
        })
    }

    /// A box joint at the corner where `a` and `b` meet (butted: the butting part first grows
    /// through the other's thickness): an odd number of alternating fingers about `finger`
    /// wide across the width.
    pub fn box_joint(&mut self, a: InstanceId, b: InstanceId, finger: f64) -> Result<(), JoineryError> {
        let before = self.scene().joints.len();
        self.box_joint_made(a, b, finger)?;
        self.note_sizes_if_new(before, vec![finger]);
        Ok(())
    }

    fn box_joint_made(&mut self, a: InstanceId, b: InstanceId, finger: f64) -> Result<(), JoineryError> {
        if finger <= EPS {
            return Err(JoineryError::Size("The fingers need a width."));
        }
        let fit = self.joint_fit(a, b)?;
        if !fit.corner {
            return Err(JoineryError::NotCorner);
        }
        self.joint_edit(|scene, path| {
            if !fit.overlap
                && let Some((rail, other)) = fit.butt
            {
                // Grow the butting part through the other's thickness, flush with its outside.
                let p = Parts { scene, path };
                let butt = p.butt(rail, other)?.ok_or(JoineryError::NotCorner)?;
                let o = p.part_box(other, other)?;
                grow_into(scene, path, rail, other, butt, extrude(butt, o.1[butt.k] - o.0[butt.k]))?;
            }
            let p = Parts { scene, path };
            let (ab, bb) = (p.part_box(a, b)?, p.part_box(b, b)?);
            let o = intersect(ab, bb).ok_or(JoineryError::NotCorner)?;
            // Fingers run across the width both parts share.
            let size = o.1 - o.0;
            let spans = |bx: Box3, i: usize| (bx.0[i] - o.0[i]).abs() < TOUCH && (bx.1[i] - o.1[i]).abs() < TOUCH;
            let w = (0..3).filter(|&i| spans(ab, i) && spans(bb, i)).max_by(|&x, &y| size[x].total_cmp(&size[y])).ok_or(JoineryError::NotCorner)?;
            let mut n = ((size[w] / finger).round() as u32).max(3);
            if n.is_multiple_of(2) {
                n += 1;
            }
            let f = size[w] / f64::from(n);
            let to_a = p.relative(b, a)?;
            for i in 0..n {
                let mut region = o;
                region.0[w] = o.0[w] + f * f64::from(i);
                region.1[w] = o.0[w] + f * f64::from(i + 1);
                // `a` keeps the odd fingers, `b` the even ones.
                if i % 2 == 0 {
                    cut_box_in(scene, path, a, transform_box(&to_a, region))?;
                } else {
                    cut_box_in(scene, path, b, region)?;
                }
            }
            record(scene, path, JointKind::BoxJoint, a, b, format!("{n} fingers, {} wide", format_length(f)))
        })
    }

    /// The joints a part has, as `(joint, the other part's name)`.
    pub fn joints_of(&self, instance: InstanceId) -> Vec<(Joint, String)> {
        let Some(def) = self.container().instance(instance).map(|i| i.definition) else { return Vec::new() };
        let scene = self.scene();
        let name = |d: DefinitionId| scene.definition(d).map_or_else(|| "a deleted part".to_owned(), |d| d.name.clone());
        scene.joints.iter().filter(|j| j.cut == def || j.into == def).map(|j| (j.clone(), name(if j.cut == def { j.into } else { j.cut }))).collect()
    }

    /// Make a joint on a copy of the scene, then keep it as one undo step; nothing changes if
    /// it fails.
    fn joint_edit<R>(&mut self, change: impl FnOnce(&mut Scene, &[InstanceId]) -> Result<R, JoineryError>) -> Result<R, JoineryError> {
        let path = self.path().to_vec();
        let mut trial = self.scene().clone();
        let result = change(&mut trial, &path)?;
        self.edit_scene(|scene, _| *scene = trial);
        Ok(result)
    }
}

/// The parts don't touch, but these two designs already have this joint: another copy of a shared
/// component made it (the back apron, a copy of the front, already has its tenons). Record it
/// again, changing nothing; otherwise they don't touch.
fn repeat(scene: &mut Scene, path: &[InstanceId], part: InstanceId, into: InstanceId, kind: impl Fn(JointKind) -> bool) -> Result<JointKind, JoineryError> {
    let p = Parts { scene, path };
    let (cut, into_def) = (p.definition(part)?, p.definition(into)?);
    let earlier = scene.joints.iter().find(|j| j.cut == cut && j.into == into_def && kind(j.kind)).cloned().ok_or(JoineryError::NotTouching)?;
    scene.joints.push(earlier.clone());
    Ok(earlier.kind)
}

/// Note the joint on the drawing.
fn record(scene: &mut Scene, path: &[InstanceId], kind: JointKind, cut: InstanceId, into: InstanceId, detail: String) -> Result<(), JoineryError> {
    record_with(scene, path, kind, cut, into, detail, None)
}

/// Note the joint and the pieces it uses.
fn record_with(
    scene: &mut Scene,
    path: &[InstanceId],
    kind: JointKind,
    cut: InstanceId,
    into: InstanceId,
    detail: String,
    hardware: Option<Hardware>,
) -> Result<(), JoineryError> {
    let p = Parts { scene, path };
    let (cut, into) = (p.definition(cut)?, p.definition(into)?);
    let ops = std::mem::take(&mut scene.pending_ops);
    scene.joints.push(Joint { kind, cut, into, detail, hardware, ops, before: Vec::new(), after: Vec::new(), sizes: Vec::new() });
    Ok(())
}

/// The contact rectangle of `butt` pushed `depth` into the other part.
fn extrude(butt: Butt, depth: f64) -> Box3 {
    let (mut lo, mut hi) = butt.contact;
    if butt.side > 0.0 {
        hi[butt.k] = lo[butt.k] + depth;
    } else {
        lo[butt.k] = hi[butt.k] - depth;
    }
    (lo, hi)
}

/// The contact's two in-plane axes: (thinner, wider).
fn across(butt: Butt) -> (usize, usize) {
    let size = butt.contact.1 - butt.contact.0;
    let (u, v) = ((butt.k + 1) % 3, (butt.k + 2) % 3);
    if size[u] <= size[v] { (u, v) } else { (v, u) }
}

/// The definition holding a part's own faces, and the map from its coordinates to the part's:
/// through wrappers (a component made from a group holds just that group).
fn geometry(scene: &Scene, path: &[InstanceId], instance: InstanceId) -> Result<(DefinitionId, DAffine3), JoineryError> {
    let mut def = Parts { scene, path }.definition(instance)?;
    let mut to_part = DAffine3::IDENTITY;
    for _ in 0..8 {
        let container = &scene.definition(def).ok_or(JoineryError::NotParts)?.container;
        if container.model.faces().next().is_some() {
            break;
        }
        let mut inner = container.instances();
        match (inner.next(), inner.next()) {
            (Some((_, only)), None) => {
                to_part *= only.transform;
                def = only.definition;
            }
            _ => break,
        }
    }
    Ok((def, to_part))
}

/// One cut or addition a joint made to a part's geometry, in that geometry's coordinates: a
/// polygon drawn on the surface facing `normal`, pushed (negative) or pulled by `distance`.
/// Joints keep theirs, so one can be taken out by rebuilding its parts without it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointOp {
    pub part: DefinitionId,
    pub points: Vec<DVec3>,
    pub normal: DVec3,
    pub distance: f64,
    /// Drilled instead (a pocket hole's angled bore): these rods cut out of the part. `points`,
    /// `normal` and `distance` then only say roughly where it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drill: Vec<crate::solid::Rod>,
}

/// A planned push or pull, before it's made.
struct Plan {
    points: Vec<DVec3>,
    normal: DVec3,
    distance: f64,
    drill: Vec<crate::solid::Rod>,
}

/// Make a planned cut or addition on `instance`'s geometry (a group shared with copies gets its
/// own first), and log it for the joint being made. `plan` gets the geometry and the map from
/// the part's coordinates into it.
fn apply<R>(
    scene: &mut Scene,
    path: &[InstanceId],
    instance: InstanceId,
    plan: impl FnOnce(&Model, DAffine3) -> Result<(Plan, R), JoineryError>,
) -> Result<R, JoineryError> {
    scene.make_unique_if_group(path, instance);
    let (def, to_part) = geometry(scene, path, instance)?;
    let model = &scene.definition(def).ok_or(JoineryError::NotParts)?.container.model;
    let (op, result) = plan(model, to_part.inverse())?;
    // How the part looked before its first joint, to rebuild it without one later.
    if !scene.joint_bases.iter().any(|(d, _)| *d == def) {
        let base = model.clone();
        scene.joint_bases.push((def, base));
    }
    let model = &mut scene.definition_mut(def).ok_or(JoineryError::NotParts)?.container.model;
    let op = JointOp { part: def, points: op.points, normal: op.normal, distance: op.distance, drill: op.drill };
    perform(model, &op)?;
    scene.pending_ops.push(op);
    Ok(result)
}

/// Cut `region` (in `instance`'s coordinates) out of it.
fn cut_box_in(scene: &mut Scene, path: &[InstanceId], instance: InstanceId, region: Box3) -> Result<(JointKind, f64), JoineryError> {
    let (def, _) = geometry(scene, path, instance)?;
    let grain = scene.definition(def).map(|d| (d.part.grain, crate::part::extents(d, glam::DMat3::IDENTITY)));
    apply(scene, path, instance, |model, from_part| {
        let (plan, kind, depth) = plan_cut(model, transform_box(&from_part, region), grain)?;
        Ok((plan, (kind, depth)))
    })
}

/// Grow `part` by `region` (in `frame`'s coordinates), which sits against its end: a let-in
/// shelf's extra length, a tenon.
fn grow_into(scene: &mut Scene, path: &[InstanceId], part: InstanceId, frame: InstanceId, butt: Butt, region: Box3) -> Result<(), JoineryError> {
    let to_part = Parts { scene, path }.relative(frame, part)?;
    let in_part = transform_box(&to_part, region);
    apply(scene, path, part, |_, from_part| {
        let in_model = transform_box(&from_part, in_part);
        // It grows the way its end faces: toward the other part.
        let toward = from_part.transform_vector3(to_part.transform_vector3(DVec3::AXES[butt.k] * butt.side));
        let axis = (0..3).max_by(|&a, &b| toward[a].abs().total_cmp(&toward[b].abs())).unwrap_or(0);
        let outward = toward[axis].signum();
        let at = if outward > 0.0 { in_model.0[axis] } else { in_model.1[axis] };
        let plan = Plan {
            points: face_rect(in_model, axis, at).to_vec(),
            normal: DVec3::AXES[axis] * outward,
            distance: in_model.1[axis] - in_model.0[axis],
            drill: Vec::new(),
        };
        Ok((plan, ()))
    })
}

/// A round hole into `instance` (`center` and `normal` in its coordinates).
fn drill_in(scene: &mut Scene, path: &[InstanceId], instance: InstanceId, center: DVec3, normal: DVec3, radius: f64, depth: f64) -> Result<(), JoineryError> {
    apply(scene, path, instance, |_, from_part| {
        let normal = from_part.transform_vector3(normal).normalize();
        let points = circle_points(from_part.transform_point3(center), normal, radius, 24);
        Ok((Plan { points, normal, distance: -depth, drill: Vec::new() }, ()))
    })
}

/// Drill `rods` (in another part's coordinates, `to_part` mapping them into `instance`'s) into
/// `instance`. `region` (same coordinates) is roughly where, opening onto the face toward
/// `facing`: listed and placed on the build sheet from it.
fn bore_in(
    scene: &mut Scene,
    path: &[InstanceId],
    instance: InstanceId,
    to_part: &DAffine3,
    rods: &[Rod],
    region: Box3,
    facing: DVec3,
) -> Result<(), JoineryError> {
    let in_part = transform_box(to_part, region);
    let facing = to_part.transform_vector3(facing);
    apply(scene, path, instance, |_, from_part| {
        let t = from_part * *to_part;
        let drill = rods.iter().map(|r| Rod { from: t.transform_point3(r.from), to: t.transform_point3(r.to), ..*r }).collect();
        let bx = transform_box(&from_part, in_part);
        let toward = from_part.transform_vector3(facing);
        let axis = (0..3).max_by(|&a, &b| toward[a].abs().total_cmp(&toward[b].abs())).unwrap_or(0);
        let outward = toward[axis].signum();
        let at = if outward > 0.0 { bx.1[axis] } else { bx.0[axis] };
        let points = face_rect(bx, axis, at).to_vec();
        Ok((Plan { points, normal: DVec3::AXES[axis] * outward, distance: -(bx.1[axis] - bx.0[axis]), drill }, ()))
    })
}

/// Push a polygon (in `frame`'s coordinates, on the surface facing `normal`) into `instance` by
/// `depth`: a dovetail socket, the waste between tails.
fn push_polygon_in(
    scene: &mut Scene,
    path: &[InstanceId],
    instance: InstanceId,
    frame: InstanceId,
    points: &[DVec3],
    normal: DVec3,
    depth: f64,
) -> Result<(), JoineryError> {
    let to_part = Parts { scene, path }.relative(frame, instance)?;
    apply(scene, path, instance, |_, from_part| {
        let t = from_part * to_part;
        let points = points.iter().map(|&p| t.transform_point3(p)).collect();
        Ok((Plan { points, normal: t.transform_vector3(normal).normalize(), distance: -depth, drill: Vec::new() }, ()))
    })
}

fn transform_box(t: &DAffine3, (lo, hi): Box3) -> Box3 {
    let (mut a, mut b) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for i in 0..8 {
        let c =
            t.transform_point3(DVec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }));
        a = a.min(c);
        b = b.max(c);
    }
    // Snap away floating-point noise from the transforms.
    let snap = |v: DVec3| (v * 1e9).round() / 1e9;
    (snap(a), snap(b))
}

/// The rectangle of `bx` on the plane `axis = at`.
fn face_rect(bx: Box3, axis: usize, at: f64) -> [DVec3; 4] {
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let corner = |a: f64, b: f64| {
        let mut p = DVec3::ZERO;
        p[axis] = at;
        p[u] = a;
        p[v] = b;
        p
    };
    let (lo, hi) = bx;
    [corner(lo[u], lo[v]), corner(hi[u], lo[v]), corner(hi[u], hi[v]), corner(lo[u], hi[v])]
}

/// The model's face through `point`, facing `normal`.
fn face_under(model: &Model, point: DVec3, normal: DVec3) -> Option<crate::FaceId> {
    model.faces().find_map(|(id, f)| {
        let on_plane = (point - model.vertex(f.outer[0])).dot(f.normal).abs() < TOUCH;
        (f.normal.dot(normal) > 1.0 - 1e-6 && on_plane && model.face_contains(f, point)).then_some(id)
    })
}

/// Where to ask about the face a cut opens onto: its middle, then just inside each corner.
///
/// The middle alone is the wrong question where the cut crosses a hole. A groove run across a
/// board with a 20" hole in it has no face at its middle at all, so the board's top was passed
/// over and the groove cut in from the side instead: it stopped at the hole, left the far side
/// standing, and was written down as a notch as deep as the board is wide (#64). The corners are
/// where such a cut still reaches material, and they are nudged inward because a corner sits on
/// the edge of the neighbouring face as much as on the cut's own.
fn probes(points: &[DVec3]) -> impl Iterator<Item = DVec3> + '_ {
    let center = points.iter().copied().sum::<DVec3>() / points.len() as f64;
    std::iter::once(center).chain(points.iter().map(move |&p| p + (center - p) * 0.01))
}

/// The model's face under the cut `points`, facing `normal`.
fn face_under_cut(model: &Model, points: &[DVec3], normal: DVec3) -> Option<crate::FaceId> {
    probes(points).find_map(|p| face_under(model, p, normal))
}

/// Whether pushing or pulling the cut `points` by `distance` was already done: a face where it
/// would end, facing the same way (a pocket's floor, a tenon's end).
fn cut_already_done(model: &Model, points: &[DVec3], normal: DVec3, distance: f64) -> bool {
    probes(points).any(|p| face_under(model, p + normal * distance, normal).is_some())
}

/// Make `op` on `model`: drill it, or draw and push or pull.
fn perform(model: &mut Model, op: &JointOp) -> Result<(), JoineryError> {
    if op.drill.is_empty() {
        return draw_and_push(model, &op.points, op.normal, op.distance);
    }
    *model = crate::solid::drill(model, &op.drill).ok_or(JoineryError::NoSurface)?;
    Ok(())
}

/// Draw `points` on the surface facing `normal` and push or pull the face it makes by
/// `distance`. When the polygon is a whole existing face, that face is used.
fn draw_and_push(model: &mut Model, points: &[DVec3], normal: DVec3, distance: f64) -> Result<(), JoineryError> {
    // Already done here: another copy of a shared component got this same cut or tenon.
    if face_under_cut(model, points, normal).is_none() && cut_already_done(model, points, normal, distance) {
        return Ok(());
    }
    let mut trial = model.clone();
    let face = match trial.draw_polygon(points, normal) {
        Some(face) => face,
        // The polygon is a whole face already (a shelf's entire end).
        None => face_under_cut(&trial, points, normal).ok_or(JoineryError::NoSurface)?,
    };
    if face_under_cut(&trial, points, normal) != Some(face) {
        return Err(JoineryError::NoSurface);
    }
    trial.push_pull(face, distance).map_err(|e| JoineryError::Geometry(e.to_string()))?;
    *model = trial;
    Ok(())
}

/// Plan cutting the box `bx` out of the model: its face on the surface it opens onto (its
/// largest face lying on the part's outside), pushed in. Also what kind of cut that is and its
/// depth. `grain` (the part's grain axis and extents) tells a groove (along the grain) from a
/// dado.
fn plan_cut(model: &Model, bx: Box3, grain: Option<(Option<crate::part::PartAxis>, Option<DVec3>)>) -> Result<(Plan, JointKind, f64), JoineryError> {
    let (plo, phi) = model.bounds().ok_or(JoineryError::NoSurface)?;
    let size = bx.1 - bx.0;
    let mut entries: Vec<(usize, f64, f64)> = Vec::new(); // (axis, sign, area)
    for k in 0..3 {
        let area = size[(k + 1) % 3] * size[(k + 2) % 3];
        if (bx.1[k] - phi[k]).abs() < TOUCH {
            entries.push((k, 1.0, area));
        }
        if (bx.0[k] - plo[k]).abs() < TOUCH {
            entries.push((k, -1.0, area));
        }
    }
    entries.sort_by(|a, b| b.2.total_cmp(&a.2));
    let at = |k: usize, sign: f64| if sign > 0.0 { phi[k] } else { plo[k] };
    let &(k, sign, _) = entries
        .iter()
        .find(|&&(k, sign, _)| {
            let normal = DVec3::AXES[k] * sign;
            let opening = face_rect(bx, k, at(k, sign));
            face_under_cut(model, &opening, normal).is_some() || cut_already_done(model, &opening, normal, -size[k])
        })
        .ok_or(JoineryError::NoSurface)?;
    let plan = Plan { points: face_rect(bx, k, at(k, sign)).to_vec(), normal: DVec3::AXES[k] * sign, distance: -size[k], drill: Vec::new() };

    // What kind of cut: which of the part's other faces the box reaches.
    let (u, v) = ((k + 1) % 3, (k + 2) % 3);
    let reaches = |i: usize| u8::from((bx.0[i] - plo[i]).abs() < TOUCH) + u8::from((bx.1[i] - phi[i]).abs() < TOUCH);
    let kind = match (reaches(u), reaches(v)) {
        (2, 0) | (0, 2) => {
            let along = if reaches(u) == 2 { u } else { v };
            let grain_axis = grain
                .and_then(|(g, ext)| g.map(crate::part::PartAxis::index).or_else(|| ext.map(|e| (0..3).max_by(|&a, &b| e[a].total_cmp(&e[b])).unwrap_or(0))));
            if grain_axis == Some(along) { JointKind::Groove } else { JointKind::Dado }
        }
        (2, 1) | (1, 2) => JointKind::Rabbet,
        // A pocket: long and narrow is a stopped groove (a panel's edge), else a mortise.
        (0, 0) if reaches(k) < 2 && size[u].max(size[v]) > 3.0 * size[u].min(size[v]) => JointKind::Groove,
        (0, 0) if reaches(k) < 2 => JointKind::Mortise,
        _ => JointKind::Notch,
    };
    Ok((plan, kind, size[k]))
}

/// The geometry of each part the joint at `index` changed, rebuilt from how it looked before
/// its first joint with every other joint's cuts. Errors if a part was changed by hand since
/// (rebuilding would lose that), or the joint was made before joints kept their cuts.
fn rebuilt_without(scene: &Scene, index: usize) -> Result<Vec<(DefinitionId, Model)>, JoineryError> {
    let joint = scene.joints.get(index).ok_or(JoineryError::NotParts)?;
    if joint.ops.is_empty() && joint.kind != JointKind::PocketScrews {
        // Shared components: a copy's record has no cuts of its own when another copy made them.
        let shared = scene.joints.iter().enumerate().any(|(i, j)| i != index && j.cut == joint.cut && j.into == joint.into && j.kind == joint.kind);
        if !shared {
            return Err(JoineryError::Size(
                "That joint was made in an older version of WoodSketch, so it can't be taken out on its own. Use Undo, or rebuild the parts.",
            ));
        }
    }
    let parts: std::collections::BTreeSet<DefinitionId> = joint.ops.iter().map(|o| o.part).collect();
    let replay = |base: &Model, def: DefinitionId, skip: Option<usize>| -> Result<Model, JoineryError> {
        let mut model = base.clone();
        for (i, j) in scene.joints.iter().enumerate() {
            if Some(i) == skip {
                continue;
            }
            for op in j.ops.iter().filter(|o| o.part == def) {
                perform(&mut model, op)?;
            }
        }
        Ok(model)
    };
    let same = |a: &Model, b: &Model| serde_json::to_string(a).ok() == serde_json::to_string(b).ok();
    let mut rebuilt = Vec::new();
    for def in parts {
        let (Some((_, base)), Some(current)) = (scene.joint_bases.iter().find(|(d, _)| *d == def), scene.definition(def)) else {
            return Err(JoineryError::Size("That joint can't be taken out on its own. Use Undo, or rebuild the parts."));
        };
        let (clean, without) = (replay(base, def, None)?, replay(base, def, Some(index))?);
        let current = &current.container.model;
        if same(&clean, current) {
            rebuilt.push((def, without));
            continue;
        }
        // Changed by hand since: take this joint's cuts back out of the part as it is, when doing
        // that to the part as its joints left it gives what rebuilding it would, and the volume
        // changes by the same (the hand's changes were elsewhere).
        let works = unmade(&clean, joint, def).is_some_and(|m| alike(&m, &without));
        let change = volume(&without) - volume(&clean);
        let kept =
            unmade(current, joint, def).filter(|m| works && (volume(m) - volume(current) - change).abs() < 1e-6 && (closed(m) || !closed(current))).ok_or(
                JoineryError::Size("A part in that joint was changed by hand where the joint is, and taking the joint out would lose that. Use Undo instead."),
            )?;
        rebuilt.push((def, kept));
    }
    Ok(rebuilt)
}

/// `model` with `joint`'s pushes and pulls on `def` undone, last first: each face pushed back
/// from where it ended up.
fn unmade(model: &Model, joint: &Joint, def: DefinitionId) -> Option<Model> {
    let mut model = model.clone();
    for op in joint.ops.iter().rev().filter(|o| o.part == def) {
        // A drilled hole can't be filled back in this way.
        if !op.drill.is_empty() {
            return None;
        }
        let points: Vec<DVec3> = op.points.iter().map(|p| *p + op.normal * op.distance).collect();
        draw_and_push(&mut model, &points, op.normal, -op.distance).ok()?;
    }
    Some(model)
}

/// The same solid, near enough: volume and bounds.
fn alike(a: &Model, b: &Model) -> bool {
    let bounds = match (a.bounds(), b.bounds()) {
        (Some((alo, ahi)), Some((blo, bhi))) => alo.abs_diff_eq(blo, 1e-6) && ahi.abs_diff_eq(bhi, 1e-6),
        (None, None) => true,
        _ => false,
    };
    bounds && (volume(a) - volume(b)).abs() < 1e-6
}

/// A closed model's volume (divergence theorem over its faces, each turned to its side).
fn volume(m: &Model) -> f64 {
    m.faces()
        .flat_map(|(_, f)| m.triangulate(f).into_iter().map(move |t| (t, f.normal)))
        .map(|([a, b, c], n)| {
            let v = a.dot(b.cross(c)) / 6.0;
            if (b - a).cross(c - a).dot(n) >= 0.0 { v } else { -v }
        })
        .sum()
}

/// Whether every edge has a face each side.
fn closed(m: &Model) -> bool {
    m.faces().count() > 0 && m.edges().all(|(id, _)| m.edge_faces(id).len() == 2)
}

impl Document {
    /// Take out the joint at `index` in [`Scene::joints`]: its parts are rebuilt with every
    /// other joint but this one (a tenon goes, its mortise fills in). One undo step.
    pub fn remove_joint(&mut self, index: usize) -> Result<(), JoineryError> {
        // Made by rebuilding its parts (at an angle): put back their shapes from before it, unless
        // a later joint changed them since.
        if let Some(joint) = self.scene().joints.get(index)
            && !joint.before.is_empty()
        {
            let parts: Vec<DefinitionId> = joint.before.iter().map(|(d, _)| *d).collect();
            let later = self.scene().joints[index + 1..].iter().any(|j| parts.contains(&j.cut) || parts.contains(&j.into));
            if later {
                return Err(JoineryError::Size("Another joint was made on these parts since: take that one out first, or use Undo."));
            }
            let same = |a: &Model, b: &Model| serde_json::to_string(a).ok() == serde_json::to_string(b).ok();
            let changed = joint.after.iter().any(|(d, after)| self.scene().definition(*d).is_some_and(|def| !same(&def.container.model, after)));
            if changed {
                return Err(JoineryError::Size(
                    "A part in that joint was changed by hand after it was made, and taking the joint out would lose that. Use Undo instead.",
                ));
            }
            let before = joint.before.clone();
            self.edit_scene(|scene, _| {
                for (def, model) in before {
                    if let Some(d) = scene.definition_mut(def) {
                        d.container.model = model;
                    }
                }
                scene.joints.remove(index);
            });
            return Ok(());
        }
        let rebuilt = rebuilt_without(self.scene(), index)?;
        self.edit_scene(|scene, _| {
            for (def, model) in rebuilt {
                if let Some(d) = scene.definition_mut(def) {
                    d.container.model = model;
                }
            }
            scene.joints.remove(index);
        });
        Ok(())
    }

    /// The joints a part has, each with its index in [`Scene::joints`] (for
    /// [`Document::remove_joint`]) and the other part's name.
    pub fn joint_list(&self, instance: InstanceId) -> Vec<(usize, Joint, String)> {
        let Some(def) = self.container().instance(instance).map(|i| i.definition) else { return Vec::new() };
        let scene = self.scene();
        let name = |d: DefinitionId| scene.definition(d).map_or_else(|| "a deleted part".to_owned(), |d| d.name.clone());
        scene
            .joints
            .iter()
            .enumerate()
            .filter(|(_, j)| j.cut == def || j.into == def)
            .map(|(i, j)| (i, j.clone(), name(if j.cut == def { j.into } else { j.cut })))
            .collect()
    }

    /// The joints a part has, for listing: each cut once (copies of a shared design repeat a
    /// joint for every meeting; those making the same cuts on this part are one row), with where
    /// it is on the part (`left`, `top`...) when two rows would otherwise read the same.
    pub fn joint_rows(&self, instance: InstanceId) -> Vec<JointRow> {
        let container = self.container();
        let Some(placed) = container.instance(instance) else { return Vec::new() };
        let def = placed.definition;
        let mut rows: Vec<JointRow> = Vec::new();
        for (index, joint, other) in self.joint_list(instance) {
            let here: Vec<&JointOp> = joint.ops.iter().filter(|op| op.part == def).collect();
            let same = |row: &JointRow| {
                let theirs: Vec<&JointOp> = row.joint.ops.iter().filter(|op| op.part == def).collect();
                row.joint.kind == joint.kind && row.other == other && row.joint.detail == joint.detail && theirs == here
            };
            if rows.iter().any(same) {
                continue;
            }
            rows.push(JointRow { index, joint, other, at: None });
        }
        // Where each is: from the part's middle toward its cuts, by the side that faces most.
        let scene = self.scene();
        let middle = scene.definition_bounds(def).map(|(lo, hi)| (lo + hi) / 2.0);
        for k in 0..rows.len() {
            let alike = rows.iter().filter(|r| r.joint.kind == rows[k].joint.kind && r.other == rows[k].other).count() > 1;
            let points: Vec<DVec3> = rows[k].joint.ops.iter().filter(|op| op.part == def).flat_map(|op| op.points.iter().copied()).collect();
            if !alike || points.is_empty() {
                continue;
            }
            let Some(middle) = middle else { continue };
            let center = points.iter().copied().sum::<DVec3>() / points.len() as f64;
            let toward = placed.transform.transform_vector3(center - middle);
            let named = [(DVec3::Z, "top"), (-DVec3::Z, "bottom"), (-DVec3::Y, "front"), (DVec3::Y, "back"), (-DVec3::X, "left"), (DVec3::X, "right")];
            rows[k].at = toward.try_normalize().and_then(|t| named.iter().max_by(|a, b| a.0.dot(t).total_cmp(&b.0.dot(t))).map(|(_, n)| (*n).to_owned()));
        }
        rows
    }

    /// The joints between `a` and `b` that are where these two meet. Joints are kept per design,
    /// so copies of shared components share them; a corner of a drawer whose sides and fronts are
    /// copies, joined at the opposite corner, isn't joined here: none of the joint's cuts are at
    /// this meeting. (A joint made before cuts were kept counts as here.)
    pub fn joints_here(&self, a: InstanceId, b: InstanceId) -> Vec<(usize, Joint, String)> {
        let container = self.container();
        let (Some(ia), Some(ib)) = (container.instance(a), container.instance(b)) else { return Vec::new() };
        let scene = self.scene();
        let world_box = |i: &crate::Instance| -> Option<Box3> {
            let (lo, hi) = scene.definition(i.definition)?.container.model.bounds()?;
            let corners = (0..8).map(|k| {
                i.transform.transform_point3(DVec3::new(
                    if k & 1 == 0 { lo.x } else { hi.x },
                    if k & 2 == 0 { lo.y } else { hi.y },
                    if k & 4 == 0 { lo.z } else { hi.z },
                ))
            });
            Some(corners.fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(l, h), p| (l.min(p), h.max(p))))
        };
        const TOL: f64 = 1e-3;
        let grow = |(lo, hi): Box3, by: f64| (lo - DVec3::splat(by), hi + DVec3::splat(by));
        let (Some(box_a), Some(box_b)) = (world_box(ia), world_box(ib)) else { return Vec::new() };
        let Some(meeting) = intersect(grow(box_a, TOL), grow(box_b, TOL)) else { return Vec::new() };
        let other = ib.definition;
        self.joint_list(a)
            .into_iter()
            .filter(|(_, j, _)| j.cut == other || j.into == other)
            .filter(|(_, j, _)| {
                j.ops.is_empty()
                    || j.ops.iter().any(|op| {
                        // The op's geometry is the part's (a board, or the one board in a group).
                        let placed = [(a, ia), (b, ib)].into_iter().find_map(|(id, i)| {
                            let (def, to_part) = geometry(scene, self.path(), id).ok()?;
                            (def == op.part).then(|| i.transform * to_part)
                        });
                        let Some(placed) = placed else { return false };
                        let (lo, hi) = grow(meeting, op.distance.abs() + TOL);
                        op.points.iter().map(|p| placed.transform_point3(*p)).any(|p| p.cmpge(lo).all() && p.cmple(hi).all())
                    })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::cutlist::cut_list;
    use crate::library::LIBRARY;

    fn board(doc: &mut Document, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [l, w, t]: [f64; 3]) -> InstanceId {
        let oak = doc.add_preset(LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        doc.add_board(&Board { origin, length_dir, width_dir, length: l, width: w, thickness: t }, Some(oak)).unwrap()
    }

    fn model(doc: &Document, part: InstanceId) -> &Model {
        let def = doc.container().instance(part).unwrap().definition;
        &doc.scene().definition(def).unwrap().container.model
    }

    fn closed(doc: &Document, part: InstanceId) -> bool {
        let model = model(doc, part);
        model.edges().all(|(id, _)| model.edge_faces(id).len() == 2)
    }

    /// A side standing up (3/4" thick, x in [-3/4, 0]; 11 1/4" deep along Y; 30" tall).
    fn side(doc: &mut Document) -> InstanceId {
        board(doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75])
    }

    #[test]
    fn an_overlapping_shelf_cuts_a_dado() {
        let mut doc = Document::default();
        let side = side(&mut doc);
        let shelf = board(&mut doc, DVec3::new(-0.25, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        let fit = doc.joint_fit(shelf, side).unwrap();
        assert!(fit.overlap && !fit.half_lap && !fit.corner, "{fit:?}");
        assert_eq!(doc.cut_overlap(shelf, side), Ok(JointKind::Dado));
        assert!(closed(&doc, side));
        assert_eq!(model(&doc, side).faces().count(), 10, "inner face in two, the dado's bottom and two walls");
        let lengths: Vec<f64> = cut_list(doc.scene()).materials[0].parts.iter().map(|p| p.length).collect();
        assert!(lengths.contains(&20.0) && lengths.contains(&30.0), "{lengths:?}");
        assert_eq!(doc.joints_of(side)[0].0.detail, "1/4\" deep");
        doc.undo();
        assert!(doc.joints_of(side).is_empty(), "one undo step");
    }

    #[test]
    fn a_butted_shelf_is_let_in_with_a_dado_and_grows() {
        let mut doc = Document::default();
        let side = side(&mut doc);
        let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        let fit = doc.joint_fit(shelf, side).unwrap();
        assert_eq!(fit.butt, Some((shelf, side)));
        assert_eq!(fit.let_in_depth, 0.25);
        assert_eq!(doc.let_in(shelf, side, 0.25), Ok(JointKind::Dado));
        assert!(closed(&doc, side) && closed(&doc, shelf));
        assert_eq!(doc.part_size(shelf).unwrap()[0], 20.25, "the shelf grew into the dado");
        let (lo, _) = doc.scene().bounds().unwrap();
        assert!((lo.x + 0.75).abs() < 1e-9, "nothing pokes out of the side");
    }

    #[test]
    fn a_butted_top_at_the_sides_end_is_let_in_with_a_rabbet() {
        let mut doc = Document::default();
        let side = side(&mut doc);
        let top = board(&mut doc, DVec3::new(0.0, 0.0, 29.25), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        assert_eq!(doc.let_in(top, side, 0.375), Ok(JointKind::Rabbet));
        assert!(closed(&doc, side) && closed(&doc, top));
    }

    #[test]
    fn an_overlapping_top_cuts_a_rabbet() {
        let mut doc = Document::default();
        let side = side(&mut doc);
        let top = board(&mut doc, DVec3::new(-0.375, 0.0, 29.25), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        assert_eq!(doc.cut_overlap(top, side), Ok(JointKind::Rabbet));
        assert!(closed(&doc, side));
    }

    #[test]
    fn two_shelves_cut_two_dados() {
        let mut doc = Document::default();
        let side = side(&mut doc);
        let a = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        let b = board(&mut doc, DVec3::new(0.0, 0.0, 4.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.let_in(a, side, 0.25).unwrap();
        doc.let_in(b, side, 0.25).unwrap();
        assert!(closed(&doc, side));
        assert_eq!(doc.joints_of(side).len(), 2);
    }

    #[test]
    fn a_panel_in_a_rail_cuts_a_groove_along_its_grain() {
        let mut doc = Document::default();
        let rail = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [24.0, 2.5, 0.75]);
        let panel = board(&mut doc, DVec3::new(0.0, 2.125, 0.25), DVec3::X, DVec3::Z, [24.0, 0.25, 10.0]);
        assert_eq!(doc.cut_overlap(panel, rail), Ok(JointKind::Groove));
        assert!(closed(&doc, rail));
    }

    #[test]
    fn a_panels_edge_against_a_post_is_let_into_a_groove() {
        let mut doc = Document::default();
        // A post standing up (x 0..3 1/2, y 0..1 1/2) and a 3/4" panel whose long edge (24")
        // butts its face at x = 3 1/2, centered on its thickness.
        let post = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::X, [84.0, 3.5, 1.5]);
        let panel = board(&mut doc, DVec3::new(3.5, 0.375, 30.0), DVec3::Z, DVec3::X, [24.0, 12.0, 0.75]);
        let fit = doc.joint_fit(panel, post).unwrap();
        assert_eq!(fit.butt, Some((panel, post)), "an edge counts, not just an end");
        assert_eq!(fit.let_in_depth, 0.5, "suggested depth tops out at 1/2\"");
        assert_eq!(doc.let_in(panel, post, 0.5), Ok(JointKind::Groove));
        assert!(closed(&doc, panel) && closed(&doc, post));
        assert_eq!(doc.part_size(panel), Some([24.0, 12.5, 0.75]), "the panel grew into the groove");
    }

    #[test]
    fn components_wrapping_a_group_still_half_lap() {
        let mut doc = Document::default();
        let a = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [20.0, 3.0, 0.75]);
        let b = board(&mut doc, DVec3::new(8.5, -8.0, 0.0), DVec3::Y, -DVec3::X, [20.0, 3.0, 0.75]);
        // Components made the old way: each wraps the board's group.
        let wrap = |doc: &mut Document, part: InstanceId| {
            doc.edit_scene(|scene, path| scene.group(path, &[crate::Entity::Instance(part)], crate::DefinitionKind::Component)).unwrap()
        };
        let (a, b) = (wrap(&mut doc, a), wrap(&mut doc, b));
        doc.half_lap(a, b).unwrap();
        let inner = |doc: &Document, part: InstanceId| geometry(doc.scene(), &[], part).unwrap().0;
        for part in [a, b] {
            let model = &doc.scene().definition(inner(&doc, part)).unwrap().container.model;
            assert!(model.faces().count() > 6, "the board inside was cut");
            assert!(model.edges().all(|(id, _)| model.edge_faces(id).len() == 2));
        }
    }

    #[test]
    fn making_one_group_a_component_converts_it() {
        let mut doc = Document::default();
        let part = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [20.0, 3.0, 0.75]);
        doc.selection_mut().extend([crate::Entity::Instance(part)]);
        assert_eq!(doc.group_selection(crate::DefinitionKind::Component), Some(part), "the same part, not a wrapper");
        let def = doc.scene().definition(doc.container().instance(part).unwrap().definition).unwrap();
        assert_eq!(def.kind, crate::DefinitionKind::Component);
        assert_eq!(def.name, "Component#1");
        assert!(def.container.model.faces().count() == 6, "its own faces, no group inside");
        doc.undo();
        assert_eq!(doc.scene().definition(doc.container().instance(part).unwrap().definition).unwrap().kind, crate::DefinitionKind::Group);
    }

    #[test]
    fn apart_parts_offer_nothing() {
        let mut doc = Document::default();
        let a = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [10.0, 3.0, 0.75]);
        let b = board(&mut doc, DVec3::new(0.0, 10.0, 0.0), DVec3::X, DVec3::Y, [10.0, 3.0, 0.75]);
        let fit = doc.joint_fit(a, b).unwrap();
        assert!(!fit.overlap && fit.butt.is_none() && !fit.corner);
        assert_eq!(doc.cut_overlap(a, b), Err(JoineryError::NoOverlap));
        assert_eq!(doc.let_in(a, b, 0.25), Err(JoineryError::NotTouching));
    }

    /// Punch a hole right through `part`, `size` across, centred on `at`, from its top face.
    fn hole_through(doc: &mut Document, part: InstanceId, at: DVec3, size: f64, depth: f64) {
        let def = doc.container().instance(part).unwrap().definition;
        doc.edit_scene(|scene, _| {
            let model = &mut scene.definition_mut(def).unwrap().container.model;
            let h = size / 2.0;
            let square = [
                DVec3::new(at.x - h, at.y - h, at.z),
                DVec3::new(at.x + h, at.y - h, at.z),
                DVec3::new(at.x + h, at.y + h, at.z),
                DVec3::new(at.x - h, at.y + h, at.z),
            ];
            draw_and_push(model, &square, DVec3::Z, -depth).unwrap();
        });
    }

    #[test]
    fn a_cut_crossing_a_hole_still_opens_onto_the_face_it_crosses() {
        // The board of #64: 200 x 60 x 30, with a 20" hole through the middle of its top.
        let mut doc = Document::default();
        let plank = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [200.0, 60.0, 30.0]);
        hole_through(&mut doc, plank, DVec3::new(100.0, 30.0, 30.0), 20.0, 30.0);
        // A second board 40" wide laid across it, sunk 9" into the top.
        let across = board(&mut doc, DVec3::new(120.0, -60.0, 21.0), DVec3::Y, -DVec3::X, [180.0, 40.0, 40.0]);

        // Cut from the top, 9" deep: the hole at the middle of the opening is not a reason to
        // come in from the side, which is what made it a 60"-deep notch that stopped at the hole.
        assert_eq!(doc.cut_overlap(across, plank), Ok(JointKind::Dado));
        let (joint, _) = doc.joints_of(plank)[0].clone();
        assert_eq!(joint.detail, "9\" deep", "the depth is the 9\" it was sunk, not the 60\" board width");

        // And the groove runs right across: no wood left standing on the far side of the hole.
        let m = model(&doc, plank);
        let standing = m
            .faces()
            .filter(|(_, f)| f.normal.dot(DVec3::Z) > 0.999)
            .filter(|(_, f)| (m.vertex(f.outer[0]).z - 30.0).abs() < 1e-6)
            .any(|(_, f)| m.face_contains(f, DVec3::new(100.0, 50.0, 30.0)));
        assert!(!standing, "the top at the far side of the hole should be cut away, not left standing");
    }

    #[test]
    fn a_half_lap_needs_the_parts_to_cross_right_through() {
        // The recipe of #66: the beam sits 9mm into a 30mm board, so halving the overlap would
        // bury a slot in the middle of each. Inches here; the shape is what matters.
        let mut doc = Document::default();
        let plank = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [200.0, 60.0, 30.0]);
        let beam = board(&mut doc, DVec3::new(120.0, -60.0, 21.0), DVec3::Y, -DVec3::X, [180.0, 40.0, 40.0]);

        // The Joinery panel has always said no to this pair. Now the cut says the same thing.
        assert!(!doc.joint_fit(beam, plank).unwrap().half_lap);
        assert!(matches!(doc.half_lap(beam, plank), Err(JoineryError::Size(_))), "a part-way overlap is not a half lap");
        assert!(doc.joints_of(plank).is_empty(), "nothing cut");
    }

    #[test]
    fn what_the_panel_offers_as_a_half_lap_is_what_a_half_lap_cuts() {
        // Both sides of the one rule, over the shapes two crossing boards can take.
        let cases: [(DVec3, [f64; 3], bool); 4] = [
            (DVec3::new(8.5, -8.0, 0.0), [20.0, 3.0, 0.75], true),    // flush: a real half lap
            (DVec3::new(8.5, -8.0, 0.25), [20.0, 3.0, 0.75], false),  // sunk part way
            (DVec3::new(8.5, -8.0, 0.0), [20.0, 3.0, 1.5], false),    // twice as thick
            (DVec3::new(8.5, -8.0, -0.25), [20.0, 3.0, 0.75], false), // standing proud
        ];
        for (origin, size, expected) in cases {
            let mut doc = Document::default();
            let a = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [20.0, 3.0, 0.75]);
            let b = board(&mut doc, origin, DVec3::Y, -DVec3::X, size);
            let offered = doc.joint_fit(a, b).unwrap().half_lap;
            assert_eq!(offered, expected, "the panel, for {origin} {size:?}");
            assert_eq!(doc.half_lap(a, b).is_ok(), expected, "the cut, for {origin} {size:?}");
        }
    }

    #[test]
    fn crossing_boards_half_lap() {
        let mut doc = Document::default();
        let a = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [20.0, 3.0, 0.75]);
        let b = board(&mut doc, DVec3::new(8.5, -8.0, 0.0), DVec3::Y, -DVec3::X, [20.0, 3.0, 0.75]);
        assert!(doc.joint_fit(a, b).unwrap().half_lap);
        doc.half_lap(a, b).unwrap();
        assert!(closed(&doc, a) && closed(&doc, b));
        assert_eq!(doc.joints_of(a)[0].0.kind, JointKind::HalfLap);
    }

    /// A stile standing up (x 0..3, y 0..1 1/2, z 0..30) and a rail butting its side.
    fn stile_and_rail(doc: &mut Document) -> (InstanceId, InstanceId) {
        let stile = board(doc, DVec3::ZERO, DVec3::Z, DVec3::X, [30.0, 3.0, 1.5]);
        let rail = board(doc, DVec3::new(3.0, 0.0, 12.5), DVec3::X, -DVec3::Z, [20.0, 2.5, 1.5]);
        (stile, rail)
    }

    #[test]
    fn a_rail_gets_a_tenon_and_the_stile_a_mortise() {
        let mut doc = Document::default();
        let (stile, rail) = stile_and_rail(&mut doc);
        let fit = doc.joint_fit(rail, stile).unwrap();
        assert_eq!(fit.butt, Some((rail, stile)));
        assert_eq!(fit.tenon.thickness, 0.5, "a third of the rail");
        doc.mortise_and_tenon(rail, stile, Tenon { length: 1.0, ..fit.tenon }).unwrap();
        assert!(closed(&doc, rail) && closed(&doc, stile));
        assert_eq!(doc.part_size(rail).unwrap()[0], 21.0, "the cut list counts the tenon");
        assert_eq!(doc.joints_of(stile)[0].0.kind, JointKind::MortiseAndTenon);
    }

    #[test]
    fn dowels_drill_both_parts() {
        let mut doc = Document::default();
        let (stile, rail) = stile_and_rail(&mut doc);
        let fit = doc.joint_fit(rail, stile).unwrap();
        assert_eq!(fit.dowels.diameter, 0.5);
        doc.dowels(rail, stile, Dowels { count: 2, diameter: 0.375, depth: 1.0, fit: 0.0 }).unwrap();
        assert!(closed(&doc, rail) && closed(&doc, stile));
        assert_eq!(doc.part_size(rail).unwrap()[0], 20.0, "the rail keeps its length");
        // Each hole: 24 walls and a bottom.
        assert_eq!(model(&doc, rail).faces().count(), 6 + 2 * 25);
        assert_eq!(model(&doc, stile).faces().count(), 6 + 2 * 25);
    }

    #[test]
    fn a_butted_corner_gets_a_box_joint() {
        let mut doc = Document::default();
        // A drawer front along X, 6" tall, thickness along -Y (X x Z = -Y): y in [-3/4, 0].
        // A side runs back along -Y from behind it... it butts the front's back face at y = -3/4,
        // flush with the front's end at x = 0.
        let front = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Z, [16.0, 6.0, 0.75]);
        // (-Y) x (-Z) = X: the side spans x 0..3/4, flush with the front's end.
        let side = board(&mut doc, DVec3::new(0.0, -0.75, 6.0), -DVec3::Y, -DVec3::Z, [14.0, 6.0, 0.75]);
        let fit = doc.joint_fit(side, front).unwrap();
        assert!(fit.corner && fit.butt == Some((side, front)), "{fit:?}");
        doc.box_joint(side, front, 0.75).unwrap();
        assert!(closed(&doc, side) && closed(&doc, front));
        assert_eq!(doc.part_size(side).unwrap()[0], 14.75, "the side grew through the front");
        assert_eq!(doc.joints_of(front)[0].0.detail, "9 fingers, ~ 11/16\" wide");
    }
}

#[cfg(test)]
mod components {
    use glam::{DAffine3, DVec3};

    use super::*;
    use crate::board::Board;
    use crate::{DefinitionKind, Entity};

    fn component(doc: &mut Document, board: Board) -> InstanceId {
        let id = doc.add_board(&board, None).unwrap();
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(id)]);
        doc.group_selection(DefinitionKind::Component).unwrap()
    }

    /// Copies of `part` turned `degrees` about the vertical through `center` and moved to `to`.
    fn place(doc: &mut Document, part: InstanceId, center: DVec3, spots: &[(DVec3, f64)]) -> Vec<InstanceId> {
        let transforms: Vec<DAffine3> = spots
            .iter()
            .map(|&(to, degrees)| DAffine3::from_translation(to) * DAffine3::from_rotation_z(degrees.to_radians()) * DAffine3::from_translation(-center))
            .collect();
        doc.transform_entities(&[Entity::Instance(part)], &transforms, true)
            .unwrap()
            .into_iter()
            .map(|e| if let Entity::Instance(i) = e { i } else { panic!("an instance") })
            .collect()
    }

    fn faces(doc: &Document, part: InstanceId) -> usize {
        let def = doc.container().instance(part).unwrap().definition;
        doc.scene().definition(def).unwrap().container.model.faces().count()
    }

    fn closed(doc: &Document, part: InstanceId) -> bool {
        let def = doc.container().instance(part).unwrap().definition;
        let model = &doc.scene().definition(def).unwrap().container.model;
        model.edges().all(|(id, _)| model.edge_faces(id).len() == 2)
    }

    #[test]
    fn a_table_with_one_leg_component_turned_to_each_corner_gets_two_mortises_per_leg() {
        let mut doc = Document::default();
        // A leg at the front left corner, its inside faces toward +X and +Y.
        let fl = component(
            &mut doc,
            Board { origin: DVec3::new(1.0, 1.0, 0.0), length_dir: DVec3::Z, width_dir: DVec3::X, length: 29.25, width: 1.75, thickness: 1.75 },
        );
        let c = DVec3::new(1.875, 1.875, 0.0);
        let legs = place(
            &mut doc,
            fl,
            c,
            &[(DVec3::new(34.125, 1.875, 0.0), 90.0), (DVec3::new(34.125, 18.125, 0.0), 180.0), (DVec3::new(1.875, 18.125, 0.0), 270.0)],
        );
        let (fr, br, bl) = (legs[0], legs[1], legs[2]);
        // Front apron and its copy at the back (turned about the table's center); side aprons too.
        let front = component(
            &mut doc,
            Board { origin: DVec3::new(2.75, 1.25, 29.25), length_dir: DVec3::X, width_dir: -DVec3::Z, length: 30.5, width: 4.0, thickness: 0.75 },
        );
        let middle = DVec3::new(18.0, 10.0, 0.0);
        let back = place(&mut doc, front, middle, &[(middle, 180.0)])[0];
        let left = component(
            &mut doc,
            Board { origin: DVec3::new(2.0, 2.75, 29.25), length_dir: DVec3::Y, width_dir: -DVec3::Z, length: 14.5, width: 4.0, thickness: 0.75 },
        );
        let right = place(&mut doc, left, middle, &[(middle, 180.0)])[0];

        let tenon = Tenon { length: 0.75, thickness: 0.25, shoulder: 0.25, haunch: 0.0, fit: 0.0 };
        for (apron, leg) in [(front, fl), (front, fr), (back, br), (back, bl), (left, fl), (left, bl), (right, fr), (right, br)] {
            doc.mortise_and_tenon(apron, leg, tenon).unwrap();
        }
        // One leg design: six sides plus two mortises (four walls and a floor each).
        assert_eq!(faces(&doc, fl), 6 + 2 * 5, "two mortises, not eight");
        assert!(legs.iter().chain([&fl]).all(|&l| faces(&doc, l) == faces(&doc, fl)), "all four legs are the same component");
        // Each apron design: a tenon at each end (four sides and an end each), the rest unchanged.
        assert_eq!(faces(&doc, front), 6 + 2 * 5);
        assert_eq!(faces(&doc, left), 6 + 2 * 5);
        assert!([fl, front, left].iter().all(|&p| closed(&doc, p)));
        assert_eq!(doc.part_size(front).unwrap()[0], 32.0, "30 1/2\" between the legs plus two 3/4\" tenons");
        assert_eq!(doc.scene().joints.len(), 8, "every joint is listed");
        // The back apron and a back leg (copies) read as already joined, not as a cut to make.
        let fit = doc.joint_fit(back, br).unwrap();
        assert_eq!(fit.joined.first().map(|j| j.0), Some(JointKind::MortiseAndTenon));
        assert_eq!(crate::cutlist::cut_list(doc.scene()).materials[0].parts.iter().map(|p| p.count).sum::<usize>(), 8);
    }

    #[test]
    fn a_drawer_of_copies_joined_at_one_corner_can_still_be_joined_at_the_next() {
        let mut doc = Document::default();
        // A front, and a side butting its back at its left end; each copied, turned about the
        // drawer's middle, for the back and the right side.
        let front = component(&mut doc, Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Z, length: 16.0, width: 6.0, thickness: 0.75 });
        let left = component(
            &mut doc,
            Board { origin: DVec3::new(0.0, -0.75, 6.0), length_dir: -DVec3::Y, width_dir: -DVec3::Z, length: 14.0, width: 6.0, thickness: 0.5 },
        );
        let middle = DVec3::new(8.0, -7.75, 0.0);
        let back = place(&mut doc, front, middle, &[(middle, 180.0)])[0];
        let right = place(&mut doc, left, middle, &[(middle, 180.0)])[0];
        doc.dovetails(left, front, Dovetails::new(2, false)).unwrap();
        // The copies were joined at the opposite corner, back right; front right isn't yet.
        assert_eq!(doc.joints_here(left, front).len(), 1);
        assert_eq!(doc.joints_here(right, back).len(), 1, "the copies, turned, are joined there");
        assert!(doc.joints_here(right, front).is_empty(), "front right only butts");
        assert!(doc.joints_here(left, back).is_empty());
        doc.dovetails(right, front, Dovetails::new(2, false)).unwrap();
        for (side, end) in [(left, front), (right, front), (right, back), (left, back)] {
            assert!(!doc.joints_here(side, end).is_empty(), "all four corners joined");
        }
        assert!(closed(&doc, left) && closed(&doc, front));
        // Entity Info lists the front's two cuts once each, by the end they're at.
        let rows = doc.joint_rows(front);
        let mut at: Vec<Option<String>> = rows.iter().map(|r| r.at.clone()).collect();
        at.sort();
        assert_eq!(at, [Some("left".to_owned()), Some("right".to_owned())], "{rows:?}");
        assert!(doc.joint_list(front).len() >= rows.len());
    }
}

/// Slots cut into both parts across a butt joint, for a biscuit or a loose tenon each.
#[derive(Clone, Debug, PartialEq)]
pub struct Slots {
    pub kind: JointKind,
    /// What goes in each slot, for the shopping list: `#20 biscuit`.
    pub piece: String,
    pub count: u32,
    /// Along the joint.
    pub length: f64,
    /// Across the part's thickness.
    pub thickness: f64,
    /// Into each part, before the stock makes the one in the face shallower.
    pub depth: f64,
    /// How much roomier each slot is than its piece (thicker, longer, deeper); 0 for a tight fit.
    pub fit: f64,
    /// Into the face, when the machine's depth is chosen rather than worked out from the stock.
    pub face: Option<f64>,
    /// Into the butting part's end, likewise. A loose tenon's two together have to hold it.
    pub end: Option<f64>,
    /// The first slot's center, measured along the joint from where the parts start to overlap,
    /// and center to center after that. Spread evenly across the joint when they aren't given.
    pub offset: Option<f64>,
    pub spacing: Option<f64>,
    /// A center for each slot, measured the same way, when they don't fall at a spacing at all.
    /// It says how many there are, so `count` follows it.
    pub centers: Vec<f64>,
    /// The depths the machine cutting this can be set to. Given them, the two mortises are a
    /// pair from this list rather than whatever the stock works out to, so the joint can be cut
    /// without doing arithmetic at the machine.
    pub stops: Vec<f64>,
}

/// Biscuit sizes: the name and its slot (length, thickness, depth into each part).
pub const BISCUITS: [(&str, f64, f64, f64); 3] = [("#0", 2.125, 0.15625, 0.3125), ("#10", 2.375, 0.15625, 0.375), ("#20", 2.625, 0.15625, 0.5)];

/// Domino-style loose tenons: thickness x width x length in millimeters.
pub const LOOSE_TENONS: [(u32, u32, u32); 4] = [(5, 19, 30), (6, 20, 40), (8, 22, 40), (10, 24, 50)];

const MM: f64 = 1.0 / 25.4;

impl Slots {
    /// The depths and spacing left to WoodSketch: what every size starts as, and all a joint
    /// needs unless the machine cutting it has something to say about it.
    fn anywhere() -> Self {
        Slots {
            kind: JointKind::Biscuits,
            piece: String::new(),
            count: 0,
            length: 0.0,
            thickness: 0.0,
            depth: 0.0,
            fit: 0.0,
            face: None,
            end: None,
            offset: None,
            spacing: None,
            centers: Vec::new(),
            stops: Vec::new(),
        }
    }

    /// How deep these go into the face and into the butting part's end in stock `thick`, when
    /// nobody has said otherwise: two thirds of the way into the face, the rest of a loose
    /// tenon's length in the end, and whole millimeters where the stock is what limits it (2/3
    /// of 3/4" is 12.7mm, which no joiner has a stop for). What the Joinery panel offers.
    pub fn depths_in(&self, thick: f64) -> (f64, f64) {
        let loose = self.kind == JointKind::LooseTenons;
        let room = self.depth.min(thick * 2.0 / 3.0);
        let face = if loose && room < self.depth { (room / MM).floor() * MM } else { room };
        (face, if loose { 2.0 * self.depth - face } else { self.depth })
    }

    /// The sizes a slot joint is recorded with, in the order the Joinery panel's Change and
    /// `recipe_of` read them back: the size, the count, the fit, the two depths, the setting-out,
    /// and then a center each (`count` of them).
    pub fn recorded(&self, size: usize) -> Vec<f64> {
        let mut sizes = vec![
            size as f64,
            f64::from(self.count),
            self.fit,
            self.face.unwrap_or(0.0),
            self.end.unwrap_or(0.0),
            self.offset.unwrap_or(0.0),
            self.spacing.unwrap_or(0.0),
        ];
        sizes.extend(self.centers.iter().copied());
        sizes
    }

    /// The pair of `stops` to cut a `long` tenon with, the face mortise no deeper than `room`:
    /// the deepest face stop that fits, with a stop in the end that takes the rest of the tenon.
    /// `None` when no two of them hold it.
    fn pair_from(stops: &[f64], long: f64, room: f64) -> Option<(f64, f64)> {
        let mut fits: Vec<f64> = stops.iter().copied().filter(|d| *d > EPS && *d <= room + EPS).collect();
        fits.sort_by(f64::total_cmp);
        fits.into_iter().rev().find_map(|face| {
            let end = stops.iter().copied().filter(|end| face + end + EPS >= long).min_by(f64::total_cmp)?;
            Some((face, end))
        })
    }

    /// Biscuits of a size (`BISCUITS` index) across a joint `wide` along, about one per 6".
    pub fn biscuits(size: usize, wide: f64) -> Self {
        let (name, length, thickness, depth) = BISCUITS[size.min(BISCUITS.len() - 1)];
        let count = ((wide / 6.0).round() as u32).max(1);
        Slots { kind: JointKind::Biscuits, piece: format!("{name} biscuit"), count, length, thickness, depth, fit: 0.0, ..Slots::anywhere() }
    }

    /// Loose tenons of a size (`LOOSE_TENONS` index) across a joint `wide` along.
    pub fn loose_tenons(size: usize, wide: f64) -> Self {
        let (t, w, l) = LOOSE_TENONS[size.min(LOOSE_TENONS.len() - 1)];
        let count = ((wide / 6.0).round() as u32).max(1);
        Slots {
            kind: JointKind::LooseTenons,
            piece: format!("{t} x {w} x {l} mm loose tenon"),
            count,
            length: f64::from(w) * MM,
            thickness: f64::from(t) * MM,
            depth: f64::from(l) * MM / 2.0,
            fit: 0.0,
            ..Slots::anywhere()
        }
    }

    /// The biscuit size (`BISCUITS` index) for stock `thick` thick and a joint `wide` wide.
    pub fn suggested_biscuit(thick: f64, wide: f64) -> usize {
        if wide >= 3.0 && thick >= 0.625 {
            2
        } else if wide >= 2.5 {
            1
        } else {
            0
        }
    }

    /// The loose tenon size (`LOOSE_TENONS` index) for stock `thick` thick.
    pub fn suggested_loose_tenon(thick: f64) -> usize {
        if thick >= 1.25 {
            3
        } else if thick >= 0.875 {
            2
        } else if thick >= 0.625 {
            1
        } else {
            0
        }
    }
}

/// A slot's depth in the words the machine cutting it is set in: millimeters for a loose tenon,
/// whose sizes are metric, and the drawing's own units for anything else. A metric mortise shown
/// as `~ 1/2"` reads like a guess, and a report arrived asking what the depths really were (#16).
pub fn say_depth(kind: JointKind, depth: f64) -> String {
    if kind == JointKind::LooseTenons { format!("{}mm", (depth / MM).round()) } else { format_length(depth) }
}

/// The contact rectangle of `butt` pushed `depth` back into the butting part.
fn extrude_back(butt: Butt, depth: f64) -> Box3 {
    let (mut lo, mut hi) = butt.contact;
    if butt.side > 0.0 {
        lo[butt.k] = hi[butt.k] - depth;
    } else {
        hi[butt.k] = lo[butt.k] + depth;
    }
    (lo, hi)
}

impl Document {
    /// Biscuits or loose tenons across a butt joint: matching slots in `part`'s end and
    /// `into`'s face, spread evenly across the part's width.
    pub fn slots(&mut self, part: InstanceId, into: InstanceId, slots: &Slots) -> Result<(), JoineryError> {
        let sized = slots.length > EPS || slots.kind == JointKind::Splines;
        // A center each says how many there are; otherwise `count` does.
        let count = if slots.centers.is_empty() { slots.count } else { slots.centers.len() as u32 };
        if count == 0 || !sized || slots.thickness <= EPS || slots.depth <= EPS || slots.fit < 0.0 {
            return Err(JoineryError::Size("The slots need a count and a size."));
        }
        self.joint_edit(|scene, path| {
            let p = Parts { scene, path };
            let Some(butt) = p.butt(part, into)? else {
                return repeat(scene, path, part, into, |k| k == slots.kind).map(|_| ());
            };
            let (thin, wide) = across(butt);
            let size = butt.contact.1 - butt.contact.0;
            let o = p.part_box(into, into)?;
            let r = p.part_box(part, into)?;
            if slots.thickness >= size[thin] - 0.125 {
                return Err(JoineryError::Size("The part is too thin for that size: pick a smaller one."));
            }
            // Into a face, at most 2/3 of the way through; a loose tenon's other end takes up the rest
            // of its length in the butting part's end (a biscuit goes in equally either way).
            let loose = slots.kind == JointKind::LooseTenons;
            let into_thick = o.1[butt.k] - o.0[butt.k];
            let (worked_out_face, worked_out_end) = slots.depths_in(into_thick);
            let room = slots.depth.min(into_thick * 2.0 / 3.0);
            // The machine's own stops, when it has them: a pair of them that holds the tenon.
            let settable = if slots.stops.is_empty() || slots.face.is_some() && slots.end.is_some() {
                None
            } else {
                match Slots::pair_from(&slots.stops, 2.0 * slots.depth, room) {
                    Some(pair) => Some(pair),
                    None => return Err(JoineryError::Size("No two of those depth stops hold the tenon in this stock: use a shorter tenon.")),
                }
            };
            let face_depth = slots.face.or(settable.map(|(face, _)| face)).unwrap_or(worked_out_face);
            let end_depth = slots.end.or(settable.map(|(_, end)| end)).unwrap_or(worked_out_end);
            if end_depth + slots.fit.max(0.0) / 2.0 >= r.1[butt.k] - r.0[butt.k] - EPS || face_depth + slots.fit.max(0.0) / 2.0 >= into_thick - EPS {
                return Err(JoineryError::Size("The slots would go right through a part."));
            }
            if face_depth <= EPS || end_depth <= EPS {
                return Err(JoineryError::Size("A slot needs a depth in each part."));
            }
            if loose && face_depth + end_depth + EPS < 2.0 * slots.depth {
                return Err(JoineryError::Size("The two mortises are shallower than the tenon, so the joint wouldn't close."));
            }
            // A spline runs the whole joint; the others are spaced across it.
            let spline = slots.kind == JointKind::Splines;
            let length = if spline { size[wide] } else { slots.length };
            let spacing = slots.spacing.unwrap_or(size[wide] / f64::from(count));
            if !spline && spacing < length + 0.25 {
                return Err(JoineryError::Size("Too many for the width: use fewer, or a smaller size."));
            }
            // Laid out from the reference edge when the setting-out is given: a center each, or
            // the first at `offset` with the rest a `spacing` apart. Each still has to fall on
            // the joint, or it would be cut into thin air.
            let placed: Vec<f64> = if !slots.centers.is_empty() {
                slots.centers.clone()
            } else if let Some(offset) = slots.offset {
                (0..count).map(|i| offset + spacing * f64::from(i)).collect()
            } else {
                Vec::new()
            };
            if placed.iter().any(|at| at - length / 2.0 < -EPS || at + length / 2.0 > size[wide] + EPS) {
                return Err(JoineryError::Size("A slot would fall off the end of the joint: move it, or close up the spacing."));
            }
            let to_part = p.relative(into, part)?;
            let mid = (butt.contact.0[thin] + butt.contact.1[thin]) / 2.0;
            for i in 0..count {
                let along = placed.get(i as usize).copied().unwrap_or_else(|| spacing * (f64::from(i) + 0.5));
                let center = butt.contact.0[wide] + along;
                // Each slot bigger than its piece by the fit allowance: thicker, longer (a spline's
                // runs the whole joint already), and half of it deeper each side.
                let fit = slots.fit;
                let (thick, long) = (slots.thickness + fit, if spline { length } else { length + fit });
                let narrow = |(mut lo, mut hi): Box3| {
                    lo[thin] = mid - thick / 2.0;
                    hi[thin] = mid + thick / 2.0;
                    lo[wide] = center - long / 2.0;
                    hi[wide] = center + long / 2.0;
                    (lo, hi)
                };
                cut_box_in(scene, path, into, narrow(extrude(butt, face_depth + fit / 2.0)))?;
                cut_box_in(scene, path, part, transform_box(&to_part, narrow(extrude_back(butt, end_depth + fit / 2.0))))?;
            }
            let deep = |d: f64| say_depth(slots.kind, d);
            let detail = if (face_depth - end_depth).abs() < 1e-9 {
                format!("{} x {}, {} deep each side", count, slots.piece, deep(face_depth))
            } else {
                format!("{} x {}, {} deep in the face, {} in the end", count, slots.piece, deep(face_depth), deep(end_depth))
            };
            let detail = if slots.fit > EPS { format!("{detail}, slots {} roomier", format_length(slots.fit)) } else { detail };
            let name = if spline {
                format!("{} x {} x {} spline", format_length(slots.thickness), format_length(face_depth + end_depth), format_length(length))
            } else {
                slots.piece.clone()
            };
            let hardware = Hardware { name, count };
            record_with(scene, path, slots.kind, part, into, detail, Some(hardware))
        })
    }

    /// Pocket screws across a butt joint, driven from the hidden face of `part` into `into`: the
    /// holes drilled in `part` (a stepped bore at 15°), and the screws on the shopping list.
    pub fn pocket_screws(&mut self, part: InstanceId, into: InstanceId, count: u32, screw: f64) -> Result<(), JoineryError> {
        let before = self.scene().joints.len();
        self.pocket_screws_made(part, into, count, screw)?;
        self.note_sizes_if_new(before, vec![f64::from(count), screw]);
        Ok(())
    }

    fn pocket_screws_made(&mut self, part: InstanceId, into: InstanceId, count: u32, screw: f64) -> Result<(), JoineryError> {
        if count == 0 || screw <= EPS {
            return Err(JoineryError::Size("Pocket screws need a count and a length."));
        }
        self.joint_edit(|scene, path| {
            let p = Parts { scene, path };
            let Some(butt) = p.butt(part, into)? else {
                return repeat(scene, path, part, into, |k| k == JointKind::PocketScrews).map(|_| ());
            };
            // The pockets go on the part's face that's hidden: the one facing down, or else back.
            let (thin, wide) = across(butt);
            let world = scene.transform(path) * scene.container(path).and_then(|c| c.instance(into)).ok_or(JoineryError::NotParts)?.transform;
            let facing = |sign: f64| world.transform_vector3(DVec3::AXES[thin] * sign);
            let hidden = |d: DVec3| if d.z.abs() > 0.5 { -d.z } else { d.y };
            let sign = if hidden(facing(1.0)) >= hidden(facing(-1.0)) { 1.0 } else { -1.0 };
            let r = p.part_box(part, into)?;
            let thick = butt.contact.1[thin] - butt.contact.0[thin];
            let long = r.1[butt.k] - r.0[butt.k];
            let to_part = p.relative(into, part)?;
            // Each hole: drilled at 15° from the hidden face, coming out of the end at the middle
            // of the thickness. A 3/8" pocket, stepping down to a pilot for the last stretch.
            let (sin, cos) = POCKET_ANGLE.to_radians().sin_cos();
            let to_face = thick / 2.0 / sin;
            let step = (screw * 0.45).min(to_face * 0.8);
            if long > to_face * cos + 0.5 {
                let spacing = (butt.contact.1[wide] - butt.contact.0[wide]) / f64::from(count);
                let c = butt.contact.0[butt.k];
                let mid_thin = (butt.contact.0[thin] + butt.contact.1[thin]) / 2.0;
                let along = DVec3::AXES[butt.k] * -butt.side * cos + DVec3::AXES[thin] * sign * sin;
                for i in 0..count {
                    let mid = butt.contact.0[wide] + spacing * (f64::from(i) + 0.5);
                    let mut exit = DVec3::ZERO;
                    exit[butt.k] = c;
                    exit[thin] = mid_thin;
                    exit[wide] = mid;
                    let rods = [
                        Rod { from: exit - along * 0.1, to: exit + along * step, radius: POCKET_PILOT / 2.0, sides: 16 },
                        Rod { from: exit + along * step, to: exit + along * (to_face + 1.0), radius: POCKET_BORE / 2.0, sides: 16 },
                    ];
                    // Roughly where: from the end to the far tip of the slot in the hidden face, half the
                    // thickness deep.
                    let (mut lo, mut hi) = butt.contact;
                    let (k0, k1) = (c, c - butt.side * (to_face * cos + POCKET_BORE / sin));
                    lo[butt.k] = k0.min(k1);
                    hi[butt.k] = k0.max(k1);
                    lo[wide] = mid - POCKET_BORE / 2.0;
                    hi[wide] = mid + POCKET_BORE / 2.0;
                    if sign > 0.0 {
                        lo[thin] = hi[thin] - thick / 2.0;
                    } else {
                        hi[thin] = lo[thin] + thick / 2.0;
                    }
                    bore_in(scene, path, part, &to_part, &rods, (lo, hi), DVec3::AXES[thin] * sign)?;
                }
            }
            let detail = format!("{count} pocket holes in the hidden face, {} screws", format_length(screw));
            let hardware = Hardware { name: format!("{} pocket screw", format_length(screw)), count };
            record_with(scene, path, JointKind::PocketScrews, part, into, detail, Some(hardware))
        })
    }
}

/// Pocket holes: drilled this many degrees from the face, a bore this wide (3/8") stepping down
/// to a pilot this wide (9/64").
pub const POCKET_ANGLE: f64 = 15.0;
pub const POCKET_BORE: f64 = 0.375;
pub const POCKET_PILOT: f64 = 9.0 / 64.0;

/// The pocket screw length for stock `thick` thick: 1" for 1/2", 1 1/4" for 3/4", 1 1/2" for
/// 1", 2 1/2" for 1 1/2".
pub fn pocket_screw_for(thick: f64) -> f64 {
    if thick >= 1.375 {
        2.5
    } else if thick >= 1.0 {
        1.5
    } else if thick >= 0.625 {
        1.25
    } else {
        1.0
    }
}

#[cfg(test)]
mod more_joints {
    use glam::DVec3;

    use super::*;
    use crate::board::Board;

    fn board(doc: &mut Document, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [l, w, t]: [f64; 3]) -> InstanceId {
        doc.add_board(&Board { origin, length_dir, width_dir, length: l, width: w, thickness: t }, None).unwrap()
    }

    fn model(doc: &Document, part: InstanceId) -> &Model {
        let def = doc.container().instance(part).unwrap().definition;
        &doc.scene().definition(def).unwrap().container.model
    }

    fn closed(doc: &Document, part: InstanceId) -> bool {
        let m = model(doc, part);
        m.edges().all(|(id, _)| m.edge_faces(id).len() == 2)
    }

    /// A side standing up and a shelf butting it (as in the joinery tests).
    fn side_and_shelf(doc: &mut Document) -> (InstanceId, InstanceId) {
        let side = board(doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        (side, shelf)
    }

    #[test]
    fn biscuits_cut_matching_slots_and_count_for_the_shopping_list() {
        let mut doc = Document::default();
        let (side, shelf) = side_and_shelf(&mut doc);
        let slots = Slots::biscuits(Slots::suggested_biscuit(0.75, 11.25), 11.25);
        assert_eq!((slots.piece.as_str(), slots.count), ("#20 biscuit", 2));
        doc.slots(shelf, side, &slots).unwrap();
        assert!(closed(&doc, side) && closed(&doc, shelf));
        // Each slot: four walls and a floor.
        assert_eq!(model(&doc, side).faces().count(), 6 + 2 * 5);
        assert_eq!(model(&doc, shelf).faces().count(), 6 + 2 * 5);
        assert_eq!(doc.part_size(shelf).unwrap()[0], 20.0, "the shelf keeps its length");
        let joint = &doc.joints_of(side)[0].0;
        assert_eq!(joint.hardware, Some(Hardware { name: "#20 biscuit".into(), count: 2 }));
    }

    #[test]
    fn which_part_butts_which_is_not_up_for_grabs() {
        // The asymmetry that decides who gets the tenon and who gets the mortise. A rail's end
        // lands on a stile's face, so the rail butts the stile -- and a stile never butts the rail
        // it carries, whichever way round the pair is asked about (#17).
        let mut doc = Document::default();
        let stile = board(&mut doc, DVec3::new(40.0, 0.0, 0.0), DVec3::Z, DVec3::X, [30.0, 3.0, 1.5]);
        let rail = board(&mut doc, DVec3::new(43.0, 0.0, 12.5), DVec3::X, -DVec3::Z, [20.0, 2.5, 1.5]);
        assert_eq!(doc.joint_fit(rail, stile).expect("they meet").butt, Some((rail, stile)));
        assert_eq!(doc.joint_fit(stile, rail).expect("they meet").butt, Some((rail, stile)), "asked the other way round");
    }

    #[test]
    fn an_edge_may_run_past_what_it_meets_by_that_parts_thickness() {
        // A door panel grooved into its stiles grows 1/4" past each rail's end, so its edge is
        // wider than the rail it is also grooved into. That still meets the rail (#17). Running
        // further past than the rail is thick is two parts crossing, and no joint at all.
        let rail_and_panel = |panel_x: f64, wide: f64| {
            let mut doc = Document::default();
            // Its thickness runs along X cross Z, which is -Y, so it starts a thickness along to
            // sit in y 0..3/4 with the panel inside it, as a door's rails do.
            let rail = board(&mut doc, DVec3::new(2.25, 0.75, 0.0), DVec3::X, DVec3::Z, [11.5, 2.25, 0.75]);
            let panel = board(&mut doc, DVec3::new(panel_x, 0.25, 2.25), DVec3::Z, DVec3::X, [19.75, wide, 0.25]);
            (doc.joint_fit(panel, rail).expect("boxes").butt, panel, rail)
        };
        // Flush with the rail's ends, and 1/4" past each of them: both meet it.
        let (butt, panel, rail) = rail_and_panel(2.25, 11.5);
        assert_eq!(butt, Some((panel, rail)), "flush");
        let (butt, panel, rail) = rail_and_panel(2.0, 12.0);
        assert_eq!(butt, Some((panel, rail)), "into the stiles' grooves either side");
        // 3/4" past each end is the rail's whole thickness, which is as far as a groove reaches.
        let (butt, panel, rail) = rail_and_panel(1.5, 13.0);
        assert_eq!(butt, Some((panel, rail)), "as far as the rule allows");
        // Past that, the panel is no longer the part butting in: a rail against the middle of a
        // big board is the rail meeting the board, which is the other joint and the other
        // mortise. The direction is what the slack protects.
        let (butt, panel, rail) = rail_and_panel(-10.0, 34.0);
        assert_eq!(butt, Some((rail, panel)), "the rail meets the board, not the board the rail");
    }

    #[test]
    fn the_depths_it_would_cut_are_whole_millimeters_where_the_stock_decides_them() {
        let said = |thick: f64| {
            let (face, end) = Slots::loose_tenons(1, 11.25).depths_in(thick);
            ((face / MM).round(), (end / MM).round())
        };
        // A 6 x 40 tenon: two thirds into the face, the rest of it in the end, rounded down to a
        // whole millimeter where the stock is what limits it. 2/3 of 3/4" is 12.7mm, and no joiner
        // has a stop for that (#16).
        assert_eq!(said(0.75), (12.0, 28.0), "3/4\" stock");
        // Thick enough to take half the tenon either side, so nothing is rounded at all.
        assert_eq!(said(1.5), (20.0, 20.0), "1 1/2\" stock");
        // And the thickness that lands on nothing a DF 500 has, which is why `stops` exists.
        assert_eq!(said(1.0), (16.0, 24.0), "1\" stock: neither is a setting");
        // A biscuit is an imperial piece and goes in the same depth either way.
        let (face, end) = Slots::biscuits(2, 11.25).depths_in(0.75);
        assert_eq!((face, end), (0.5, 0.5), "a #20 biscuit");
    }

    #[test]
    fn a_joiners_own_stops_make_a_pair_that_holds_the_tenon() {
        let df500: Vec<f64> = [12.0, 15.0, 20.0, 25.0, 28.0].iter().map(|mm| mm * MM).collect();
        let pair = |thick: f64| {
            let slots = Slots::loose_tenons(1, 11.25);
            let room = slots.depth.min(thick * 2.0 / 3.0);
            Slots::pair_from(&df500, 2.0 * slots.depth, room).map(|(face, end)| ((face / MM).round(), (end / MM).round()))
        };
        // The deepest stop the stock allows, and the stop that takes the rest of the tenon.
        assert_eq!(pair(0.75), Some((12.0, 28.0)), "3/4\" stock");
        assert_eq!(pair(1.0), Some((15.0, 25.0)), "1\" stock, where its own rule gives 16 and 24");
        assert_eq!(pair(2.0), Some((20.0, 20.0)), "thick enough for half each side");
        // Stops too shallow to hold a 40 mm tenon between any two of them.
        let small: Vec<f64> = [6.0, 8.0].iter().map(|mm| mm * MM).collect();
        assert_eq!(Slots::pair_from(&small, 40.0 * MM, 0.5), None);
    }

    #[test]
    fn a_depth_is_said_in_whatever_the_machine_is_set_in() {
        // A loose tenon is metric, and "~ 1/2"" for a 12mm mortise reads like a guess (#16).
        assert_eq!(say_depth(JointKind::LooseTenons, 12.0 * MM), "12mm");
        assert_eq!(say_depth(JointKind::LooseTenons, 28.0 * MM), "28mm");
        // Anything else in the drawing's own units, where the number is exact.
        assert_eq!(say_depth(JointKind::Biscuits, 0.5), format_length(0.5));
    }

    #[test]
    fn loose_tenons_cut_mortises_in_both_parts() {
        let mut doc = Document::default();
        let (side, shelf) = side_and_shelf(&mut doc);
        let slots = Slots::loose_tenons(Slots::suggested_loose_tenon(0.75), 11.25);
        assert_eq!(slots.piece, "6 x 20 x 40 mm loose tenon");
        doc.slots(shelf, side, &slots).unwrap();
        assert!(closed(&doc, side) && closed(&doc, shelf));
        assert_eq!(doc.joints_of(shelf)[0].0.kind, JointKind::LooseTenons);
        // 3/4" stock takes 12 mm of the tenon, not the 12.7 mm that two thirds of it works out
        // to: no joiner has a stop for 12.7, and the rest of the 40 mm goes in the end (#16).
        let detail = doc.joints_of(shelf)[0].0.detail.clone();
        assert!(detail.contains("12mm deep in the face") && detail.contains("28mm in the end"), "{detail}");
    }

    #[test]
    fn a_loose_tenons_depths_and_spacing_can_be_set_by_hand() {
        // What a machine can actually be set to, rather than what the stock works out to: the
        // reporter's Domino wants whole stops, and his own setting-out off a reference edge (#16).
        let mut doc = Document::default();
        let (side, shelf) = side_and_shelf(&mut doc);
        let mut slots = Slots::loose_tenons(1, 11.25);
        slots.count = 3;
        slots.face = Some(15.0 * MM);
        slots.end = Some(25.0 * MM);
        slots.offset = Some(2.0);
        slots.spacing = Some(3.5);
        doc.slots(shelf, side, &slots).unwrap();
        assert!(closed(&doc, side) && closed(&doc, shelf));
        let detail = doc.joints_of(shelf)[0].0.detail.clone();
        assert!(detail.contains("15mm deep in the face") && detail.contains("25mm in the end"), "{detail}");
        // Two mortises that together don't hold the tenon would leave the joint open.
        let mut shallow = slots.clone();
        shallow.face = Some(10.0 * MM);
        shallow.end = Some(10.0 * MM);
        let (mut doc, _) = (Document::default(), ());
        let (side, shelf) = side_and_shelf(&mut doc);
        assert!(matches!(doc.slots(shelf, side, &shallow), Err(JoineryError::Size(_))), "the tenon wouldn't close");
        // Nor can a slot hang off the end of the joint.
        let mut off = slots.clone();
        off.offset = Some(10.0);
        assert!(matches!(doc.slots(shelf, side, &off), Err(JoineryError::Size(_))), "a slot off the end");
    }

    #[test]
    fn pocket_screws_drill_the_shelf_and_are_listed() {
        let mut doc = Document::default();
        let (side, shelf) = side_and_shelf(&mut doc);
        let plain = volume(model(&doc, shelf));
        doc.pocket_screws(shelf, side, 3, pocket_screw_for(0.75)).unwrap();
        assert_eq!(model(&doc, side).faces().count(), 6, "the side isn't drilled");
        let joint = &doc.joints_of(side)[0].0;
        assert_eq!(joint.hardware, Some(Hardware { name: "1 1/4\" pocket screw".into(), count: 3 }));
        // Three slots in the shelf's hidden face, three pilot holes out of its end.
        let m = model(&doc, shelf);
        assert!(closed(&doc, shelf), "still a closed solid");
        let mut holed: Vec<usize> = m.faces().map(|(_, f)| f.holes.len()).filter(|&n| n > 0).collect();
        holed.sort_unstable();
        assert_eq!(holed, [1, 1, 1, 3, 3], "each bore's flat bottom is a ring round its pilot: {holed:?}");
        let taken = plain - volume(m);
        assert!(taken > 3.0 * 0.05 && taken < 3.0 * 0.5, "{taken}");
        // Taken out again: a plain shelf.
        doc.remove_joint(0).unwrap();
        assert_eq!(model(&doc, shelf).faces().count(), 6);
        assert!((volume(model(&doc, shelf)) - plain).abs() < 1e-9);
    }

    fn volume(m: &Model) -> f64 {
        m.faces()
            .flat_map(|(_, f)| m.triangulate(f).into_iter().map(move |t| (t, f.normal)))
            .map(|([a, b, c], n)| {
                let v = a.dot(b.cross(c)) / 6.0;
                if (b - a).cross(c - a).dot(n) >= 0.0 { v } else { -v }
            })
            .sum::<f64>()
    }

    #[test]
    fn a_through_tenon_shows_on_the_far_side() {
        let mut doc = Document::default();
        // A stile 3" deep where the rail meets it: a 3" tenon goes right through.
        let stile = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::X, [30.0, 3.0, 1.5]);
        let rail = board(&mut doc, DVec3::new(3.0, 0.0, 12.5), DVec3::X, -DVec3::Z, [20.0, 2.5, 1.5]);
        let fit = doc.joint_fit(rail, stile).unwrap();
        assert_eq!(fit.depth, 3.0);
        doc.mortise_and_tenon(rail, stile, Tenon { length: fit.depth, thickness: 0.5, shoulder: 0.25, haunch: 0.0, fit: 0.0 }).unwrap();
        assert!(closed(&doc, rail) && closed(&doc, stile));
        assert_eq!(doc.part_size(rail).unwrap()[0], 23.0);
    }
}

#[cfg(test)]
mod removing {
    use glam::DVec3;

    use super::*;
    use crate::board::Board;

    fn board(doc: &mut Document, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [l, w, t]: [f64; 3]) -> InstanceId {
        doc.add_board(&Board { origin, length_dir, width_dir, length: l, width: w, thickness: t }, None).unwrap()
    }

    fn faces(doc: &Document, part: InstanceId) -> usize {
        let def = doc.container().instance(part).unwrap().definition;
        doc.scene().definition(def).unwrap().container.model.faces().count()
    }

    #[test]
    fn removing_a_joint_restores_both_parts_and_keeps_the_others() {
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let low = board(&mut doc, DVec3::new(0.0, 0.0, 4.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        let high = board(&mut doc, DVec3::new(0.0, 0.0, 20.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.let_in(low, side, 0.25).unwrap();
        doc.let_in(high, side, 0.25).unwrap();
        assert_eq!(faces(&doc, side), 14);
        let (index, joint, other) = doc.joint_list(low)[0].clone();
        assert_eq!((joint.kind, other.as_str()), (JointKind::Dado, "Group#1"));
        doc.remove_joint(index).unwrap();
        assert_eq!(faces(&doc, side), 10, "one dado left");
        assert_eq!(doc.part_size(low).unwrap()[0], 20.0, "the shelf is back to its length");
        assert_eq!(doc.part_size(high).unwrap()[0], 20.25, "the other shelf still reaches into its dado");
        assert_eq!(doc.scene().joints.len(), 1);
        doc.undo();
        assert_eq!(faces(&doc, side), 14, "one undo step");
    }

    #[test]
    fn a_part_changed_by_hand_where_the_joint_is_says_to_use_undo() {
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.let_in(shelf, side, 0.25).unwrap();
        // Deepen the dado by hand: its floor is the face square to X and narrowest across Z.
        doc.enter(side);
        let floor = {
            let m = doc.model();
            let height = |f: &crate::Face| {
                let zs: Vec<f64> = f.outer.iter().map(|v| m.vertex(*v).z).collect();
                zs.iter().copied().fold(f64::MIN, f64::max) - zs.iter().copied().fold(f64::MAX, f64::min)
            };
            m.faces().filter(|(_, f)| f.normal.x.abs() > 0.999).min_by(|a, b| height(a.1).total_cmp(&height(b.1))).map(|(id, _)| id).unwrap()
        };
        doc.push_pull(floor, 0.125, false).unwrap();
        doc.exit();
        assert!(matches!(doc.remove_joint(0), Err(JoineryError::Size(m)) if m.contains("Undo")));
    }

    #[test]
    fn a_joint_comes_out_of_a_part_changed_by_hand_elsewhere() {
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        let plain = faces(&doc, side);
        doc.let_in(shelf, side, 0.25).unwrap();
        // Lengthen the side by hand: pull its top end up 2" (its length runs along its own x).
        doc.enter(side);
        let top = doc.model().faces().find(|(_, f)| f.normal.x > 0.999).map(|(id, _)| id).unwrap();
        doc.push_pull(top, 2.0, false).unwrap();
        doc.exit();
        doc.remove_joint(0).unwrap();
        let def = doc.container().instance(side).unwrap().definition;
        let m = &doc.scene().definition(def).unwrap().container.model;
        let (lo, hi) = m.bounds().unwrap();
        assert!((hi.x - lo.x - 32.0).abs() < 1e-9, "the side keeps its new length");
        assert!((volume(m) - 32.0 * 11.25 * 0.75).abs() < 1e-6, "the dado is filled: {}", volume(m));
        assert!(closed(m) && faces(&doc, side) <= plain + 4, "{} faces", faces(&doc, side));
        assert_eq!(doc.part_size(shelf).unwrap()[0], 20.0, "the shelf is back to its length");
    }

    #[test]
    fn pocket_screws_come_out_cleanly() {
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.pocket_screws(shelf, side, 3, 1.25).unwrap();
        doc.remove_joint(0).unwrap();
        assert!(doc.scene().joints.is_empty());
    }
}

/// Dovetail sizes: how many tails, and whether the pins board hides them (half-blind, as on a
/// drawer front) or they show through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dovetails {
    pub tails: u32,
    pub half_blind: bool,
    /// Each pin's width where it shows (narrow, hand-cut: 1/8"; machine-cut look: as wide as the
    /// tails), and the half pins' at the edges; the tails share what's left.
    pub pin: f64,
    pub half_pin: f64,
}

/// Dovetail slope: 1 in 8, usual for hardwood.
const DOVETAIL_SLOPE: f64 = 1.0 / 8.0;
/// Pins are narrow where they show: 1/4" (half pins at the edges 3/8") unless set.
pub const DOVETAIL_PIN: f64 = 0.25;
pub const DOVETAIL_HALF_PIN: f64 = 0.375;

impl Dovetails {
    /// `tails` of them, with the usual pins.
    pub fn new(tails: u32, half_blind: bool) -> Self {
        Self { tails, half_blind, pin: DOVETAIL_PIN, half_pin: DOVETAIL_HALF_PIN }
    }

    /// Enough tails that each one comes out about 1 1/8" across, which is what a hand-cut
    /// drawer looks like.
    ///
    /// The first answer here was one tail per 2 1/2" of width, which gave tails almost exactly
    /// 2" wide at every size: a 6" drawer side got two of them. Big tails between thin pins is
    /// the look of a jig set up wrong, and the first thing anyone did was type a larger number.
    pub fn suggested(wide: f64) -> u32 {
        // A board holds two half pins, a pin between each pair of tails, and the tails:
        // wide = 2 * half_pin + (n - 1) * pin + n * TAIL. Solved for n, with the usual pins.
        const TAIL: f64 = 1.125;
        let n = (wide - 2.0 * DOVETAIL_HALF_PIN + DOVETAIL_PIN) / (DOVETAIL_PIN + TAIL);
        (n.round() as u32).max(1)
    }
}

impl Spline {
    /// A spline for stock `thick` thick: 1/4" thick (1/8" in thin stock), 3/8" into each part.
    pub fn for_stock(thick: f64) -> Slots {
        let t = if thick >= 0.6 { 0.25 } else { 0.125 };
        Slots {
            kind: JointKind::Splines,
            piece: format!("{} spline", format_length(t)),
            count: 1,
            length: 0.0,
            thickness: t,
            depth: 0.375,
            fit: 0.0,
            ..Slots::anywhere()
        }
    }
}

/// Splines: one slot along the whole joint, a thin strip glued into both parts.
pub struct Spline;

impl Document {
    /// Dovetails at a corner: `tails` (a drawer side) butts the inside of `pins` (the front) at
    /// its end. The tails board grows into the pins board (all the way through, or short of its
    /// face for half-blind) and both are cut: sockets in the pins board, waste between the tails.
    pub fn dovetails(&mut self, tails: InstanceId, pins: InstanceId, style: Dovetails) -> Result<(), JoineryError> {
        let before = self.scene().joints.len();
        self.dovetails_made(tails, pins, style)?;
        self.note_sizes_if_new(before, vec![f64::from(style.tails), f64::from(u8::from(style.half_blind)), style.pin, style.half_pin]);
        Ok(())
    }

    fn dovetails_made(&mut self, tails: InstanceId, pins: InstanceId, style: Dovetails) -> Result<(), JoineryError> {
        if style.tails == 0 {
            return Err(JoineryError::Size("Dovetails need at least one tail."));
        }
        if style.pin < 1.0 / 16.0 - EPS || style.half_pin < 1.0 / 16.0 - EPS {
            return Err(JoineryError::Size("Pins need to be at least 1/16\" wide."));
        }
        let (pin, half_pin) = (style.pin, style.half_pin);
        self.joint_edit(|scene, path| {
            let p = Parts { scene, path };
            let Some(butt) = p.butt(tails, pins)? else {
                return repeat(scene, path, tails, pins, |k| k == JointKind::Dovetails).map(|_| ());
            };
            if !p.flush_at_end(tails, pins, &butt)? {
                return Err(JoineryError::Size(
                    "Butt the tail board's end against the inside of the other board at its end (a drawer side against its front).",
                ));
            }
            let o = p.part_box(pins, pins)?;
            let k = butt.k;
            let (u, w) = across(butt);
            let pins_thick = o.1[k] - o.0[k];
            let lap = if style.half_blind { (pins_thick / 3.0).clamp(0.125, 0.25) } else { 0.0 };
            let depth = pins_thick - lap;
            // Which of the tail board's faces is flush with the pins board's end.
            let (u_end, out) = if (butt.contact.1[u] - o.1[u]).abs() < TOUCH {
                (butt.contact.1[u], 1.0)
            } else if (butt.contact.0[u] - o.0[u]).abs() < TOUCH {
                (butt.contact.0[u], -1.0)
            } else {
                return Err(JoineryError::NotCorner);
            };
            let tail_thick = butt.contact.1[u] - butt.contact.0[u];
            let (lo_w, hi_w) = (butt.contact.0[w], butt.contact.1[w]);
            let width = hi_w - lo_w;
            let n = style.tails;
            let off = depth * DOVETAIL_SLOPE;
            let tail = (width - 2.0 * half_pin - f64::from(n - 1) * pin) / f64::from(n);
            if tail < 2.0 * off + 0.25 {
                return Err(JoineryError::Size("Too many tails for the width: use fewer."));
            }
            let v_in = butt.contact.0[k];
            let v_out = v_in + butt.side * depth;
            let point = |wv: f64, vv: f64| {
                let mut p = DVec3::ZERO;
                p[k] = vv;
                p[w] = wv;
                p[u] = u_end;
                p
            };
            // Each tail at the board's end (wide) and at the baseline (narrower by the slope).
            let tails_at: Vec<(f64, f64)> = (0..n)
                .map(|i| {
                    let x0 = lo_w + half_pin + f64::from(i) * (tail + pin);
                    (x0, x0 + tail)
                })
                .collect();
            grow_into(scene, path, tails, pins, butt, extrude(butt, depth))?;
            let normal = DVec3::AXES[u] * out;
            // Sockets in the pins board, from its end, as deep as the tail board is thick.
            for &(x0, x1) in &tails_at {
                let socket = [point(x0 + off, v_in), point(x1 - off, v_in), point(x1, v_out), point(x0, v_out)];
                push_polygon_in(scene, path, pins, pins, &socket, normal, tail_thick)?;
            }
            // The waste between the tails (the pins' places), through the tail board.
            let mut waste = vec![[point(lo_w, v_in), point(tails_at[0].0 + off, v_in), point(tails_at[0].0, v_out), point(lo_w, v_out)]];
            for pair in tails_at.windows(2) {
                let (a, b) = (pair[0].1, pair[1].0);
                waste.push([point(a - off, v_in), point(b + off, v_in), point(b, v_out), point(a, v_out)]);
            }
            let last = tails_at[tails_at.len() - 1].1;
            waste.push([point(last - off, v_in), point(hi_w, v_in), point(hi_w, v_out), point(last, v_out)]);
            for polygon in &waste {
                push_polygon_in(scene, path, tails, pins, polygon, normal, tail_thick)?;
            }
            let spacing = if (pin - DOVETAIL_PIN).abs() > EPS || (half_pin - DOVETAIL_HALF_PIN).abs() > EPS {
                format!(", {} pins, {} half pins", format_length(pin), format_length(half_pin))
            } else {
                String::new()
            };
            let detail = format!("{n} tails, {}{spacing}", if style.half_blind { "half-blind" } else { "through" });
            record(scene, path, JointKind::Dovetails, tails, pins, detail)
        })
    }
}

#[cfg(test)]
mod dovetail_tests {
    use glam::DVec3;

    use super::*;
    use crate::board::Board;

    fn board(doc: &mut Document, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [l, w, t]: [f64; 3]) -> InstanceId {
        doc.add_board(&Board { origin, length_dir, width_dir, length: l, width: w, thickness: t }, None).unwrap()
    }

    fn closed(doc: &Document, part: InstanceId) -> bool {
        let def = doc.container().instance(part).unwrap().definition;
        let m = &doc.scene().definition(def).unwrap().container.model;
        m.edges().all(|(id, _)| m.edge_faces(id).len() == 2)
    }

    /// A drawer front along X (y in [-3/4, 0]) and a side butting its back at its left end.
    fn drawer_corner(doc: &mut Document) -> (InstanceId, InstanceId) {
        let front = board(doc, DVec3::ZERO, DVec3::X, DVec3::Z, [16.0, 6.0, 0.75]);
        let side = board(doc, DVec3::new(0.0, -0.75, 6.0), -DVec3::Y, -DVec3::Z, [14.0, 6.0, 0.5]);
        (front, side)
    }

    #[test]
    fn through_dovetails_cut_tails_and_pins() {
        let mut doc = Document::default();
        let (front, side) = drawer_corner(&mut doc);
        // A 6" drawer side: four tails 1 1/8" wide between 1/4" pins, rather than the two 2"
        // tails this used to offer.
        let wide = doc.part_size(side).unwrap()[1];
        let tails = Dovetails::suggested(wide);
        assert_eq!(tails, 4, "a {wide}\" drawer side");
        let tail = (wide - 2.0 * DOVETAIL_HALF_PIN - f64::from(tails - 1) * DOVETAIL_PIN) / f64::from(tails);
        assert!((tail - 1.125).abs() < 1e-9, "each tail comes out 1 1/8\" wide, not {tail}");
        doc.dovetails(side, front, Dovetails::new(3, false)).unwrap();
        assert!(closed(&doc, side) && closed(&doc, front), "both stay closed solids");
        assert_eq!(doc.part_size(side).unwrap()[0], 14.75, "the side reaches through the front");
        assert_eq!(doc.joint_list(front)[0].1.detail, "3 tails, through");
        // And it comes out again.
        doc.remove_joint(0).unwrap();
        assert_eq!(doc.part_size(side).unwrap()[0], 14.0);
        // Hand-cut spacing: 1/8" pins and 1/4" half pins leave wider tails, the pins' sockets
        // between them narrower (less taken out of the front).
        let taken = |doc: &Document| {
            let def = doc.container().instance(front).unwrap().definition;
            let m = &doc.scene().definition(def).unwrap().container.model;
            m.faces().count()
        };
        doc.dovetails(side, front, Dovetails { tails: 3, half_blind: false, pin: 0.125, half_pin: 0.25 }).unwrap();
        assert!(closed(&doc, side) && closed(&doc, front));
        assert!(taken(&doc) > 6);
        assert_eq!(doc.joint_list(front)[0].1.detail, "3 tails, through, 1/8\" pins, 1/4\" half pins");
        assert_eq!(doc.scene().joints[0].sizes, vec![3.0, 0.0, 0.125, 0.25]);
        doc.remove_joint(0).unwrap();
        assert!(doc.dovetails(side, front, Dovetails { tails: 3, half_blind: false, pin: 0.0, half_pin: 0.25 }).is_err(), "pins need a width");
    }

    #[test]
    fn half_blind_dovetails_stop_short_of_the_front_face() {
        let mut doc = Document::default();
        let (front, side) = drawer_corner(&mut doc);
        doc.dovetails(side, front, Dovetails::new(2, true)).unwrap();
        assert!(closed(&doc, side) && closed(&doc, front));
        assert_eq!(doc.part_size(side).unwrap()[0], 14.5, "into the front, short of its face by 1/4\"");
    }

    #[test]
    fn a_spline_runs_the_whole_joint() {
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.slots(shelf, side, &Spline::for_stock(0.75)).unwrap();
        assert!(closed(&doc, side) && closed(&doc, shelf));
        let joint = &doc.joint_list(side)[0].1;
        assert_eq!(joint.kind, JointKind::Splines);
        assert_eq!(joint.hardware.as_ref().map(|h| h.name.as_str()), Some("1/4\" x 3/4\" x 11 1/4\" spline"));
    }

    #[test]
    fn a_haunched_tenon_fills_the_groove_at_the_top() {
        let mut doc = Document::default();
        let stile = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::X, [30.0, 3.0, 1.5]);
        // A rail at the top of the stile.
        let rail = board(&mut doc, DVec3::new(3.0, 0.0, 30.0), DVec3::X, -DVec3::Z, [20.0, 2.5, 1.5]);
        doc.mortise_and_tenon(rail, stile, Tenon { length: 1.0, thickness: 0.5, shoulder: 0.5, haunch: 0.375, fit: 0.0 }).unwrap();
        assert!(closed(&doc, rail) && closed(&doc, stile));
        assert!(doc.joint_list(rail)[0].1.detail.contains("haunch"));
    }
}

#[cfg(test)]
mod fit_tests {
    use glam::DVec3;

    use super::*;
    use crate::board::Board;

    fn board(doc: &mut Document, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [l, w, t]: [f64; 3]) -> InstanceId {
        doc.add_board(&Board { origin, length_dir, width_dir, length: l, width: w, thickness: t }, None).unwrap()
    }

    fn closed(doc: &Document, part: InstanceId) -> bool {
        let def = doc.container().instance(part).unwrap().definition;
        let m = &doc.scene().definition(def).unwrap().container.model;
        m.edges().all(|(id, _)| m.edge_faces(id).len() == 2)
    }

    #[test]
    fn a_fit_allowance_makes_the_mortise_roomier() {
        let mut doc = Document::default();
        let stile = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::X, [30.0, 3.0, 1.5]);
        let rail = board(&mut doc, DVec3::new(3.0, 0.0, 12.5), DVec3::X, -DVec3::Z, [20.0, 2.5, 1.5]);
        doc.mortise_and_tenon(rail, stile, Tenon { length: 1.0, thickness: 0.5, shoulder: 0.25, haunch: 0.0, fit: 1.0 / 16.0 }).unwrap();
        assert!(closed(&doc, rail) && closed(&doc, stile));
        assert_eq!(doc.part_size(rail).unwrap()[0], 21.0, "the tenon itself is the size asked for");
        assert!(doc.joint_list(rail)[0].1.detail.contains("1/16\" roomier"));
    }

    #[test]
    fn a_fit_allowance_drills_bigger_dowel_holes() {
        let mut doc = Document::default();
        let stile = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::X, [30.0, 3.0, 1.5]);
        let rail = board(&mut doc, DVec3::new(3.0, 0.0, 12.5), DVec3::X, -DVec3::Z, [20.0, 2.5, 1.5]);
        doc.dowels(rail, stile, Dowels { count: 2, diameter: 0.375, depth: 1.0, fit: 1.0 / 64.0 }).unwrap();
        assert!(closed(&doc, rail) && closed(&doc, stile));
        // The holes' rims sit 1/128" farther out than a tight 3/8" dowel's.
        let def = doc.container().instance(stile).unwrap().definition;
        let m = &doc.scene().definition(def).unwrap().container.model;
        let rim = m.faces().filter(|(_, f)| !f.holes.is_empty()).flat_map(|(_, f)| f.holes[0].clone()).map(|v| m.vertex(v)).collect::<Vec<_>>();
        let center = rim.iter().copied().sum::<DVec3>() / rim.len() as f64;
        let radius = rim.iter().map(|p| p.distance(center)).fold(0.0, f64::max);
        assert!((radius - (0.375 + 1.0 / 64.0) / 2.0).abs() < 1e-6, "{radius}");
    }

    /// What's taken out of a part: its box less what's left (by the divergence theorem).
    fn removed(doc: &Document, part: InstanceId) -> f64 {
        let def = doc.container().instance(part).unwrap().definition;
        let m = &doc.scene().definition(def).unwrap().container.model;
        let left: f64 = m
            .faces()
            .flat_map(|(_, face)| {
                m.triangulate(face).into_iter().map(move |[a, b, c]| {
                    let (b, c) = if (b - a).cross(c - a).dot(face.normal) < 0.0 { (c, b) } else { (b, c) };
                    a.dot(b.cross(c)) / 6.0
                })
            })
            .sum();
        let (lo, hi) = m.bounds().unwrap();
        (hi - lo).element_product() - left
    }

    #[test]
    fn a_fit_allowance_makes_slots_and_haunched_mortises_roomier() {
        // Biscuit slots: each 1/32" thicker and longer, 1/64" deeper each side.
        let slotted = |fit: f64| {
            let mut doc = Document::default();
            let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
            let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
            let mut slots = Slots::biscuits(2, 11.25);
            slots.fit = fit;
            doc.slots(shelf, side, &slots).unwrap();
            assert!(closed(&doc, side) && closed(&doc, shelf));
            (removed(&doc, side), doc.joint_list(side)[0].1.detail.clone())
        };
        let ((tight, _), (roomy, detail)) = (slotted(0.0), slotted(1.0 / 32.0));
        let (l, t, d) = (2.625, 0.15625, 0.5);
        let expected = 2.0 * ((l + 1.0 / 32.0) * (t + 1.0 / 32.0) * (d + 1.0 / 64.0) - l * t * d);
        assert!((roomy - tight - expected).abs() < 1e-9, "{roomy} - {tight} vs {expected}");
        assert!(detail.contains("roomier"), "{detail}");
        // A haunched tenon's mortise.
        let haunched = |fit: f64| {
            let mut doc = Document::default();
            let stile = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::X, [30.0, 3.0, 1.5]);
            let rail = board(&mut doc, DVec3::new(3.0, 0.0, 30.0), DVec3::X, -DVec3::Z, [20.0, 2.5, 1.5]);
            doc.mortise_and_tenon(rail, stile, Tenon { length: 1.0, thickness: 0.5, shoulder: 0.5, haunch: 0.375, fit }).unwrap();
            assert!(closed(&doc, rail) && closed(&doc, stile));
            (removed(&doc, stile), doc.joint_list(rail)[0].1.detail.clone())
        };
        let ((tight, _), (roomy, detail)) = (haunched(0.0), haunched(1.0 / 16.0));
        assert!(roomy > tight + 1e-6, "{roomy} vs {tight}");
        assert!(detail.contains("haunch") && detail.contains("1/16\" roomier"), "{detail}");
    }
}
