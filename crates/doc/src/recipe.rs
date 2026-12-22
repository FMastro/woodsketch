//! Project recipes: a piece of furniture described as JSON (materials, boards placed as boxes,
//! templates, joints between named parts, tags and groups) that builds a real drawing. It's how
//! AI assistants and scripts design with WoodSketch: `woodsketch-cli build recipe.json`, or the
//! MCP server's `build` tool. Mistakes come back as clear messages naming the item, so an agent
//! can fix them ("joints[2] (mortise_and_tenon, Apron into Leg): Apron doesn't touch Leg").
//!
//! Lengths are numbers in the recipe's units (inches unless `"units": "mm"`) or strings like
//! `"3/4\""`, `"19mm"`, `"1 1/2"`. A part is a box: `at` is its lowest corner (smallest x, y, z),
//! its length runs along `length` (an axis: `x`, `y` or `z`), its width along `width`, and its
//! thickness along the third axis. Z is up; x is left to right, y front to back.

use std::collections::HashMap;

use glam::{DAffine3, DVec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::angled::AngledJoint;
use crate::board::Board;
use crate::cutplan::{Settings, Standard};
use crate::joinery::{Dovetails, JoineryError, JointKind, Slots, Spline};
use crate::part::{Cut, PartAxis, Side};
use crate::profile::{Edges, Profile};
use crate::template::Template;
use crate::units::{Units, format_length, parse_length, set_units, units};
use crate::{DefinitionKind, Document, Entity, InstanceId, MaterialId, MaterialKind};

/// A project to build.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    /// What it is, for the drawing's title.
    #[serde(default)]
    pub name: String,
    /// `in` (the default) or `mm`: what a bare number means.
    #[serde(default)]
    pub units: Option<String>,
    /// Named numbers the rest of it can be worked out from, so a piece resizes by one line
    /// instead of twenty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterSpec>,
    #[serde(default)]
    pub materials: Vec<MaterialSpec>,
    /// The saw kerf the cutting diagrams allow for every cut. Left out, 1/8".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kerf: Option<Length>,
    #[serde(default)]
    pub parts: Vec<PartSpec>,
    #[serde(default)]
    pub templates: Vec<TemplateSpec>,
    /// Parametric components: groups that keep the recipe they were built from, so their numbers
    /// can be changed and the piece built again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ComponentSpec>,
    #[serde(default)]
    pub joints: Vec<JointSpec>,
    #[serde(default)]
    pub groups: Vec<GroupSpec>,
    /// Edge profiles, made after the parts and before the joints.
    #[serde(default)]
    pub profiles: Vec<ProfileSpec>,
    /// Tags to make, hidden or in folders (a tag only named on a part is made shown, at the top).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<TagSpec>,
    /// Geometry in no group or component: a face nobody has grouped yet, setting-out lines, an
    /// imported wireframe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loose: Option<LooseSpec>,
    /// Marks on the drawing that aren't part of any solid: guides to lay out against, dimensions
    /// and text notes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<GuideSpec>,
}

/// Geometry lying loose at the top level, in the drawing's own coordinates.
///
/// Kept apart from `parts` because it isn't one: a part is a group, and the cut list has always
/// said as much of these ("not parts until grouped"). Writing them as parts would put them in
/// the cut list and change what the drawing says. They are here so that reading a drawing back
/// and building it again doesn't quietly throw them away -- which it did, and which measuring a
/// rebuild found (see [`crate::roundtrip`]).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LooseSpec {
    /// Faces, each an outline of `[x, y, z]` points with any holes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<LooseFace>,
    /// Lines with no faces, each `[[x, y, z], [x, y, z]]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<[[f64; 3]; 2]>,
}

/// One loose face (see [`LooseSpec`]). It carries its own `material` -- unlike a part, which has
/// one material for the whole of it -- because loose geometry is painted face by face.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LooseFace {
    pub outer: Vec<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<[f64; 3]>>,
    /// What it is painted with, by `id` (see `materials`); left out, it shows the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

/// A mark on the drawing that isn't part of any solid, in the drawing's own coordinates: a guide
/// to lay out against (what the Tape Measure and the Protractor leave), a dimension, or a piece
/// of text. Marks stand at the top level, as [`LooseSpec`] geometry does.
///
/// `kind` says which it is, and decides which of the rest are read:
///
/// | `kind`      | reads                  | is                                                   |
/// |-------------|------------------------|------------------------------------------------------|
/// | `line`      | `at`, `along`          | an endless line through `at`, running `along`        |
/// | `point`     | `at`                   | a guide point                                        |
/// | `segment`   | `at`, `to`             | a construction line between two points               |
/// | `dimension` | `at`, `to`, `offset`   | the distance from `at` to `to`, written `offset` away |
/// | `text`      | `at`, `offset`, `text` | a note at `at + offset`, with a leader back to `at`  |
///
/// A dimension's length is measured and never written down, so that it stays right when the
/// drawing changes; there is nothing here to say it with for the same reason.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GuideSpec {
    /// `line`, `point`, `segment`, `dimension` or `text`.
    pub kind: String,
    /// Where it is, as `[x, y, z]`: the point a `line` runs through, the `point` itself, the first
    /// end of a `segment` or a `dimension`, or what a `text` is about.
    pub at: [f64; 3],
    /// The other end of a `segment` or a `dimension`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<[f64; 3]>,
    /// Which way an endless `line` runs. Any length will do; it is read as a direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<[f64; 3]>,
    /// How far a `dimension`'s line, or a `text`'s words, stand off what they mark. Left out of a
    /// `text`, the words sit on the spot with no leader line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 3]>,
    /// What a `text` says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A tag, or a folder of tags (`"folder": true`), `inside` a folder, `hidden` or shown.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagSpec {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder: bool,
    /// The folder it's in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside: Option<String>,
}

/// A material, by an `id` the parts use: one from the library (`"library": "Cherry"`), or your
/// own (`name`, `kind`, `color`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MaterialSpec {
    pub id: String,
    #[serde(default)]
    pub library: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// `solid wood`, `lumber`, `sheet`, `hardware` or `other`.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub color: Option<[u8; 3]>,
    /// The sizes it is sold in, where they aren't the US ones it starts with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock: Option<StockSpec>,
}

/// The sizes a material is sold in, which the cut list picks from: what somebody's own yard
/// carries, where that isn't what WoodSketch starts a material with. Each list given takes the
/// place of that one; the ones left out stay as they are.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StockSpec {
    /// Sheets and solid wood: thicknesses, as measured rather than as named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thicknesses: Option<Vec<Length>>,
    /// Sheets: sizes, each `[length, width]` with the grain along the length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheets: Option<Vec<[Length; 2]>>,
    /// Lumber: sections, each `[thickness, width]` as measured (a 2x4 is `[1.5, 3.5]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<[Length; 2]>>,
    /// Lumber and solid wood: lengths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lengths: Option<Vec<Length>>,
    /// Solid wood: board widths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widths: Option<Vec<Length>>,
}

impl StockSpec {
    /// What has to be said for a material that starts out sold in `usual` to be sold in
    /// `standard`: the lists that differ, or `None` when none do.
    ///
    /// Written in full, like a part's dimensions. 12 mm rounded to a ten
    /// thousandth of an inch is no longer 12 mm, and the Materials panel would say so with a `~`.
    pub(crate) fn between(usual: &Standard, standard: &Standard, scale: f64) -> Option<Self> {
        let length = |v: f64| Length::Number(v * scale);
        let list = |was: &[f64], now: &[f64]| (was != now).then(|| now.iter().copied().map(length).collect());
        let pairs = |was: &[(f64, f64)], now: &[(f64, f64)]| (was != now).then(|| now.iter().map(|&(a, b)| [length(a), length(b)]).collect());
        let said = Self {
            thicknesses: list(&usual.thicknesses, &standard.thicknesses),
            sheets: pairs(&usual.sheets, &standard.sheets),
            sections: pairs(&usual.sections, &standard.sections),
            lengths: list(&usual.lengths, &standard.lengths),
            widths: list(&usual.widths, &standard.widths),
        };
        (said != Self::default()).then_some(said)
    }

    /// Lay these sizes over the ones a material comes in. `read` works a length out, leaving
    /// what's wrong with it in the errors.
    fn lay_over(&self, standard: &mut Standard, what: &str, errors: &mut Vec<String>, read: &dyn Fn(&Length, &str, &mut Vec<String>) -> f64) {
        let mut size = |l: &Length, of: &str| {
            let (what, before) = (format!("{what}: stock.{of}"), errors.len());
            let v = read(l, &what, errors);
            // Said once: a length that couldn't be read has already been complained about.
            if v <= 0.0 && errors.len() == before {
                errors.push(format!("{what}: a size has to be above zero."));
            }
            v
        };
        // A number and a length with units can differ in the last bit. Use the same
        // tolerance as Document::add_stock.
        let same = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let mut list = |given: &Option<Vec<Length>>, of: &str, into: &mut Vec<f64>| {
            if let Some(given) = given {
                *into = given.iter().map(|l| size(l, of)).collect();
                into.sort_by(f64::total_cmp);
                into.dedup_by(|a, b| same(*a, *b));
            }
        };
        list(&self.thicknesses, "thicknesses", &mut standard.thicknesses);
        list(&self.lengths, "lengths", &mut standard.lengths);
        list(&self.widths, "widths", &mut standard.widths);
        for (given, of, into) in [(&self.sheets, "sheets", &mut standard.sheets), (&self.sections, "sections", &mut standard.sections)] {
            if let Some(given) = given {
                // Keep the order of sheet sizes and sections, including which way the grain runs.
                into.clear();
                for [a, b] in given {
                    let pair = (size(a, of), size(b, of));
                    if !into.iter().any(|&(x, y)| same(x, pair.0) && same(y, pair.1)) {
                        into.push(pair);
                    }
                }
            }
        }
    }
}

/// A length: a number in the recipe's units, or text with its own (`"3/4\""`, `"19mm"`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(untagged)]
pub enum Length {
    Number(f64),
    Text(String),
}

/// A named number: `{ "name": "width", "value": 600 }`. Its value may be worked out from the
/// parameters beside it (`"value": "width - 2*stile"`), so one measurement can follow another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParameterSpec {
    pub name: String,
    pub value: Length,
    /// What to call it on screen, where the name isn't what a person would read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The values it may take, where it is a choice rather than anything at all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Length>,
}

/// A board, placed as a box.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartSpec {
    /// Its name (unique in the recipe: joints and groups use it).
    pub name: String,
    /// The name it shows in the drawing and cut list, when that isn't `name` (two parts both
    /// called "Stile": `name`s `Stile` and `Stile 2`, both `called` "Stile").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub called: Option<String>,
    /// A material's `id`: what the part itself is painted, which is how a board is walnut.
    #[serde(default)]
    pub material: Option<String>,
    /// A material's `id`: what its **faces** are painted, when every one of them is painted the
    /// same. That is the other place paint can be, and where an imported model usually keeps it;
    /// faces that say otherwise (`shape`'s own `material`) keep what they say. A part painted
    /// this way and a part made of the material look alike and are not the same thing -- Entity
    /// Info says so, "select all the walnut" tells them apart, and a drawing read back has to
    /// give back the one it found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<String>,
    /// `[length, width, thickness]`.
    pub size: [Length; 3],
    /// Its lowest corner (smallest x, y and z).
    #[serde(default = "origin")]
    pub at: [Length; 3],
    /// The axis its length (and grain) runs along: `x`, `y` or `z`. Default `x`.
    #[serde(default = "x_axis")]
    pub length: String,
    /// The axis its width runs along. Default `y` (lying flat, if the length runs along x).
    #[serde(default = "y_axis")]
    pub width: String,
    /// A tag (made if it's new).
    #[serde(default)]
    pub tag: Option<String>,
    /// A piece of hardware, not wood (a drawer slide, a pull): named here, left out of the cut
    /// list and counted in the shopping list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<String>,
    /// Fastened so it can move across its grain (tabletop buttons, slotted screws).
    #[serde(default)]
    pub free_to_move: bool,
    /// Which way its grain runs: `length` (the default) or `width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<String>,
    /// How it's sawn: `flat_sawn` or `quartersawn` (unknown if left out).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<String>,
    /// Turned about an axis through `at` (its lowest corner before turning): a brace, a splayed leg.
    /// A list turns it about each in order (a compound angle).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turns>,
    /// Its reference face, edge and end, by where they face once placed: `top`, `bottom`,
    /// `front`, `back`, `left` or `right`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Reference>,
    /// More of the same part (it becomes a component; a joint or profile on one is on all).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<CopySpec>,
    /// Its shape, when it isn't a plain box (angled ends, a taper, a curve, cuts made by hand):
    /// its faces, in its own frame (x along its length, y its width, z its thickness, from its
    /// box's corner). Written when a drawing is read back, so changing the rest keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// Its outline seen on its face, cut through its thickness: points `[x, y]` along its length
    /// and width from its box's corner, or `{"arc_to": [x, y], "through": [x, y]}` for a curve
    /// from the point before (angled ends, tapers, curved aprons, a bracket).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<OutlinePoint>,
    /// Holes cut through it, each an outline like `outline` (a hand hold, a cut-out).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<Vec<OutlinePoint>>,
    /// Marks on the part: guides to lay out against, dimensions, text -- where a mortise goes,
    /// how long a tenon is. In the part's own frame, as `shape` is, so that two of the same part
    /// standing in different places are still the same part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<GuideSpec>,
    /// Lines through or beside it that are on no face of it, each `[[x, y, z], [x, y, z]]`:
    /// setting-out lines, or the wireframe an imported model was drawn over. In the part's own
    /// frame and in inches, as `shape` is -- they stand in the same frame, so they are read the
    /// same way -- and written by the read-back rather than by hand.
    ///
    /// Not part of the wood -- the cut list measures a part by its faces -- but they are in the
    /// drawing, and a recipe that dropped them took them out of somebody's file on the next
    /// edit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<[[f64; 3]; 2]>,
}

/// A point of an outline (see [`PartSpec::outline`]).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(untagged)]
pub enum OutlinePoint {
    Point([f64; 2]),
    Arc(ArcTo),
}

/// A curve from the point before to `arc_to`, through `through`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArcTo {
    pub arc_to: [f64; 2],
    pub through: [f64; 2],
}

/// One turn, or several made in order.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(untagged)]
pub enum Turns {
    One(Turn),
    Several(Vec<Turn>),
}

impl Turns {
    pub fn list(&self) -> &[Turn] {
        match self {
            Turns::One(t) => std::slice::from_ref(t),
            Turns::Several(v) => v,
        }
    }
}

/// A part's faces (see [`PartSpec::shape`]): each an outline, with any holes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    pub faces: Vec<ShapeFace>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapeFace {
    pub outer: Vec<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<[f64; 3]>>,
    /// What this one face is painted, by `id` (see `materials`), where the part's faces aren't
    /// all painted alike -- which an imported model is full of. Left out, it takes the part's
    /// `paint`, and failing that shows what the part is made of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

/// A turn about an axis: `{"axis": "z", "degrees": 90}` (counter-clockwise looking down the axis).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    pub axis: String,
    pub degrees: f64,
}

/// A part's reference face, edge and end (see [`PartSpec::reference`]).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
}

/// A copy of a part: its own name (for joints), its lowest corner, turned about z first.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CopySpec {
    pub name: String,
    pub at: [Length; 3],
    /// Degrees about z (up), counter-clockwise from above: a leg turned to each corner.
    #[serde(default)]
    pub turn: f64,
    /// Its own tag, when it isn't the part's (`""` for none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// What this copy itself is painted, when that isn't what the part is (`""` for nothing). A
    /// copy is the part made again, so it starts out painted the same; this is for the one that
    /// isn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

/// An edge profile on a part: `around` a face (its edges all round: `top`, `front`...), or `along`
/// the part's `length`, `width` or `thickness` (the four edges running that way).
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileSpec {
    pub part: String,
    /// `roundover`, `chamfer`, `cove` or `ogee`.
    pub profile: String,
    pub size: Length,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<String>,
    /// Only some of those edges, by where they face: around a face, the sides they're on
    /// (`["front", "left"]`); along a way, the corners, each two sides (`["top front"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<String>,
}

fn origin() -> [Length; 3] {
    [Length::Number(0.0), Length::Number(0.0), Length::Number(0.0)]
}
fn x_axis() -> String {
    "x".into()
}
fn y_axis() -> String {
    "y".into()
}

/// A template: `cabinet`, `door`, `drawer`, `face_frame` or `table`, with only the sizes that
/// differ from its defaults (`{"width": 24, "height": 30}`).
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TemplateSpec {
    pub kind: String,
    /// Its group's name.
    #[serde(default)]
    pub name: Option<String>,
    /// Its lowest corner.
    #[serde(default = "origin")]
    pub at: [Length; 3],
    /// A material's `id` for its wood.
    #[serde(default)]
    pub wood: Option<String>,
    #[serde(default)]
    pub sizes: serde_json::Map<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
}

/// A parametric component (#9): a group built from a recipe of its own, which it keeps, so its
/// numbers can be changed later and the piece built again rather than stretched. Its inner recipe
/// is a whole recipe, `parameters` and all, and those parameters are the numbers the Sizes panel
/// shows. The parts inside it are the inner recipe's to describe, so they are not written again
/// out here.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ComponentSpec {
    /// Its group's name; the inner recipe's own name when it has none.
    #[serde(default)]
    pub name: Option<String>,
    /// Its lowest corner.
    #[serde(default = "origin")]
    pub at: [Length; 3],
    /// What it is built from, parameters and all.
    pub recipe: Recipe,
}

/// A joint between two parts that touch or overlap.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JointSpec {
    /// `let_in` (a dado, groove or rabbet: `part` is let into `into`), `cut_overlap`,
    /// `mortise_and_tenon` (`part` is the rail with the tenon), `dowels`, `biscuits`,
    /// `loose_tenons`, `splines`, `pocket_screws`, `dovetails` (`part` gets the tails),
    /// `box_joint` or `half_lap`; at an angle, `angled_mortise_and_tenon` or `housing`.
    pub kind: String,
    pub part: String,
    pub into: String,
    /// Sizes; anything left out is suggested from the parts: `depth` (let_in), `length`,
    /// `thickness`, `shoulder` (tenon), `count`, `diameter` (dowels, pocket screws, biscuits),
    /// `tails`, `half_blind`, `pin`, `half_pin` (dovetails), `finger` (box joint), `screw`
    /// (pocket screw length), `fit`; `every_copy` (angled joints: cut every copy of a shared
    /// component, not only the one named).
    #[serde(default)]
    pub options: serde_json::Map<String, serde_json::Value>,
}

/// A group (or component) of named parts and templates, made last.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupSpec {
    pub name: String,
    pub parts: Vec<String>,
    #[serde(default)]
    pub component: bool,
    /// A material's `id`: what the group itself is painted. Everything inside it with no paint of
    /// its own shows this, which is how a whole assembly is made oak in one go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// The name it shows, when that isn't `name` (as for parts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub called: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// A drawer or door: it moves in its case, so the wood movement check doesn't hold its parts
    /// against the case's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moves: bool,
    /// Marks inside the group: guides to lay out against, dimensions, text. Written where they
    /// stand in the drawing, as a part's `at` is, and put inside the group when it is made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<GuideSpec>,
    /// Lines inside it that are on no face, each `[[x, y, z], [x, y, z]]`, where they stand in
    /// the drawing (as `guides` are). A group may be nothing but these -- an imported model's
    /// wireframe is -- and then `parts` is empty and the group is made from the lines alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<[[f64; 3]; 2]>,
}

/// Piece-by-piece edits, for agents changing a drawing without rewriting its whole recipe. Each
/// says what's wrong (an unknown name, a name taken) without changing anything.
impl Recipe {
    /// Every name a joint, profile or group can use: parts, their copies, templates, groups.
    pub fn names(&self) -> Vec<&str> {
        let parts = self.parts.iter().flat_map(|p| std::iter::once(p.name.as_str()).chain(p.copies.iter().map(|c| c.name.as_str())));
        let templates = self.templates.iter().map(|t| t.name.as_deref().unwrap_or(t.kind.as_str()));
        parts.chain(templates).chain(self.groups.iter().map(|g| g.name.as_str())).collect()
    }

    /// Add a part (or replace the one with its name, with `replace`).
    pub fn add_part(&mut self, part: PartSpec, replace: bool) -> Result<(), String> {
        let taken = self.names().contains(&part.name.as_str());
        match self.parts.iter().position(|p| p.name == part.name) {
            Some(i) if replace => self.parts[i] = part,
            Some(_) => return Err(format!("There's already a part named \"{}\" (change it, or remove it first).", part.name)),
            None if taken => return Err(format!("\"{}\" is already the name of a copy, template or group.", part.name)),
            None => self.parts.push(part),
        }
        Ok(())
    }

    /// Put parts that are already in the drawing into a group (or a component), so grouping
    /// doesn't mean rewriting the recipe. Every named part has to exist, and a part belongs to
    /// one group at a time.
    pub fn add_group(&mut self, group: GroupSpec) -> Result<(), String> {
        if group.parts.is_empty() {
            return Err("Say which parts to group.".into());
        }
        if self.names().contains(&group.name.as_str()) {
            return Err(format!("\"{}\" is already the name of a part, copy, template or group.", group.name));
        }
        for name in &group.parts {
            if !self.names().contains(&name.as_str()) {
                return Err(self.no_part(name));
            }
            if let Some(already) = self.groups.iter().find(|g| g.parts.contains(name)) {
                return Err(format!("\"{name}\" is already in \"{}\" (take it out of that first).", already.name));
            }
        }
        self.groups.push(group);
        Ok(())
    }

    /// Change some of a part's fields (`{"at": [0, 0, 12]}`, `{"size": [30, 10, 0.75]}`), keeping
    /// the rest. Renaming it renames it in its joints, profiles and groups too.
    pub fn change_part(&mut self, name: &str, changes: &serde_json::Value) -> Result<(), String> {
        let index = self.parts.iter().position(|p| p.name == name).ok_or_else(|| self.no_part(name))?;
        let serde_json::Value::Object(changes) = changes else { return Err("Give the changes as an object of the part's fields.".into()) };
        let mut json = serde_json::to_value(&self.parts[index]).map_err(|e| e.to_string())?;
        for (key, value) in changes {
            json[key] = value.clone();
        }
        let part: PartSpec = serde_json::from_value(json).map_err(|e| format!("Those changes don't fit a part: {e}"))?;
        let renamed = part.name != name;
        if renamed && self.names().contains(&part.name.as_str()) {
            return Err(format!("\"{}\" is already used.", part.name));
        }
        let new = part.name.clone();
        self.parts[index] = part;
        if renamed {
            self.rename(name, &new);
        }
        Ok(())
    }

    /// Say what sizes a material is sold in, by its `id` or the name it shows. Only the lists
    /// given change: a yard's sheet size isn't forgotten by saying its thicknesses.
    pub fn change_stock(&mut self, material: &str, stock: &StockSpec) -> Result<(), String> {
        if *stock == StockSpec::default() {
            return Err("Give the sizes it is sold in: thicknesses, sheets, sections, lengths or widths.".into());
        }
        let mut index = self.materials.iter().position(|m| m.id == material);
        if index.is_none() {
            let mut matches =
                self.materials.iter().enumerate().filter(|(_, m)| m.library.as_ref().or(m.name.as_ref()).unwrap_or(&m.id).eq_ignore_ascii_case(material));
            if let Some((i, first)) = matches.next() {
                if let Some((_, second)) = matches.next() {
                    return Err(format!("More than one material named \"{material}\". Give its id, such as \"{}\" or \"{}\".", first.id, second.id));
                }
                index = Some(i);
            }
        }
        let Some(index) = index else {
            let known: Vec<&str> = self.materials.iter().map(|m| m.id.as_str()).collect();
            return Err(format!(
                "No material \"{material}\" (the materials are: {}).",
                if known.is_empty() { "none yet".to_owned() } else { known.join(", ") }
            ));
        };
        let was = self.materials[index].stock.take().unwrap_or_default();
        let new = stock.clone();
        self.materials[index].stock = Some(StockSpec {
            thicknesses: new.thicknesses.or(was.thicknesses),
            sheets: new.sheets.or(was.sheets),
            sections: new.sections.or(was.sections),
            lengths: new.lengths.or(was.lengths),
            widths: new.widths.or(was.widths),
        });
        Ok(())
    }

    /// Take out a part (or a copy, template or group) and everything that names it: its joints,
    /// profiles and place in groups. A group taken out leaves its members.
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        let before = (self.parts.len(), self.templates.len(), self.groups.len(), self.parts.iter().map(|p| p.copies.len()).sum::<usize>());
        // A part's copies go with it.
        let mut gone: Vec<String> = vec![name.to_owned()];
        if let Some(p) = self.parts.iter().find(|p| p.name == name) {
            gone.extend(p.copies.iter().map(|c| c.name.clone()));
        }
        self.parts.retain(|p| p.name != name);
        for p in &mut self.parts {
            p.copies.retain(|c| c.name != name);
        }
        self.templates.retain(|t| t.name.as_deref().unwrap_or(t.kind.as_str()) != name);
        self.groups.retain(|g| g.name != name);
        let after = (self.parts.len(), self.templates.len(), self.groups.len(), self.parts.iter().map(|p| p.copies.len()).sum::<usize>());
        if before == after {
            return Err(self.no_part(name));
        }
        self.joints.retain(|j| !gone.contains(&j.part) && !gone.contains(&j.into));
        self.profiles.retain(|p| !gone.contains(&p.part));
        for g in &mut self.groups {
            g.parts.retain(|p| !gone.contains(p));
        }
        self.groups.retain(|g| !g.parts.is_empty());
        Ok(())
    }

    /// Take out the joints between two parts (of one kind, or all of them).
    pub fn remove_joint(&mut self, part: &str, into: &str, kind: Option<&str>) -> Result<usize, String> {
        let before = self.joints.len();
        self.joints.retain(|j| !(j.part == part && j.into == into && kind.is_none_or(|k| j.kind.eq_ignore_ascii_case(k))));
        match before - self.joints.len() {
            0 => Err(format!("No joint of {part} into {into}{}.", kind.map(|k| format!(" ({k})")).unwrap_or_default())),
            n => Ok(n),
        }
    }

    fn rename(&mut self, from: &str, to: &str) {
        for j in &mut self.joints {
            for name in [&mut j.part, &mut j.into] {
                if name == from {
                    *name = to.to_owned();
                }
            }
        }
        for p in &mut self.profiles {
            if p.part == from {
                p.part = to.to_owned();
            }
        }
        for g in &mut self.groups {
            for name in &mut g.parts {
                if name == from {
                    *name = to.to_owned();
                }
            }
        }
    }

    fn no_part(&self, name: &str) -> String {
        format!("No part named \"{name}\" (there are: {}).", self.names().join(", "))
    }
}

/// The recipe format as a JSON Schema, for editors and agents to check a recipe against before
/// building it.
pub fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Recipe)).unwrap_or_default()
}

/// A single recipe item for an MCP tool. Inline its field types since the tool's
/// input schema has no access to the recipe schema's definitions.
pub fn item_schema<T: JsonSchema>() -> serde_json::Value {
    let settings = schemars::generate::SchemaSettings::default().with(|s| s.inline_subschemas = true);
    settings.into_generator().subschema_for::<T>().to_value()
}

/// Read a recipe from JSON, with a message saying where it's wrong.
pub fn parse(json: &str) -> Result<Recipe, String> {
    serde_json::from_str(json).map_err(|e| format!("The recipe isn't valid JSON for WoodSketch: {e}"))
}

/// Build the drawing. Every problem found is listed, each naming its item.
pub fn build(recipe: &Recipe) -> Result<Document, Vec<String>> {
    build_reporting(recipe, &mut |_, _, _| {})
}

/// [`build`], saying how far along it is: `progress(done, total, item)` as each part, profile,
/// template, joint and group is started (joints take the longest).
pub fn build_reporting(recipe: &Recipe, progress: &mut dyn FnMut(usize, usize, &str)) -> Result<Document, Vec<String>> {
    let before = units();
    let mm = match recipe.units.as_deref().map(str::to_ascii_lowercase).as_deref() {
        None | Some("in" | "inch" | "inches") => false,
        Some("mm" | "millimeters" | "millimetres") => true,
        Some(other) => return Err(vec![format!("units: \"{other}\" isn't one of \"in\" or \"mm\".")]),
    };
    set_units(if mm { Units::Millimeters } else { Units::Inches });
    let result = build_in(recipe, mm, progress);
    set_units(before);
    result
}

fn build_in(recipe: &Recipe, mm: bool, progress: &mut dyn FnMut(usize, usize, &str)) -> Result<Document, Vec<String>> {
    // The drawing keeps the units its recipe was written in, so opening it shows the sizes the
    // recipe asked for rather than the app's last choice.
    let mut doc = Document::new_in(if mm { Units::Millimeters } else { Units::Inches });
    // Built, not edited: no undo copies and no flattening until it is finished. See
    // `Document::start_building` for what that saves and why it is safe.
    doc.start_building();
    let total = recipe.parts.len() + recipe.profiles.len() + recipe.templates.len() + recipe.joints.len() + recipe.groups.len();
    let mut step = 0;
    let mut report = |what: &str| {
        progress(step, total, what);
        step += 1;
    };
    let mut errors = Vec::new();
    let values = parameters(recipe, mm, &mut errors);
    let length = |l: &Length, what: &str, errors: &mut Vec<String>| -> f64 { as_length(l, what, mm, &values, errors) };

    // Materials.
    let mut materials: HashMap<String, MaterialId> = HashMap::new();
    for (i, m) in recipe.materials.iter().enumerate() {
        let what = format!("materials[{i}] ({})", m.id);
        let id = if let Some(name) = &m.library {
            match crate::library::LIBRARY.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
                // Each explicit id owns its stock, even when two start from the same preset.
                // Templates can still find the drawing's material by name with add_preset.
                Some(preset) => doc.edit_scene(|scene, _| scene.add_material(preset.material())),
                None => {
                    let known: Vec<&str> = crate::library::LIBRARY.iter().map(|p| p.name).collect();
                    errors.push(format!("{what}: \"{name}\" isn't in the library ({}).", known.join(", ")));
                    continue;
                }
            }
        } else {
            let kind = match m.kind.as_deref().map(str::to_ascii_lowercase).as_deref() {
                None | Some("solid wood" | "solid" | "wood") => MaterialKind::SolidWood,
                Some("lumber" | "dimensional lumber") => MaterialKind::DimensionalLumber,
                Some("sheet" | "sheet good" | "sheet goods" | "plywood") => MaterialKind::SheetGood,
                Some("hardware") => MaterialKind::Hardware,
                Some("other") => MaterialKind::Other,
                Some(other) => {
                    errors.push(format!("{what}: kind \"{other}\" isn't one of solid wood, lumber, sheet, hardware or other."));
                    continue;
                }
            };
            let id = doc.add_material(kind);
            let (name, color) = (m.name.clone().unwrap_or_else(|| m.id.clone()), m.color);
            doc.edit_material(id, |mat| {
                mat.name = name.clone();
                mat.movement = crate::movement::species(&name);
                if let Some(c) = color {
                    mat.color = c;
                }
            });
            id
        };
        if let Some(stock) = &m.stock {
            let mut standard = doc.scene().material(id).map(|m| m.standard.clone()).unwrap_or_default();
            stock.lay_over(&mut standard, &what, &mut errors, &length);
            doc.edit_material(id, |m| m.standard = standard);
        }
        if materials.insert(m.id.clone(), id).is_some() {
            errors.push(format!("{what}: another material has the id \"{}\".", m.id));
        }
    }
    let material = |id: &Option<String>, what: &str, errors: &mut Vec<String>| -> Option<MaterialId> {
        let id = id.as_ref()?;
        let found = materials.get(id).copied();
        if found.is_none() {
            let known: Vec<&str> = recipe.materials.iter().map(|m| m.id.as_str()).collect();
            errors.push(format!(
                "{what}: no material \"{id}\" (the materials are: {}).",
                if known.is_empty() { "none yet".to_owned() } else { known.join(", ") }
            ));
        }
        found
    };

    if let Some(kerf) = &recipe.kerf {
        let kerf = length(kerf, "kerf", &mut errors);
        if kerf < 0.0 {
            errors.push("kerf: a saw can't take less than nothing.".into());
        }
        doc.set_cut_settings(Settings { kerf });
    }

    // Parts: boxes from their lowest corner.
    let mut named: HashMap<String, InstanceId> = HashMap::new();
    for (i, p) in recipe.parts.iter().enumerate() {
        let what = format!("parts[{i}] ({})", p.name);
        report(&what);
        let [l, w, t] = [0, 1, 2].map(|k| length(&p.size[k], &what, &mut errors));
        let at = DVec3::from_array([0, 1, 2].map(|k| length(&p.at[k], &what, &mut errors)));
        let (Some(la), Some(wa)) = (axis(&p.length), axis(&p.width)) else {
            errors.push(format!("{what}: length and width are axes: \"x\", \"y\" or \"z\" (got \"{}\" and \"{}\").", p.length, p.width));
            continue;
        };
        if la == wa {
            errors.push(format!("{what}: its length and width run along the same axis ({}); they need two different ones.", p.length));
            continue;
        }
        // A flat thing -- an imported 2D tree, a cut-out figure, a screen -- has no thickness
        // and is not a board. It is carried so that reading a drawing back and building it
        // again doesn't quietly throw it away, and it brings its own faces with it.
        let flat = t < crate::cutlist::FLAT && p.shape.is_some();
        if l <= 0.0 || w <= 0.0 || (t <= 0.0 && !flat) {
            errors.push(format!("{what}: its size needs three lengths above zero."));
            continue;
        }
        let mat = material(&p.material, &what, &mut errors);
        // The board's thickness runs along length x width; if that points down an axis, start
        // from the far side so the box still begins at `at`.
        let (ld, wd) = (DVec3::AXES[la], DVec3::AXES[wa]);
        let td = ld.cross(wd);
        let origin = if td.min_element() < 0.0 { at - td * t } else { at };
        let board = Board { origin, length_dir: ld, width_dir: wd, length: l, width: w, thickness: t };
        let placed = if flat { doc.place_flat(&board, mat) } else { doc.add_board(&board, mat) };
        let Some(id) = placed else {
            errors.push(format!("{what}: couldn't make the board."));
            continue;
        };
        // A shape of its own instead of the box, in the board's frame: its faces, or an outline.
        let model = match (&p.shape, p.outline.is_empty()) {
            (Some(_), false) => {
                errors.push(format!("{what}: give a shape or an outline, not both."));
                None
            }
            (Some(shape), true) => {
                // Its shape is in the part's own frame (always inches: the read-back writes it
                // so, and nobody writes one by hand). A face may carry paint of its own, which is
                // how an imported model is painted; `paint` below fills in the rest.
                let raw: Vec<Raw> = shape
                    .faces
                    .iter()
                    .enumerate()
                    .map(|(k, f)| Raw { outer: &f.outer, holes: &f.holes, paint: material(&f.material, &format!("{what}: shape.faces[{k}]"), &mut errors) })
                    .collect();
                let (made, flat) = raw_model(&raw, &[], 1.0);
                for i in flat {
                    errors.push(format!("{what}: shape.faces[{i}] needs three points that aren't in a line."));
                }
                Some(made)
            }
            (None, false) => match outline_model(&p.outline, &p.cutouts, if mm { 25.4 } else { 1.0 }, [l, w, t]) {
                Ok(model) => Some(model),
                Err(e) => {
                    errors.push(format!("{what}: {e}"));
                    None
                }
            },
            (None, true) => {
                if !p.cutouts.is_empty() {
                    errors.push(format!("{what}: cutouts need an outline too."));
                }
                None
            }
        };
        if let Some(model) = model
            && let Some(def) = doc.scene().root.instance(id).map(|i| i.definition)
        {
            doc.edit_scene(|scene, _| {
                if let Some(d) = scene.definition_mut(def) {
                    d.container.model = model;
                }
            });
        }
        // Lines on no face of it, in the part's own frame as its shape is. After the shape,
        // which replaces the model whole, and through `add_vertex`/`add_edge` so a line ending
        // on a corner of a face shares that corner instead of standing a second vertex on it.
        if !p.lines.is_empty()
            && let Some(def) = doc.scene().root.instance(id).map(|i| i.definition)
        {
            doc.edit_scene(|scene, _| {
                if let Some(d) = scene.definition_mut(def) {
                    for ends in &p.lines {
                        let [a, b] = ends.map(|e| d.container.model.add_vertex(DVec3::from_array(e)));
                        d.container.model.add_edge(a, b);
                    }
                }
            });
        }
        // Paint on its faces, rather than on the part: the other place paint can be, and where an
        // imported model keeps it. Every face that doesn't say otherwise, so a shape's own
        // per-face materials stand and this fills in around them -- and after the shape, which
        // replaces the model whole.
        if let Some(name) = &p.paint
            && let Some(coat) = material(&Some(name.clone()), &format!("{what}: paint"), &mut errors)
            && let Some(def) = doc.scene().root.instance(id).map(|i| i.definition)
        {
            doc.edit_scene(|scene, _| {
                if let Some(d) = scene.definition_mut(def) {
                    let bare: Vec<crate::FaceId> = d.container.model.faces().filter(|(_, f)| f.material.is_none()).map(|(id, _)| id).collect();
                    for face in bare {
                        d.container.model.set_face_material(face, Some(coat));
                    }
                }
            });
        }
        // Its marks, after the shape: a shape replaces the model whole, and these live in it.
        // Already in the part's own frame, so nothing to turn -- and placed on the definition, so
        // every copy of the part is marked out the same way, as every copy is cut the same way.
        if !p.guides.is_empty()
            && let Some(def) = doc.scene().root.instance(id).map(|i| i.definition)
        {
            let marks: Vec<crate::Guide> = p
                .guides
                .iter()
                .enumerate()
                .filter_map(|(k, mark)| guide_mark(mark, &format!("{what}: guides[{k}]"), if mm { 25.4 } else { 1.0 }, &mut errors))
                .collect();
            doc.edit_scene(|scene, _| {
                if let Some(d) = scene.definition_mut(def) {
                    for mark in marks {
                        d.container.model.add_guide(mark);
                    }
                }
            });
        }
        doc.rename_instance(id, p.called.as_deref().unwrap_or(&p.name));
        if p.free_to_move {
            doc.edit_part(id, |info| info.free_to_move = true);
        }
        if let Some(piece) = &p.hardware
            && let Some(def) = doc.scene().root.instance(id).map(|i| i.definition)
        {
            doc.edit_scene(|scene, _| {
                if let Some(d) = scene.definition_mut(def) {
                    d.hardware = Some(piece.clone());
                }
            });
        }
        if let Some(turns) = &p.turn {
            let mut spin = DAffine3::IDENTITY;
            for turn in turns.list() {
                match axis(&turn.axis) {
                    Some(a) => spin = DAffine3::from_axis_angle(DVec3::AXES[a], turn.degrees.to_radians()) * spin,
                    None => errors.push(format!("{what}: turn axis \"{}\" isn't x, y or z.", turn.axis)),
                }
            }
            let spin = DAffine3::from_translation(at) * spin * DAffine3::from_translation(-at);
            place(&mut doc, id, |t| spin * t);
        }
        match p.grain.as_deref().map(str::to_ascii_lowercase).as_deref() {
            None => {}
            Some("length") => doc.edit_part(id, |info| info.grain = Some(PartAxis::X)),
            Some("width") => doc.edit_part(id, |info| info.grain = Some(PartAxis::Y)),
            Some(other) => errors.push(format!("{what}: grain \"{other}\" isn't \"length\" or \"width\".")),
        }
        match p.cut.as_deref().map(|c| c.to_ascii_lowercase().replace([' ', '-'], "_")).as_deref() {
            None => {}
            Some("flat_sawn" | "flatsawn" | "plain_sawn") => doc.edit_part(id, |info| info.cut = Cut::FlatSawn),
            Some("quartersawn" | "quarter_sawn" | "rift" | "rift_sawn") => doc.edit_part(id, |info| info.cut = Cut::QuarterSawn),
            Some(other) => errors.push(format!("{what}: cut \"{other}\" isn't \"flat_sawn\" or \"quartersawn\".")),
        }
        if let Some(reference) = &p.reference {
            for (side, kind) in [(&reference.face, "face"), (&reference.edge, "edge"), (&reference.end, "end")] {
                let Some(side) = side else { continue };
                let Some(normal) = direction(side) else {
                    errors.push(format!("{what}: reference {kind} \"{side}\" isn't top, bottom, front, back, left or right."));
                    continue;
                };
                // Its own axes: the face that way once placed.
                let local = doc.scene().root.instance(id).map(|i| i.transform.matrix3.inverse() * normal).unwrap_or(normal);
                match doc.set_reference(id, local) {
                    Ok(said) if said.to_lowercase().contains(kind) => {}
                    Ok(said) => errors.push(format!("{what}: its {side} side isn't a {kind} ({said}).")),
                    Err(e) => errors.push(format!("{what}: {e}")),
                }
            }
        }
        if named.insert(p.name.clone(), id).is_some() {
            errors.push(format!("{what}: another part or template is named \"{}\"; names must be unique.", p.name));
        }
        // Copies: the part becomes a component, each copy turned about z, then put at its corner.
        if !p.copies.is_empty() {
            doc.selection_mut().clear();
            doc.selection_mut().extend([Entity::Instance(id)]);
            let id = doc.group_selection(DefinitionKind::Component).unwrap_or(id);
            named.insert(p.name.clone(), id);
            for (k, c) in p.copies.iter().enumerate() {
                let what = format!("{what} copies[{k}] ({})", c.name);
                let to = DVec3::from_array([0, 1, 2].map(|i| length(&c.at[i], &what, &mut errors)));
                let spin = DAffine3::from_axis_angle(DVec3::Z, c.turn.to_radians());
                let Ok(made) = doc.transform_entities(&[Entity::Instance(id)], &[spin], true) else {
                    errors.push(format!("{what}: couldn't place the copy."));
                    continue;
                };
                let Some(Entity::Instance(copy)) = made.first().copied() else { continue };
                let lo = lowest(&doc, copy);
                place(&mut doc, copy, |t| DAffine3::from_translation(to - lo) * t);
                doc.rename_instance(copy, p.called.as_deref().unwrap_or(&p.name));
                // A copy is made from the part and starts out painted as the part is, so this
                // only speaks where the copy is its own colour -- `""` for a copy of a painted
                // part that isn't painted itself.
                if let Some(name) = &c.material {
                    let coat = if name.is_empty() { None } else { material(&Some(name.clone()), &what, &mut errors) };
                    doc.paint(&[Entity::Instance(copy)], coat);
                }
                if named.insert(c.name.clone(), copy).is_some() {
                    errors.push(format!("{what}: another part or template is named \"{}\"; names must be unique.", c.name));
                }
            }
        }
    }

    // Profiles, on the parts as they are (before joints change their shape).
    for (i, pr) in recipe.profiles.iter().enumerate() {
        let what = format!("profiles[{i}] ({}, {})", pr.profile, pr.part);
        report(&what);
        let Some(&id) = named.get(&pr.part) else {
            errors.push(format!("{what}: no part named \"{}\".", pr.part));
            continue;
        };
        let profile = match pr.profile.to_ascii_lowercase().as_str() {
            "roundover" | "round_over" => Profile::Roundover,
            "chamfer" => Profile::Chamfer,
            "cove" => Profile::Cove,
            "ogee" => Profile::Ogee,
            other => {
                errors.push(format!("{what}: \"{other}\" isn't a profile (roundover, chamfer, cove or ogee)."));
                continue;
            }
        };
        let size = length(&pr.size, &what, &mut errors);
        let transform = doc.scene().root.instance(id).map_or(DAffine3::IDENTITY, |i| i.transform);
        let edges = match (&pr.around, &pr.along) {
            (Some(face), None) => match direction(face) {
                Some(normal) => {
                    let side = Side::facing(transform.matrix3.inverse() * normal);
                    Edges::AroundFace { axis: side.axis.index(), positive: side.positive, sides: [true; 4] }
                }
                None => {
                    errors.push(format!("{what}: around \"{face}\" isn't top, bottom, front, back, left or right."));
                    continue;
                }
            },
            (None, Some(way)) => match way.to_ascii_lowercase().as_str() {
                // A board's own axes: length, width, thickness.
                "length" => Edges::Along { axis: 0, corners: [true; 4] },
                "width" => Edges::Along { axis: 1, corners: [true; 4] },
                "thickness" => Edges::Along { axis: 2, corners: [true; 4] },
                other => {
                    errors.push(format!("{what}: along \"{other}\" isn't length, width or thickness."));
                    continue;
                }
            },
            _ => {
                errors.push(format!("{what}: give either \"around\" (a face: top, front...) or \"along\" (length, width or thickness)."));
                continue;
            }
        };
        // Only some of them: each edge by the sides it's on.
        let edges = if pr.edges.is_empty() {
            edges
        } else {
            match some_edges(edges, &pr.edges, transform.matrix3) {
                Ok(edges) => edges,
                Err(e) => {
                    errors.push(format!("{what}: {e}"));
                    continue;
                }
            }
        };
        if let Err(e) = doc.profile_edges(id, profile, size, edges) {
            errors.push(format!("{what}: {e}"));
        }
    }

    // Templates: built where they're put.
    for (i, t) in recipe.templates.iter().enumerate() {
        let name = t.name.clone().unwrap_or_else(|| t.kind.clone());
        let what = format!("templates[{i}] ({name})");
        report(&what);
        let template = match template(&t.kind, &t.sizes, mm, &values) {
            Ok(template) => template,
            Err(e) => {
                errors.push(format!("{what}: {e}"));
                continue;
            }
        };
        let wood = material(&t.wood, &what, &mut errors);
        let at = DVec3::from_array([0, 1, 2].map(|k| length(&t.at[k], &what, &mut errors)));
        match doc.add_template(&template, wood) {
            Ok(id) => {
                // Move it so its box starts at `at`.
                let corners = doc.scene().root.instance(id).map(|inst| doc.scene().instance_box_corners(inst)).unwrap_or_default();
                let lo = corners.iter().copied().reduce(DVec3::min).unwrap_or(DVec3::ZERO);
                doc.edit_scene(|scene, _| {
                    if let Some(inst) = scene.root.instance_mut(id) {
                        inst.transform.translation += at - lo;
                    }
                });
                doc.rename_instance(id, &name);
                if named.insert(name.clone(), id).is_some() {
                    errors.push(format!("{what}: another part or template is named \"{name}\"; names must be unique."));
                }
            }
            Err(e) => errors.push(format!("{what}: {e}")),
        }
    }

    // Parametric components: each built from its own recipe, which it keeps, then put where it
    // goes. Its parts belong to that recipe, so nothing here describes them again.
    for (i, c) in recipe.components.iter().enumerate() {
        let name = c.name.clone().unwrap_or_else(|| if c.recipe.name.is_empty() { format!("Component {}", i + 1) } else { c.recipe.name.clone() });
        let what = format!("components[{i}] ({name})");
        report(&what);
        let at = DVec3::from_array([0, 1, 2].map(|k| length(&c.at[k], &what, &mut errors)));
        match doc.add_parametric(&c.recipe) {
            Ok(id) => {
                // Move it so its box starts at `at`, as a template is placed.
                let corners = doc.scene().root.instance(id).map(|inst| doc.scene().instance_box_corners(inst)).unwrap_or_default();
                let lo = corners.iter().copied().reduce(DVec3::min).unwrap_or(DVec3::ZERO);
                doc.edit_scene(|scene, _| {
                    if let Some(inst) = scene.root.instance_mut(id) {
                        inst.transform.translation += at - lo;
                    }
                });
                doc.rename_instance(id, &name);
                if named.insert(name.clone(), id).is_some() {
                    errors.push(format!("{what}: another part, template or component is named \"{name}\"; names must be unique."));
                }
            }
            Err(e) => errors.push(format!("{what}: {e}")),
        }
    }

    // Joints, in order.
    for (i, j) in recipe.joints.iter().enumerate() {
        let what = format!("joints[{i}] ({}, {} into {})", j.kind, j.part, j.into);
        report(&what);
        let (Some(&part), Some(&into)) = (named.get(&j.part), named.get(&j.into)) else {
            let missing: Vec<&str> = [&j.part, &j.into].into_iter().filter(|n| !named.contains_key(*n)).map(String::as_str).collect();
            errors.push(format!("{what}: no part named {}.", missing.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(" or ")));
            continue;
        };
        // A sum in an option is named here, where every other recipe problem is named: `joint`
        // has nowhere to put a message of its own. Options that are words rather than numbers
        // are left out of it.
        for (key, given) in &j.options {
            if let serde_json::Value::String(text) = given
                && !WORDS.contains(&key.as_str())
                && parse_length(text).is_err()
                && let Err(said) = crate::expr::eval(text, mm, &values)
            {
                errors.push(format!("{what}: {key} is {said}"));
            }
        }
        if let Err(e) = joint(&mut doc, j, part, into, mm, &values) {
            let said = match e {
                JoineryError::NotTouching | JoineryError::NoOverlap => {
                    format!("{} doesn't touch {} (move one so they meet, or overlap by the joint's depth).", j.part, j.into)
                }
                other => other.to_string(),
            };
            errors.push(format!("{what}: {said}"));
        }
    }

    // Tags: the folders and tags listed, then on the parts and templates.
    for (i, t) in recipe.tags.iter().enumerate() {
        if doc.scene().tags().any(|(_, have)| have.name == t.name) {
            errors.push(format!("tags[{i}] ({}): another tag has that name.", t.name));
            continue;
        }
        doc.edit_scene(|scene, _| if t.folder { scene.add_tag_folder(t.name.clone(), None) } else { scene.add_tag(t.name.clone()) });
    }
    for (i, t) in recipe.tags.iter().enumerate() {
        let Some(folder) = &t.inside else { continue };
        let find = |name: &str| doc.scene().tags().find(|(_, have)| have.name == name).map(|(id, _)| id);
        let (Some(tag), Some(into)) = (find(&t.name), find(folder)) else {
            errors.push(format!("tags[{i}] ({}): no folder named \"{folder}\" in the tags.", t.name));
            continue;
        };
        if !doc.edit_scene(|scene, _| scene.move_tag(tag, Some(into))) {
            errors.push(format!("tags[{i}] ({}): \"{folder}\" isn't a folder (give it \"folder\": true), or it's inside this one.", t.name));
        }
    }
    // (Copies take the part's tag unless they have their own.)
    let mut tagged: Vec<(String, &String, Option<&String>)> = Vec::new();
    for (i, p) in recipe.parts.iter().enumerate() {
        tagged.push((format!("parts[{i}] ({})", p.name), &p.name, p.tag.as_ref()));
        for (k, c) in p.copies.iter().enumerate() {
            tagged.push((format!("parts[{i}] ({}) copies[{k}] ({})", p.name, c.name), &c.name, c.tag.as_ref().or(p.tag.as_ref()).filter(|t| !t.is_empty())));
        }
    }
    tagged.extend(recipe.templates.iter().enumerate().filter_map(|(i, t)| Some((format!("templates[{i}]"), t.name.as_ref()?, t.tag.as_ref()))));
    for (what, name, tag) in tagged {
        let (Some(tag), Some(&id)) = (tag, named.get(name)) else { continue };
        if !tag_instance(&mut doc, id, tag) {
            errors.push(format!("{what}: couldn't tag it \"{tag}\"."));
        }
    }

    // Groups, last (joints are made between parts side by side).
    for (i, g) in recipe.groups.iter().enumerate() {
        let what = format!("groups[{i}] ({})", g.name);
        report(&what);
        let mut members = Vec::new();
        for name in &g.parts {
            match named.get(name) {
                Some(&id) => members.push(Entity::Instance(id)),
                None => errors.push(format!("{what}: no part or template named \"{name}\" (or it's already in another group).")),
            }
        }
        // Lines on no face, drawn into the drawing and then taken into the group with the
        // parts, which is what somebody doing it by hand would do. It is one path for two
        // cases: a group with parts and a stray line through them, and a group that is nothing
        // but lines -- an imported model's wireframe -- which has no parts to be made from.
        if !g.lines.is_empty() {
            let unit = if mm { 25.4 } else { 1.0 };
            let mut drawn = Vec::new();
            doc.edit_scene(|scene, _| {
                for ends in &g.lines {
                    let [a, b] = ends.map(|e| scene.root.model.add_vertex(DVec3::from_array(e) / unit));
                    if let Some(edge) = scene.root.model.add_edge(a, b) {
                        drawn.push(Entity::Edge(edge));
                    }
                }
            });
            members.extend(drawn);
        }
        if members.is_empty() {
            continue;
        }
        doc.selection_mut().clear();
        doc.selection_mut().extend(members);
        match doc.group_selection(if g.component { DefinitionKind::Component } else { DefinitionKind::Group }) {
            Some(id) => {
                doc.rename_instance(id, g.called.as_deref().unwrap_or(&g.name));
                if let Some(coat) = material(&g.material, &what, &mut errors) {
                    doc.paint(&[Entity::Instance(id)], Some(coat));
                }
                if g.moves
                    && let Some(def) = doc.scene().root.instance(id).map(|i| i.definition)
                {
                    doc.edit_scene(|scene, _| {
                        if let Some(d) = scene.definition_mut(def) {
                            d.moves = true;
                        }
                    });
                }
                if let Some(tag) = &g.tag
                    && !tag_instance(&mut doc, id, tag)
                {
                    errors.push(format!("{what}: couldn't tag it \"{tag}\"."));
                }
                // Its own marks. The recipe writes them where they stand in the drawing, as it
                // writes a part's corner, and `Scene::group` puts the group's origin at its
                // lowest corner -- so each one comes in through the placement's inverse and
                // lands where the recipe says however the group is sitting.
                if !g.guides.is_empty()
                    && let Some(instance) = doc.scene().root.instance(id).copied()
                {
                    let into = instance.transform.inverse();
                    let marks: Vec<crate::Guide> = g
                        .guides
                        .iter()
                        .enumerate()
                        .filter_map(|(k, mark)| guide_mark(mark, &format!("{what}: guides[{k}]"), if mm { 25.4 } else { 1.0 }, &mut errors))
                        .map(|mark| mark.transformed(&into))
                        .collect();
                    doc.edit_scene(|scene, _| {
                        if let Some(def) = scene.definition_mut(instance.definition) {
                            for mark in marks {
                                def.container.model.add_guide(mark);
                            }
                        }
                    });
                }
                for name in &g.parts {
                    named.remove(name);
                }
                named.insert(g.name.clone(), id);
            }
            None => errors.push(format!("{what}: couldn't group them.")),
        }
    }
    doc.selection_mut().clear();

    // Geometry in no group, put straight into the drawing's own model rather than grouped: it
    // was loose when the drawing was read and a group would make it a part (and a cut-list row).
    // Appended rather than drawn with `add_line`, which would split and merge faces -- this is
    // geometry that already exists, not geometry being drawn.
    if let Some(loose) = &recipe.loose {
        let raw: Vec<Raw> = loose
            .faces
            .iter()
            .enumerate()
            .map(|(i, f)| Raw { outer: &f.outer, holes: &f.holes, paint: material(&f.material, &format!("loose.faces[{i}]"), &mut errors) })
            .collect();
        let (model, flat) = raw_model(&raw, &loose.lines, if mm { 25.4 } else { 1.0 });
        for i in flat {
            errors.push(format!("loose.faces[{i}]: needs three points that aren't in a line."));
        }
        doc.edit_scene(|scene, _| scene.root.model.append(&model, &glam::DAffine3::IDENTITY));
    }

    // Marks on the drawing: guides laid out against, dimensions, text. Not geometry, so they go
    // in on their own rather than through `raw_model`.
    let marks: Vec<crate::Guide> =
        recipe.guides.iter().enumerate().filter_map(|(i, g)| guide_mark(g, &format!("guides[{i}]"), if mm { 25.4 } else { 1.0 }, &mut errors)).collect();
    if !marks.is_empty() {
        doc.edit_scene(|scene, _| {
            for mark in marks {
                scene.root.model.add_guide(mark);
            }
        });
    }

    // Hidden last, so what's on them could be tagged and grouped.
    for t in recipe.tags.iter().filter(|t| t.hidden) {
        doc.edit_scene(|scene, _| {
            let id = scene.tags().find(|(_, have)| have.name == t.name).map(|(id, _)| id);
            if let Some(tag) = id.and_then(|id| scene.tag_mut(id)) {
                tag.visible = false;
            }
        });
    }
    doc.finish_building();
    if errors.is_empty() { Ok(doc) } else { Err(errors) }
}

/// `edges` (all of a face's, or all four one way) cut down to those named by where they face
/// once placed (`placed`: the part's own axes in the world): a face's sides (`front`), or the
/// corners running one way (`top front`).
fn some_edges(edges: Edges, names: &[String], placed: glam::DMat3) -> Result<Edges, String> {
    // A side of the part by where it faces: its own axis and which end.
    let side = |name: &str| -> Result<Side, String> {
        let normal = direction(name).ok_or_else(|| format!("\"{name}\" isn't top, bottom, front, back, left or right."))?;
        Ok(Side::facing(placed.inverse() * normal))
    };
    match edges {
        Edges::AroundFace { axis, positive, .. } => {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut sides = [false; 4];
            for name in names {
                let s = side(name.trim())?;
                let k = s.axis.index();
                if k != u && k != v {
                    return Err(format!("\"{name}\" isn't a side of that face (it's the face, or the one opposite)."));
                }
                sides[if k == u { 0 } else { 2 } + usize::from(s.positive)] = true;
            }
            Ok(Edges::AroundFace { axis, positive, sides })
        }
        Edges::Along { axis, .. } => {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut corners = [false; 4];
            for name in names {
                let words: Vec<&str> = name.split(|c: char| c.is_whitespace() || c == '-' || c == ',' || c == '/').filter(|w| !w.is_empty()).collect();
                let [a, b] = words.as_slice() else {
                    return Err(format!("\"{name}\": name a corner by the two sides it's between (\"top front\")."));
                };
                let (a, b) = (side(a)?, side(b)?);
                let (on_u, on_v) = match (a.axis.index(), b.axis.index()) {
                    (x, y) if x == u && y == v => (a.positive, b.positive),
                    (x, y) if x == v && y == u => (b.positive, a.positive),
                    _ => return Err(format!("\"{name}\" isn't a corner running that way.")),
                };
                // Corners: (u-, v-), (u+, v-), (u+, v+), (u-, v+).
                corners[match (on_u, on_v) {
                    (false, false) => 0,
                    (true, false) => 1,
                    (true, true) => 2,
                    (false, true) => 3,
                }] = true;
            }
            Ok(Edges::Along { axis, corners })
        }
    }
}

/// Put the tag named `name` (made if it's new) on a placed part, template or group.
fn tag_instance(doc: &mut Document, id: InstanceId, name: &str) -> bool {
    let existing = doc.scene().tags().find(|(_, t)| t.name == name && !t.folder).map(|(id, _)| id);
    let tag = existing.unwrap_or_else(|| doc.edit_scene(|scene, _| scene.add_tag(name.to_owned())));
    doc.selection_mut().clear();
    doc.selection_mut().extend([Entity::Instance(id)]);
    let done = doc.tag_selection(Some(tag)) > 0;
    doc.selection_mut().clear();
    done
}

/// An outline (and holes) in a board's length x width, cut through its thickness `size[2]`.
pub(crate) fn outline_model(outline: &[OutlinePoint], cutouts: &[Vec<OutlinePoint>], unit: f64, size: [f64; 3]) -> Result<crate::Model, String> {
    let ring = |points: &[OutlinePoint]| -> Result<Vec<DVec3>, String> {
        let at = |p: [f64; 2]| DVec3::new(p[0] / unit, p[1] / unit, 0.0);
        let mut out: Vec<DVec3> = Vec::new();
        for point in points {
            match point {
                OutlinePoint::Point(p) => out.push(at(*p)),
                OutlinePoint::Arc(arc) => {
                    let Some(&from) = out.last() else { return Err("an outline can't start with an arc (give the point it starts from first).".into()) };
                    let (through, to) = (at(arc.through), at(arc.arc_to));
                    let Some((center, normal)) = crate::curves::circle_through(from, through, to) else {
                        return Err(format!("the arc to [{}, {}] is straight (its three points are in a line).", arc.arc_to[0], arc.arc_to[1]));
                    };
                    let angle = crate::curves::angle_about(from - center, to - center, normal);
                    // As the Arc tool draws them: 12 sides, more past half a circle.
                    let segments = ((angle / (std::f64::consts::TAU / 24.0)).ceil() as u32).max(12);
                    let mut swept = crate::curves::sweep_points(center, from, normal, angle, segments);
                    if let Some(end) = swept.last_mut() {
                        *end = to;
                    }
                    out.extend(swept.into_iter().skip(1));
                }
            }
        }
        out.dedup_by(|a, b| a.distance(*b) < crate::EPS);
        if out.len() > 1 && out[0].distance(out[out.len() - 1]) < crate::EPS {
            out.pop();
        }
        if out.len() < 3 {
            return Err("an outline needs at least three points.".into());
        }
        let (l, w) = (size[0], size[1]);
        if out.iter().any(|p| p.x < -1e-3 || p.y < -1e-3 || p.x > l + 1e-3 || p.y > w + 1e-3) {
            return Err(format!("its outline goes outside its size ({} x {}): points run from [0, 0] to [length, width].", format_length(l), format_length(w)));
        }
        // Wound counter-clockwise, so the face looks up its thickness.
        let area: f64 = (0..out.len()).map(|i| out[i].x * out[(i + 1) % out.len()].y - out[(i + 1) % out.len()].x * out[i].y).sum();
        if area < 0.0 {
            out.reverse();
        }
        Ok(out)
    };
    let outer = ring(outline)?;
    let holes = cutouts.iter().map(|c| ring(c).map_err(|e| format!("a cutout: {e}"))).collect::<Result<Vec<_>, _>>()?;
    let mut model = crate::Model::default();
    let face = model.add_face_with_holes(&outer, &holes).ok_or("its outline crosses itself or folds back.")?;
    model.push_pull(face, size[2]).map_err(|e| format!("couldn't cut its outline through its thickness ({e:?})."))?;
    Ok(model)
}

/// One [`GuideSpec`] as the mark it describes, or nothing with the trouble named: `where_` is
/// the item it is, so a problem is reported where the author can find it. `unit` is what the
/// numbers are written in, as [`raw_model`] takes it.
fn guide_mark(spec: &GuideSpec, where_: &str, unit: f64, errors: &mut Vec<String>) -> Option<crate::Guide> {
    let point = |p: [f64; 3]| DVec3::new(p[0], p[1], p[2]) / unit;
    let at = point(spec.at);
    // A direction, not a length, so the units don't come into it.
    let along = spec.along.map(|a| DVec3::new(a[0], a[1], a[2]));
    let offset = spec.offset.map_or(DVec3::ZERO, point);
    let kind = spec.kind.as_str();
    let missing = |field: &str, errors: &mut Vec<String>| errors.push(format!("{where_}: a \"{kind}\" needs \"{field}\"."));
    match kind {
        "line" => match along {
            Some(dir) if dir.length() > crate::EPS => Some(crate::Guide::Line { point: at, dir: dir.normalize() }),
            Some(_) => {
                errors.push(format!("{where_}: \"along\" has to point somewhere."));
                None
            }
            None => {
                missing("along", errors);
                None
            }
        },
        "point" => Some(crate::Guide::Point(at)),
        "segment" | "dimension" => match spec.to.map(point) {
            Some(to) if kind == "segment" => Some(crate::Guide::Segment { a: at, b: to }),
            Some(to) => Some(crate::Guide::Dimension { a: at, b: to, offset }),
            None => {
                missing("to", errors);
                None
            }
        },
        "text" => match &spec.text {
            Some(words) => Some(crate::Guide::Text { at, offset, text: words.clone() }),
            None => {
                missing("text", errors);
                None
            }
        },
        other => {
            errors.push(format!("{where_}: \"{other}\" isn't a mark. Use line, point, segment, dimension or text."));
            None
        }
    }
}

/// A face as a recipe writes it, ready for [`raw_model`].
struct Raw<'a> {
    outer: &'a [[f64; 3]],
    holes: &'a [Vec<[f64; 3]>],
    paint: Option<MaterialId>,
}

/// Faces and lines taken as they are (they were faces and lines in the drawing they came from):
/// corners at one place shared, each loop's edges added once, a face's front by its winding.
/// `unit` is what the numbers are written in, as [`outline_model`] takes it: 25.4 for a recipe
/// in millimeters, 1 for one in inches.
///
/// One function because a part's `shape` and the drawing's `loose` are the same job -- raw
/// geometry out of a recipe -- and welding corners two ways would be two ways to be wrong.
/// Answers with the model and the faces it couldn't make (too few points, or all in a line), so
/// the caller words the complaint in its own terms.
fn raw_model(faces: &[Raw], lines: &[[[f64; 3]; 2]], unit: f64) -> (crate::Model, Vec<usize>) {
    let mut model = crate::Model::default();
    // Corners written as the same point become one vertex. How near is "the same" can't be a
    // length in inches: these numbers are whatever scale the thing was drawn at, and a fixed
    // hundred-thousandth of an inch quietly welded together the corners of a part drawn at
    // thousands of times the size it stands at. A trillionth of the model's own reach is below
    // anything anybody drew and above what the arithmetic of getting here can shift a corner by,
    // and it needs nobody to say what scale the numbers are in.
    let reach = faces
        .iter()
        .flat_map(|f| f.outer.iter().chain(f.holes.iter().flatten()))
        .chain(lines.iter().flatten())
        .fold(0.0f64, |m, p| m.max(p.iter().fold(0.0f64, |n, c| n.max(c.abs()))));
    let grid = 1.0 / (reach / unit).max(1.0) * 1e12;
    let mut corners: HashMap<[i64; 3], crate::VertexId> = HashMap::new();
    let mut edges: std::collections::HashSet<(crate::VertexId, crate::VertexId)> = std::collections::HashSet::new();
    let mut flat = Vec::new();
    let mut vertex = |model: &mut crate::Model, p: &[f64; 3]| -> crate::VertexId {
        let point = DVec3::from_array(*p) / unit;
        let key = [point.x, point.y, point.z].map(|c| (c * grid).round() as i64);
        *corners.entry(key).or_insert_with(|| model.push_vertex(point))
    };
    let mut line = |model: &mut crate::Model, a: crate::VertexId, b: crate::VertexId| {
        if a != b && edges.insert((a.min(b), a.max(b))) {
            model.push_edge(a, b);
        }
    };
    for (i, face) in faces.iter().enumerate() {
        let mut ring = |model: &mut crate::Model, points: &[[f64; 3]]| -> Vec<crate::VertexId> {
            let mut ids: Vec<crate::VertexId> = points.iter().map(|p| vertex(model, p)).collect();
            ids.dedup();
            if ids.len() > 1 && ids.first() == ids.last() {
                ids.pop();
            }
            ids
        };
        let outer = ring(&mut model, face.outer);
        let holes: Vec<Vec<crate::VertexId>> = face.holes.iter().map(|h| ring(&mut model, h)).filter(|h| h.len() >= 3).collect();
        let points: Vec<DVec3> = outer.iter().map(|&v| model.vertex(v)).collect();
        let newell = (0..points.len()).fold(DVec3::ZERO, |n, k| n + points[k].cross(points[(k + 1) % points.len()]));
        let Some(normal) = newell.try_normalize().filter(|_| outer.len() >= 3) else {
            flat.push(i);
            continue;
        };
        for ids in std::iter::once(&outer).chain(&holes) {
            for k in 0..ids.len() {
                line(&mut model, ids[k], ids[(k + 1) % ids.len()]);
            }
        }
        model.push_face(outer, holes, normal, face.paint);
    }
    for ends in lines {
        let (a, b) = (vertex(&mut model, &ends[0]), vertex(&mut model, &ends[1]));
        line(&mut model, a, b);
    }
    (model, flat)
}

/// A direction by name, as a part is placed: `top` is up (+z), `front` toward you (-y), `right` +x.
fn direction(name: &str) -> Option<DVec3> {
    match name.trim().to_ascii_lowercase().as_str() {
        "top" | "up" => Some(DVec3::Z),
        "bottom" | "down" => Some(-DVec3::Z),
        "front" => Some(-DVec3::Y),
        "back" | "rear" => Some(DVec3::Y),
        "left" => Some(-DVec3::X),
        "right" => Some(DVec3::X),
        _ => None,
    }
}

/// Change a top-level instance's placement.
fn place(doc: &mut Document, id: InstanceId, change: impl FnOnce(DAffine3) -> DAffine3) {
    doc.edit_scene(|scene, _| {
        if let Some(inst) = scene.root.instance_mut(id) {
            inst.transform = change(inst.transform);
        }
    });
}

/// The lowest corner (smallest x, y, z) of a top-level instance's box.
fn lowest(doc: &Document, id: InstanceId) -> DVec3 {
    let corners = doc.scene().root.instance(id).map(|inst| doc.scene().instance_box_corners(inst)).unwrap_or_default();
    corners.iter().copied().reduce(DVec3::min).unwrap_or(DVec3::ZERO)
}

/// `x`, `y`, `z` (or `-x`...: the sign doesn't matter for a box).
fn axis(name: &str) -> Option<usize> {
    match name.trim().trim_start_matches(['-', '+']).to_ascii_lowercase().as_str() {
        "x" | "red" => Some(0),
        "y" | "green" => Some(1),
        "z" | "blue" | "up" => Some(2),
        _ => None,
    }
}

/// A template from its kind and the sizes that differ from its defaults (lengths in the
/// recipe's units).
fn template(kind: &str, sizes: &serde_json::Map<String, serde_json::Value>, mm: bool, values: &HashMap<String, f64>) -> Result<Template, String> {
    let defaults = match kind.to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
        "cabinet" => Template::Cabinet(Default::default()),
        "door" => Template::Door(Default::default()),
        "drawer" => Template::Drawer(Default::default()),
        "face_frame" | "faceframe" => Template::FaceFrame(Default::default()),
        "table" => Template::Table(Default::default()),
        other => return Err(format!("\"{other}\" isn't a template (cabinet, door, drawer, face_frame or table).")),
    };
    // Its fields as JSON, with the given ones laid over.
    let mut json = serde_json::to_value(defaults).map_err(|e| e.to_string())?;
    let (variant, fields) = json.as_object_mut().and_then(|o| o.iter_mut().next()).ok_or("no template fields")?;
    let variant = variant.clone();
    let fields = fields.as_object_mut().ok_or("no template fields")?;
    for (key, value) in sizes {
        if !fields.contains_key(key) {
            let known: Vec<&String> = fields.keys().collect();
            return Err(format!("{variant} has no size \"{key}\" (it has: {}).", known.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ")));
        }
        // Lengths given in millimeters become inches; a short list (a cabinet's first few
        // openings) keeps the defaults for the rest.
        let value = match (value, &fields[key]) {
            (serde_json::Value::Number(n), default) if mm && default.is_f64() => serde_json::json!(n.as_f64().unwrap_or(0.0) / 25.4),
            // Text where a number belongs is arithmetic over the parameters -- a length where the
            // template keeps one, a count where it keeps a count. Text where the template keeps
            // text (a joint's name, a door's style) is left alone.
            (serde_json::Value::String(text), default) if default.is_f64() => {
                let worked_out = parse_length(text).map_err(|e| e.to_string()).or_else(|_| crate::expr::eval(text, mm, values));
                serde_json::json!(worked_out.map_err(|said| format!("{variant}'s {key} is {said}"))?)
            }
            (serde_json::Value::String(text), default) if default.is_u64() || default.is_i64() => {
                let worked_out = crate::expr::eval(text, false, values).map_err(|said| format!("{variant}'s {key} is {said}"))?;
                serde_json::json!(worked_out.max(0.0).round() as u64)
            }
            (serde_json::Value::Array(given), serde_json::Value::Array(default)) if given.len() < default.len() => {
                serde_json::Value::Array(given.iter().chain(&default[given.len()..]).cloned().collect())
            }
            (other, _) => other.clone(),
        };
        fields.insert(key.clone(), value);
    }
    serde_json::from_value(json).map_err(|e| format!("{variant}: {e}"))
}

/// Joint options that are a word rather than a number, so nobody tries to work them out as
/// arithmetic. Anything added here must be read by `joint` as text.
const WORDS: [&str; 1] = ["tenon"];

/// The loose tenon sizes there are, for when a recipe asks for one there isn't.
const LOOSE_TENON_SIZES: &str = "That isn't a loose tenon size: 5x30, 6x40, 8x40 or 10x50 (thickness x length, mm).";

/// The `LOOSE_TENONS` entry a recipe names: `6x40` (thickness x length) or `6x20x40`, in mm.
fn loose_tenon_named(name: &str) -> Option<usize> {
    let given: Option<Vec<u32>> = name.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse().ok()).collect();
    let given = given?;
    crate::joinery::LOOSE_TENONS.iter().position(|(thick, wide, long)| match given.as_slice() {
        [t, l] => t == thick && l == long,
        [t, w, l] => t == thick && w == wide && l == long,
        _ => false,
    })
}

/// Where the slots go and how deep, for a machine whose stops don't match what WoodSketch would
/// have picked: anything not asked for is left to the joint.
fn set_out(slots: &mut Slots, j: &JointSpec, asked: &dyn Fn(&str) -> Option<f64>, mm: bool) {
    slots.face = asked("face_depth");
    slots.end = asked("end_depth");
    slots.offset = asked("offset");
    slots.spacing = asked("spacing");
    slots.centers = lengths(j, "centers", mm);
    slots.stops = lengths(j, "stops", mm);
    if !slots.centers.is_empty() {
        slots.count = slots.centers.len() as u32;
    }
}

/// A joint option that is a list of lengths (`[40, 140, 240]`), in the recipe's units.
fn lengths(j: &JointSpec, key: &str, mm: bool) -> Vec<f64> {
    let Some(given) = j.options.get(key).and_then(serde_json::Value::as_array) else { return Vec::new() };
    given.iter().filter_map(serde_json::Value::as_f64).map(|v| v / if mm { 25.4 } else { 1.0 }).collect()
}

/// A length: a number in the recipe's units, text with its own, or arithmetic over the
/// parameters. A length a person would type (`3/4"`, `1 1/2"`, `2'6`) is read as one first, so a
/// fraction never has to mean division and nothing people already write changes meaning.
fn as_length(l: &Length, what: &str, mm: bool, values: &HashMap<String, f64>, errors: &mut Vec<String>) -> f64 {
    match l {
        Length::Number(n) => n / if mm { 25.4 } else { 1.0 },
        Length::Text(t) => match parse_length(t) {
            Ok(length) => length,
            Err(not_a_length) => crate::expr::eval(t, mm, values).unwrap_or_else(|not_a_sum| {
                errors.push(format!("{what}: {}", if crate::expr::looks_like_a_sum(t) { not_a_sum } else { not_a_length.to_string() }));
                0.0
            }),
        },
    }
}

/// Every parameter worked out. A value may read the parameters beside it, so they are taken in
/// whatever order makes them all knowable rather than the order they were written, and a knot of
/// parameters that read each other is named instead of guessed at.
fn parameters(recipe: &Recipe, mm: bool, errors: &mut Vec<String>) -> HashMap<String, f64> {
    let said = |i: usize, p: &ParameterSpec| format!("parameters[{i}] ({})", p.name);
    let mut values: HashMap<String, f64> = HashMap::new();
    let mut waiting: Vec<usize> = Vec::new();
    for (i, p) in recipe.parameters.iter().enumerate() {
        if p.name.is_empty() || !p.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            errors.push(format!("{}: a parameter's name is letters, digits and underscores.", said(i, p)));
        } else if recipe.parameters[..i].iter().any(|before| before.name == p.name) {
            errors.push(format!("{}: there are two parameters called \"{}\".", said(i, p), p.name));
        } else {
            waiting.push(i);
        }
    }
    loop {
        let mut again = Vec::new();
        let before = waiting.len();
        for i in waiting {
            let p = &recipe.parameters[i];
            // Wait only on a parameter this one really reads: a name that is nobody's is a
            // mistake to report, not something to wait for.
            let reads = match &p.value {
                Length::Text(t) => crate::expr::names_in(t, mm),
                Length::Number(_) => Vec::new(),
            };
            let mine = |name: &String| recipe.parameters.iter().any(|other| other.name == *name);
            if reads.iter().any(|name| !values.contains_key(name) && mine(name)) {
                again.push(i);
                continue;
            }
            let what = said(i, p);
            let value = as_length(&p.value, &what, mm, &values, errors);
            if !p.choices.is_empty() {
                let allowed: Vec<f64> = p.choices.iter().map(|c| as_length(c, &what, mm, &values, errors)).collect();
                if !allowed.iter().any(|a| (a - value).abs() < 1e-9) {
                    let list: Vec<String> = allowed.iter().map(|a| format_length(*a)).collect();
                    errors.push(format!("{what}: {} isn't one of its choices ({}).", format_length(value), list.join(", ")));
                }
            }
            values.insert(p.name.clone(), value);
        }
        waiting = again;
        if waiting.len() == before {
            break;
        }
    }
    for i in waiting {
        let p = &recipe.parameters[i];
        errors.push(format!("{}: it and another parameter read each other, so neither can be worked out.", said(i, p)));
    }
    values
}

/// Whether an angled joint cuts every copy of a shared component (`"every_copy": true`), not
/// only the one named (which then gets a component of its own).
fn every_copy(j: &JointSpec) -> bool {
    j.options.get("every_copy").and_then(serde_json::Value::as_bool).unwrap_or(false)
}

/// Make one joint, with sizes given or suggested.
fn joint(doc: &mut Document, j: &JointSpec, part: InstanceId, into: InstanceId, mm: bool, values: &HashMap<String, f64>) -> Result<(), JoineryError> {
    // A count as it stands, or arithmetic over the parameters. In a count a bare number is a
    // count and not a measurement, so a length inside one says its unit: `floor(height / 300mm)`.
    let number = |key: &str| match j.options.get(key) {
        Some(serde_json::Value::String(t)) => crate::expr::eval(t, false, values).ok(),
        other => other.and_then(serde_json::Value::as_f64),
    };
    // A length in the recipe's units, text with its own, or arithmetic over the parameters.
    let length_of = |key: &str| match j.options.get(key) {
        Some(serde_json::Value::String(t)) => parse_length(t).ok().or_else(|| crate::expr::eval(t, mm, values).ok()),
        other => other.and_then(serde_json::Value::as_f64).map(|v| v / if mm { 25.4 } else { 1.0 }),
    };
    let len = |key: &str, default: f64| length_of(key).unwrap_or(default);
    // A length only when it was asked for: the joint works the rest out for itself.
    let asked = |key: &str| length_of(key);
    let kind = j.kind.to_ascii_lowercase().replace([' ', '-'], "_");
    // Each joint made with its sizes, kept on it in the Joinery panel's order (so Change, and a
    // recipe read back from the drawing, start from them).
    let (made, sizes): (Result<(), JoineryError>, Vec<f64>) = match kind.as_str() {
        // Parts at an angle to each other.
        "angled_mortise_and_tenon" | "angled_tenon" => {
            let fit = doc.angled_fit(part, into)?;
            // A third of the tenoned part's thickness, set in a quarter inch from its edges.
            let thickness = len("thickness", (fit.thickness.0 / 3.0).max(0.25));
            let shoulder = len("shoulder", 0.25);
            let fit = len("fit", 0.0);
            let every = every_copy(j);
            let made = doc.angled_joint_on(part, into, AngledJoint::MortiseAndTenon { thickness, shoulder, fit }, every);
            (made, vec![thickness, shoulder, 0.0, fit, f64::from(u8::from(every))])
        }
        "housing" | "angled_housing" => {
            let every = every_copy(j);
            (doc.angled_joint_on(part, into, AngledJoint::Housing, every), vec![0.0, 0.0, 1.0, 0.0, f64::from(u8::from(every))])
        }
        _ => {
            let fit = doc.joint_fit(part, into)?;
            let count = |default: u32| number("count").map_or(default, |v| v.max(1.0) as u32);
            let (thick, wide) = fit.contact;
            match kind.as_str() {
                "let_in" | "dado" | "groove" | "rabbet" => {
                    let depth = len("depth", fit.let_in_depth);
                    (doc.let_in(part, into, depth).map(|_| ()), vec![depth])
                }
                "cut_overlap" => (doc.cut_overlap(part, into).map(|_| ()), Vec::new()),
                "mortise_and_tenon" | "tenon" => {
                    let mut tenon = fit.tenon;
                    tenon.length = len("length", tenon.length);
                    tenon.thickness = len("thickness", tenon.thickness);
                    tenon.shoulder = len("shoulder", tenon.shoulder);
                    tenon.fit = len("fit", tenon.fit);
                    let sizes = vec![tenon.length, tenon.thickness, tenon.shoulder, tenon.fit, 0.0, f64::from(u8::from(tenon.haunch > 0.0))];
                    (doc.mortise_and_tenon(part, into, tenon), sizes)
                }
                "dowels" => {
                    let mut dowels = fit.dowels;
                    dowels.count = count(dowels.count);
                    dowels.diameter = len("diameter", dowels.diameter);
                    dowels.depth = len("depth", dowels.depth);
                    dowels.fit = len("fit", dowels.fit);
                    let sizes = vec![f64::from(dowels.count), dowels.diameter, dowels.depth, dowels.fit];
                    (doc.dowels(part, into, dowels), sizes)
                }
                "biscuits" => {
                    let size = Slots::suggested_biscuit(thick, wide);
                    let mut slots = Slots::biscuits(size, wide);
                    slots.count = count(slots.count);
                    slots.fit = len("fit", 0.0);
                    set_out(&mut slots, j, &asked, mm);
                    (doc.slots(part, into, &slots), slots.recorded(size))
                }
                "loose_tenons" => {
                    // The tenon to use, or the biggest the stock takes.
                    let size = match j.options.get("tenon").and_then(serde_json::Value::as_str) {
                        Some(name) => loose_tenon_named(name).ok_or(JoineryError::Size(LOOSE_TENON_SIZES))?,
                        None => Slots::suggested_loose_tenon(thick),
                    };
                    let mut slots = Slots::loose_tenons(size, wide);
                    slots.count = count(slots.count);
                    slots.fit = len("fit", 0.0);
                    set_out(&mut slots, j, &asked, mm);
                    (doc.slots(part, into, &slots), slots.recorded(size))
                }
                "splines" | "spline" => (doc.slots(part, into, &Spline::for_stock(thick)), Vec::new()),
                "pocket_screws" | "pocket_holes" => {
                    let (n, screw) = (count(2), len("screw", 1.25));
                    (doc.pocket_screws(part, into, n, screw), vec![f64::from(n), screw])
                }
                "dovetails" | "dovetail" => {
                    let tails = number("tails").map_or(Dovetails::suggested(wide), |v| v.max(1.0) as u32);
                    let half_blind = j.options.get("half_blind").and_then(serde_json::Value::as_bool).unwrap_or(false);
                    let mut style = Dovetails::new(tails, half_blind);
                    style.pin = len("pin", style.pin);
                    style.half_pin = len("half_pin", style.half_pin);
                    (doc.dovetails(part, into, style), vec![f64::from(tails), f64::from(u8::from(half_blind)), style.pin, style.half_pin])
                }
                "box_joint" | "finger_joint" => {
                    let finger = len("finger", fit.finger);
                    (doc.box_joint(part, into, finger), vec![finger])
                }
                "half_lap" => (doc.half_lap(part, into), Vec::new()),
                other => {
                    return Err(JoineryError::Geometry(format!(
                        "\"{other}\" isn't a joint WoodSketch makes (let_in, cut_overlap, mortise_and_tenon, dowels, biscuits, loose_tenons, splines, pocket_screws, dovetails, box_joint, half_lap; at an angle, angled_mortise_and_tenon or housing)."
                    )));
                }
            }
        }
    };
    made?;
    if !sizes.is_empty() {
        doc.note_joint_sizes(sizes);
    }
    Ok(())
}

/// What a drawing has, in a few lines: its size, parts by material, joints, what to buy and
/// any wood movement warnings. For agents to check their work.
pub fn summary(doc: &Document) -> String {
    let scene = doc.scene();
    let mut out = String::new();
    if let Some((lo, hi)) = scene.bounds() {
        let size = hi - lo;
        out.push_str(&format!("Overall: {} wide (x) x {} deep (y) x {} tall (z).\n", format_length(size.x), format_length(size.y), format_length(size.z)));
    }
    let list = crate::cutlist::cut_list(scene);
    for m in &list.materials {
        out.push_str(&format!("{}: ", m.name));
        let parts: Vec<String> = m
            .parts
            .iter()
            .map(|p| {
                format!(
                    "{} {} x{} ({} x {} x {})",
                    p.label,
                    p.names.join("/"),
                    p.count,
                    format_length(p.length),
                    format_length(p.width),
                    format_length(p.thickness)
                )
            })
            .collect();
        out.push_str(&parts.join("; "));
        out.push('\n');
    }
    if !scene.joints.is_empty() {
        let mut kinds: Vec<(JointKind, usize)> = Vec::new();
        for joint in &scene.joints {
            match kinds.iter_mut().find(|(k, _)| *k == joint.kind) {
                Some((_, n)) => *n += 1,
                None => kinds.push((joint.kind, 1)),
            }
        }
        out.push_str(&format!("Joints: {}.\n", kinds.iter().map(|(k, n)| format!("{n} {}", k.name().to_lowercase())).collect::<Vec<_>>().join(", ")));
    }
    let report = crate::movement::check(scene, scene.moisture_swing());
    if report.conflicts.is_empty() {
        out.push_str("Wood movement: no conflicts.\n");
    } else {
        for c in &report.conflicts {
            out.push_str(&format!("Wood movement warning: {}\n", c.describe()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHTSTAND: &str = r#"{
        "name": "Nightstand",
        "materials": [{ "id": "cherry", "library": "Cherry" }, { "id": "ply", "library": "Plywood" }],
        "parts": [
            { "name": "Left side", "material": "cherry", "size": [24, 14, "3/4\""], "at": [0, 0, 0], "length": "z", "width": "y" },
            { "name": "Right side", "material": "cherry", "size": [24, 14, 0.75], "at": [17.25, 0, 0], "length": "z", "width": "y" },
            { "name": "Bottom", "material": "cherry", "size": [16.5, 14, 0.75], "at": [0.75, 0, 2], "length": "x", "width": "y" },
            { "name": "Top", "material": "cherry", "size": [20, 16, 0.75], "at": [-1, -1, 24], "free_to_move": true, "tag": "Tops" }
        ],
        "joints": [
            { "kind": "let_in", "part": "Bottom", "into": "Left side", "options": { "depth": 0.25 } },
            { "kind": "dado", "part": "Bottom", "into": "Right side" }
        ],
        "groups": [{ "name": "Nightstand", "parts": ["Left side", "Right side", "Bottom", "Top"] }]
    }"#;

    #[test]
    fn a_recipe_builds_a_drawing_with_its_joints_and_group() {
        let recipe = parse(NIGHTSTAND).unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        let scene = doc.scene();
        assert_eq!(scene.root.instances().count(), 1, "one group");
        assert_eq!(scene.joints.len(), 2);
        let (lo, hi) = scene.bounds().unwrap();
        assert_eq!((lo.z, hi.z), (0.0, 24.75), "the sides start on the floor; the top sits on them");
        assert!((hi.x - lo.x - 20.0).abs() < 1e-9);
        let text = summary(&doc);
        assert!(text.contains("Cherry:") && text.contains("Joints: 2 dado") && text.contains("Wood movement: no conflicts"), "{text}");
        assert!(scene.tags().any(|(_, t)| t.name == "Tops"));
    }

    #[test]
    fn edits_change_one_piece_and_keep_the_rest_in_step() {
        let mut recipe = parse(NIGHTSTAND).unwrap();
        // Move the bottom up and rename it: its joints and group follow the new name.
        recipe.change_part("Bottom", &serde_json::json!({ "at": [0.75, 0, 4], "name": "Lower shelf" })).unwrap();
        assert!(recipe.joints.iter().all(|j| j.part == "Lower shelf"));
        assert!(recipe.groups[0].parts.contains(&"Lower shelf".to_owned()));
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(doc.scene().joints.len(), 2);
        // A new part, a joint taken out, a part taken out with what names it.
        let shelf: PartSpec =
            serde_json::from_value(serde_json::json!({ "name": "Shelf", "material": "cherry", "size": [16.5, 14, 0.75], "at": [0.75, 0, 12] })).unwrap();
        recipe.add_part(shelf.clone(), false).unwrap();
        assert!(recipe.add_part(shelf, false).unwrap_err().contains("already a part named \"Shelf\""));
        assert_eq!(recipe.remove_joint("Lower shelf", "Right side", None), Ok(1));
        recipe.remove("Left side").unwrap();
        assert!(recipe.joints.is_empty() && !recipe.groups[0].parts.contains(&"Left side".to_owned()));
        assert!(recipe.remove("Leg").unwrap_err().contains("No part named \"Leg\""));
        assert!(recipe.change_part("Top", &serde_json::json!({ "size": "big" })).unwrap_err().contains("don't fit a part"));
        build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
    }

    /// A cabinet in 12 mm plywood, which the library (US sizes) says nobody sells.
    const METRIC: &str = r#"{
        "units": "mm",
        "parameters": [{ "name": "thick", "value": 12 }],
        "materials": [
            { "id": "ply", "library": "Pine Plywood", "stock": { "thicknesses": [18, "thick", 6, 12], "sheets": [[2440, "1220mm"]] } },
            { "id": "spruce", "name": "Spruce", "kind": "lumber", "stock": { "sections": [[48, 98], [36, 48]], "lengths": [4800, 3600] } }
        ],
        "kerf": 3,
        "parts": [{ "name": "Side", "material": "ply", "size": [371, 350, "thick"] }]
    }"#;

    #[test]
    fn a_material_is_sold_in_the_sizes_the_recipe_says() {
        let doc = build(&parse(METRIC).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
        let scene = doc.scene();
        let sold = |name: &str| &scene.materials().find(|(_, m)| m.name == name).unwrap().1.standard;
        let mm = |v: f64| v / 25.4;
        assert_eq!(sold("Pine Plywood").thicknesses, [6.0, 12.0, 18.0].map(mm), "in order, and the 12 said twice once");
        assert_eq!(sold("Pine Plywood").sheets, [(mm(2440.0), mm(1220.0))]);
        assert_eq!(sold("Spruce").sections, [(mm(48.0), mm(98.0)), (mm(36.0), mm(48.0))]);
        assert_eq!(sold("Spruce").lengths, [mm(3600.0), mm(4800.0)]);
        assert_eq!(scene.cut_settings.kerf, mm(3.0));
        // What it is for: the part has stock to come out of.
        let list = crate::cutlist::cut_list(scene);
        let plans = crate::cutplan::plan_all(scene, &list);
        assert!(plans.iter().all(|p| p.as_ref().is_some_and(|p| p.unplaced.is_empty())), "{plans:?}");

        // Left out, a material comes in what it always did.
        let plain = build(&parse(r#"{ "materials": [{ "id": "ply", "library": "Pine Plywood" }] }"#).unwrap()).unwrap();
        assert_eq!(plain.scene().materials().next().unwrap().1.standard, Standard::for_kind(MaterialKind::SheetGood));
        assert_eq!(plain.scene().cut_settings, Settings::default());
    }

    #[test]
    fn two_material_ids_can_buy_the_same_preset_in_different_sizes() {
        let mut recipe = parse(
            r#"{
            "units": "mm",
            "materials": [
                { "id": "thin", "library": "Plywood", "stock": { "thicknesses": [12] } },
                { "id": "thick", "library": "Plywood", "stock": { "thicknesses": [18] } }
            ],
            "parts": [
                { "name": "Back", "material": "thin", "size": [500, 400, 12] },
                { "name": "Side", "material": "thick", "size": [500, 400, 18], "at": [0, 0, 30] }
            ]
        }"#,
        )
        .unwrap();
        let sheets = StockSpec { sheets: Some(vec![[Length::Number(2440.0), Length::Number(1220.0)]]), ..Default::default() };
        assert!(recipe.change_stock("Plywood", &sheets).unwrap_err().contains("thin"));
        recipe.change_stock("thin", &sheets).unwrap();
        let check = |doc: &Document| {
            let scene = doc.scene();
            let list = crate::cutlist::cut_list(scene);
            assert_eq!(list.materials.len(), 2);
            assert_eq!(list.materials[0].standard.thicknesses, [12.0 / 25.4]);
            assert_eq!(list.materials[1].standard.thicknesses, [18.0 / 25.4]);
            assert_eq!(list.materials[1].standard.sheets, [(96.0, 48.0)]);
            let plans = crate::cutplan::plan_all(scene, &list);
            assert!(plans.iter().all(|p| p.as_ref().unwrap().unplaced.is_empty()), "{plans:?}");
        };
        let doc = build(&recipe).unwrap();
        check(&doc);
        check(&build(&crate::recipe_of::from_document(&doc).0).unwrap());
        let mut outer = Document::default();
        outer.add_parametric(&recipe).unwrap();
        check(&outer);
    }

    #[test]
    fn equivalent_stock_sizes_are_listed_once() {
        let recipe = parse(
            r#"{
            "units": "mm",
            "materials": [
                { "id": "ply", "library": "Plywood", "stock": {
                    "thicknesses": [12, "12mm", 12.1],
                    "sheets": [[2400, 1200], [1200, 2400], ["2400mm", "1200mm"]]
                }},
                { "id": "pine", "library": "Pine Lumber", "stock": {
                    "sections": [[12, 48], ["12mm", "48mm"]], "lengths": [2400, "2400mm"]
                }}
            ]
        }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap();
        let mut materials = doc.scene().materials();
        let ply = &materials.next().unwrap().1.standard;
        assert_eq!(ply.thicknesses.len(), 2);
        assert_eq!(ply.sheets.len(), 2);
        let pine = &materials.next().unwrap().1.standard;
        assert_eq!(pine.sections.len(), 1);
        assert_eq!(pine.lengths.len(), 1);
    }

    #[test]
    fn a_size_nothing_is_sold_in_is_refused_by_name() {
        let recipe = r#"{ "materials": [{ "id": "ply", "library": "Plywood", "stock": { "thicknesses": [0.5, 0], "sheets": [["wide", 48]] } }], "kerf": -1 }"#;
        let errors = build(&parse(recipe).unwrap()).err().expect("none of those will do");
        assert_eq!(errors.len(), 3, "each said once: {errors:?}");
        assert_eq!(errors[0], "materials[0] (ply): stock.thicknesses: a size has to be above zero.");
        assert!(errors[1].starts_with("materials[0] (ply): stock.sheets: "), "{errors:?}");
        assert!(errors[2].starts_with("kerf: "), "{errors:?}");
    }

    #[test]
    fn changing_one_list_of_sizes_leaves_the_others() {
        let mut recipe = parse(METRIC).unwrap();
        let thicker = StockSpec { thicknesses: Some(vec![Length::Text("21mm".into())]), ..Default::default() };
        // By the name it shows, as a summary says it, or by its id.
        recipe.change_stock("pine plywood", &thicker).unwrap();
        let ply = recipe.materials[0].stock.as_ref().unwrap();
        assert_eq!(ply.thicknesses, thicker.thicknesses);
        assert_eq!(ply.sheets.as_ref().map(Vec::len), Some(1), "the sheet size is still known");
        recipe.change_stock("spruce", &StockSpec { widths: Some(vec![]), ..Default::default() }).unwrap();
        assert!(recipe.materials[1].stock.as_ref().unwrap().sections.is_some());
        assert!(recipe.change_stock("oak", &thicker).unwrap_err().contains("the materials are: ply, spruce"));
        assert!(recipe.change_stock("ply", &StockSpec::default()).is_err(), "nothing said");
    }

    /// Marks written by hand, in millimeters, so the numbers divide: a recipe's lengths are in
    /// its own units and a mark's are no different.
    #[test]
    fn marks_are_built_where_the_recipe_says_in_the_units_it_says() {
        let recipe = parse(
            r#"{
                "name": "Setting out",
                "units": "mm",
                "guides": [
                    { "kind": "line", "at": [0, 254, 0], "along": [1, 0, 0] },
                    { "kind": "point", "at": [254, 254, 0] },
                    { "kind": "segment", "at": [0, 0, 0], "to": [254, 0, 0] },
                    { "kind": "dimension", "at": [0, 0, 0], "to": [254, 0, 0], "offset": [0, -50.8, 0] },
                    { "kind": "text", "at": [127, 0, 0], "offset": [0, 0, 101.6], "text": "Mortise here" }
                ]
            }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        let marks: Vec<&crate::Guide> = doc.scene().root.model.guides().map(|(_, g)| g).collect();
        assert_eq!(marks.len(), 5);
        // 254 mm is 10 inches, 50.8 is 2, 101.6 is 4.
        assert_eq!(marks[0], &crate::Guide::Line { point: DVec3::new(0.0, 10.0, 0.0), dir: DVec3::X });
        assert_eq!(marks[1], &crate::Guide::Point(DVec3::new(10.0, 10.0, 0.0)));
        assert_eq!(marks[2], &crate::Guide::Segment { a: DVec3::ZERO, b: DVec3::new(10.0, 0.0, 0.0) });
        assert_eq!(marks[3], &crate::Guide::Dimension { a: DVec3::ZERO, b: DVec3::new(10.0, 0.0, 0.0), offset: DVec3::new(0.0, -2.0, 0.0) });
        assert_eq!(marks[4], &crate::Guide::Text { at: DVec3::new(5.0, 0.0, 0.0), offset: DVec3::new(0.0, 0.0, 4.0), text: "Mortise here".into() });
    }

    /// A part's marks go on its definition, so every copy of it is marked out the same way -- a
    /// copy of a part is cut the same way, and the layout is part of how it is cut.
    #[test]
    fn a_copy_of_a_marked_part_is_marked_out_the_same_way() {
        let recipe = parse(
            r#"{
                "name": "Two rails",
                "parts": [{
                    "name": "Rail", "size": [24, 3, 0.75], "at": [0, 0, 0],
                    "copies": [{ "name": "Rail 2", "at": [0, 10, 0] }],
                    "guides": [{ "kind": "segment", "at": [3, 0, 0.75], "to": [3, 3, 0.75] }]
                }]
            }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(doc.scene().root.instances().count(), 2, "the rail and its copy");
        assert_eq!(doc.scene().guides_placed(), 2, "each one marked out");
        // Written once, in the part's own frame, and standing 10" apart in the drawing.
        let marked: Vec<DVec3> = doc
            .scene()
            .root
            .instances()
            .filter_map(|(_, i)| {
                let def = doc.scene().definition(i.definition)?;
                let (_, mark) = def.container.model.guides().next()?;
                match mark.transformed(&i.transform) {
                    crate::Guide::Segment { a, .. } => Some(a),
                    _ => None,
                }
            })
            .collect();
        assert_eq!(marked, [DVec3::new(3.0, 0.0, 0.75), DVec3::new(3.0, 10.0, 0.75)]);
    }

    /// A mark that doesn't say enough is named as the item it is, like everything else a recipe
    /// can't build, rather than taken as something else or dropped.
    #[test]
    fn a_mark_that_cant_be_made_says_which_one_and_what_it_needs() {
        let recipe = parse(
            r#"{
                "guides": [
                    { "kind": "line", "at": [0, 0, 0] },
                    { "kind": "line", "at": [0, 0, 0], "along": [0, 0, 0] },
                    { "kind": "dimension", "at": [0, 0, 0] },
                    { "kind": "text", "at": [0, 0, 0] },
                    { "kind": "arrow", "at": [0, 0, 0] },
                    { "kind": "point", "at": [1, 2, 3] }
                ]
            }"#,
        )
        .unwrap();
        let Err(problems) = build(&recipe) else { panic!("five of the six can't be made") };
        assert_eq!(
            problems,
            [
                "guides[0]: a \"line\" needs \"along\".",
                "guides[1]: \"along\" has to point somewhere.",
                "guides[2]: a \"dimension\" needs \"to\".",
                "guides[3]: a \"text\" needs \"text\".",
                "guides[4]: \"arrow\" isn't a mark. Use line, point, segment, dimension or text.",
            ]
        );
    }

    #[test]
    fn the_schema_describes_every_part_of_a_recipe() {
        let schema = schema();
        let text = schema.to_string();
        for key in ["parts", "joints", "profiles", "templates", "groups", "copies", "reference", "turn", "guides", "loose", "paint", "lines"] {
            assert!(text.contains(&format!("\"{key}\"")), "{key}");
        }
        let part = &schema["$defs"]["PartSpec"];
        assert_eq!(part["additionalProperties"], false, "unknown fields are refused, as build does");
        assert!(part["required"].as_array().unwrap().iter().any(|r| r == "size"));
        assert!(text.contains("A board, placed as a box"), "the docs come along");
    }

    #[test]
    fn a_panels_grooves_go_in_whatever_order_they_are_asked_for() {
        // A Shaker door, built as #17 built one: the panel is let into all four frame pieces.
        // Letting it into the stiles first grows it 1/4" past each rail's end -- which is what a
        // frame-and-panel door is -- so the rails have to groove it anyway.
        fn door(order: [&str; 4]) -> Recipe {
            let lets: Vec<String> =
                order.iter().map(|into| format!(r#"{{ "kind": "let_in", "part": "Panel", "into": "{into}", "options": {{ "depth": 0.25 }} }}"#)).collect();
            parse(&format!(
                r#"{{
                "materials": [{{ "id": "oak", "library": "White Oak" }}, {{ "id": "ply", "library": "Plywood" }}],
                "parts": [
                    {{ "name": "Left stile", "material": "oak", "size": [24, 2.25, 0.75], "at": [0, 0, 0], "length": "z", "width": "x" }},
                    {{ "name": "Right stile", "material": "oak", "size": [24, 2.25, 0.75], "at": [13.75, 0, 0], "length": "z", "width": "x" }},
                    {{ "name": "Bottom rail", "material": "oak", "size": [11.5, 2.25, 0.75], "at": [2.25, 0, 0], "length": "x", "width": "z" }},
                    {{ "name": "Top rail", "material": "oak", "size": [11.5, 2.25, 0.75], "at": [2.25, 0, 21.75], "length": "x", "width": "z" }},
                    {{ "name": "Panel", "material": "ply", "size": [19.5, 11.5, 0.25], "at": [2.25, 0.25, 2.25], "length": "z", "width": "x" }}
                ],
                "joints": [{}]
            }}"#,
                lets.join(", ")
            ))
            .unwrap()
        }
        // The panel's own size, smallest extent first, so its axes don't have to be guessed.
        fn panel(doc: &Document) -> [f64; 3] {
            let scene = doc.scene();
            let (_, instance) = scene.root.instances().find(|(_, i)| scene.definition(i.definition).is_some_and(|d| d.name == "Panel")).expect("the panel");
            let (lo, hi) = scene.definition_bounds(instance.definition).expect("its size");
            let mut size = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
            size.sort_by(f64::total_cmp);
            size
        }
        let stiles_first = build(&door(["Left stile", "Right stile", "Bottom rail", "Top rail"])).unwrap_or_else(|e| panic!("{e:?}"));
        let rails_first = build(&door(["Bottom rail", "Top rail", "Left stile", "Right stile"])).unwrap_or_else(|e| panic!("{e:?}"));
        for (doc, order) in [(&stiles_first, "stiles first"), (&rails_first, "rails first")] {
            assert_eq!(doc.scene().joints.len(), 4, "four grooves, {order}");
            // 1/4" into each of the four, from an 11 1/2" x 19 1/2" opening.
            let size = panel(doc);
            assert!((size[0] - 0.25).abs() < 1e-9 && (size[1] - 12.0).abs() < 1e-9 && (size[2] - 20.0).abs() < 1e-9, "{order}: {size:?}");
        }
    }

    #[test]
    fn mistakes_come_back_naming_the_item() {
        let recipe = parse(
            r#"{
            "materials": [{ "id": "oak", "library": "Oak Tree" }],
            "parts": [
                { "name": "Shelf", "material": "walnut", "size": [20, 10, 0.75], "at": [0, 0, 30] },
                { "name": "Side", "size": [30, 10, 0.75], "length": "z", "width": "y" },
                { "name": "Side", "size": [30, 10, 0.75], "length": "q", "width": "y" }
            ],
            "joints": [
                { "kind": "let_in", "part": "Shelf", "into": "Side" },
                { "kind": "glue", "part": "Shelf", "into": "Side" },
                { "kind": "dowels", "part": "Shelf", "into": "Leg" }
            ]
        }"#,
        )
        .unwrap();
        let errors = build(&recipe).err().expect("errors");
        let all = errors.join("\n");
        assert!(all.contains("materials[0] (oak): \"Oak Tree\" isn't in the library"), "{all}");
        assert!(all.contains("parts[0] (Shelf): no material \"walnut\""), "{all}");
        assert!(all.contains("parts[2] (Side): length and width are axes"), "{all}");
        assert!(all.contains("joints[0] (let_in, Shelf into Side): Shelf doesn't touch Side"), "{all}");
        assert!(all.contains("\"glue\" isn't a joint"), "{all}");
        assert!(all.contains("joints[2] (dowels, Shelf into Leg): no part named \"Leg\""), "{all}");
        assert!(parse(r#"{ "partz": [] }"#).unwrap_err().contains("unknown field `partz`"));
    }

    #[test]
    fn outlines_with_curves_and_cutouts_and_compound_turns() {
        // A 600 x 150 x 19 mm apron with a curve along its bottom edge and a hand hold; a leg
        // splayed both ways.
        let recipe = parse(
            r#"{ "units": "mm", "materials": [{ "id": "oak", "library": "Red Oak" }], "parts": [
                { "name": "Apron", "material": "oak", "size": [600, 150, 19], "at": [0, 0, 0], "length": "x", "width": "z",
                  "outline": [[0, 0], { "arc_to": [600, 0], "through": [300, 50] }, [600, 150], [0, 150]],
                  "cutouts": [[[250, 100], [350, 100], [350, 130], [250, 130]]] },
                { "name": "Leg", "material": "oak", "size": [700, 45, 45], "at": [0, 300, 0], "length": "z", "width": "x",
                  "turn": [{ "axis": "x", "degrees": 8 }, { "axis": "y", "degrees": -8 }] }
            ] }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        let scene = doc.scene();
        let apron = scene.root.instances().find(|(_, i)| scene.definition(i.definition).unwrap().name == "Apron").unwrap().1;
        let model = &scene.definition(apron.definition).unwrap().container.model;
        assert!(model.faces().count() > 20, "a curved edge of many faces");
        assert!(model.faces().any(|(_, f)| f.holes.len() == 1), "the hand hold goes through");
        // The cut list still knows each part's own size.
        let parts: Vec<[f64; 3]> =
            crate::cutlist::cut_list(doc.scene()).materials.iter().flat_map(|m| m.parts.iter().map(|p| [p.length, p.width, p.thickness])).collect();
        assert!(parts.iter().any(|s| (s[0] - 700.0 / 25.4).abs() < 1e-3 && (s[1] - 45.0 / 25.4).abs() < 1e-3), "{parts:?}");
        // Reading it back keeps the outline and the turns.
        let (read, _) = crate::recipe_of::from_document(&doc);
        let again = build(&read).unwrap_or_else(|e| panic!("{e:?}"));
        let count =
            |d: &Document| d.scene().root.instances().map(|(_, i)| d.scene().definition(i.definition).unwrap().container.model.faces().count()).sum::<usize>();
        assert_eq!(count(&again), count(&doc));
        let bad = parse(
            r#"{ "parts": [{ "name": "A", "size": [10, 4, 1], "outline": [{ "arc_to": [10, 0], "through": [5, 1] }, [10, 4], [0, 4]] },
                { "name": "B", "size": [10, 4, 1], "outline": [[0, 0], [12, 0], [0, 4]] }] }"#,
        )
        .unwrap();
        let Err(errors) = build(&bad) else { panic!("should fail") };
        let all = errors.join("\n");
        assert!(all.contains("can't start with an arc") && all.contains("goes outside its size"), "{all}");
    }

    #[test]
    fn copies_turns_profiles_references_and_an_angled_joint() {
        let recipe = parse(
            r#"{
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [
                { "name": "Post", "material": "oak", "size": [48, 3.5, 1.5], "length": "z", "width": "x" },
                { "name": "Brace", "material": "oak", "size": [20, 3.5, 1.5], "at": [2.5, 0, 20], "length": "x", "width": "z",
                  "turn": { "axis": "y", "degrees": -45 } },
                { "name": "Leg", "material": "oak", "size": [28, 1.5, 1.5], "at": [0, 30, 0], "length": "z", "width": "x",
                  "grain": "length", "cut": "quartersawn", "reference": { "face": "front", "edge": "left" },
                  "copies": [{ "name": "Leg 2", "at": [20, 30, 0], "turn": 90 }] },
                { "name": "Shelf", "material": "oak", "size": [20, 8, 0.75], "at": [40, 0, 0] }
            ],
            "profiles": [
                { "part": "Shelf", "profile": "roundover", "size": "1/4\"", "around": "top" },
                { "part": "Leg", "profile": "chamfer", "size": 0.125, "along": "length" }
            ],
            "joints": [{ "kind": "angled_mortise_and_tenon", "part": "Brace", "into": "Post" }]
        }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        let scene = doc.scene();
        assert_eq!(scene.joints.len(), 1, "the brace tenoned into the post at 45 degrees");
        assert_eq!(scene.profiles.len(), 2);
        // Two legs, one design: the copy turned and put at its corner.
        let legs: Vec<&crate::Instance> =
            scene.root.instances().map(|(_, i)| i).filter(|i| scene.definition(i.definition).is_some_and(|d| d.name == "Leg")).collect();
        assert_eq!(legs.len(), 2);
        assert_eq!(legs[0].definition, legs[1].definition, "copies of one component");
        let lo = scene.instance_box_corners(legs[1]).into_iter().reduce(DVec3::min).unwrap();
        assert!(lo.abs_diff_eq(DVec3::new(20.0, 30.0, 0.0), 1e-9), "{lo}");
        let info = &scene.definition(legs[0].definition).unwrap().part;
        assert_eq!(info.cut, Cut::QuarterSawn);
        assert!(info.reference_face.is_some() && info.reference_edge.is_some());
        assert_eq!(info.grain, Some(PartAxis::X));
        // Mistakes in the new parts are named too.
        let bad = parse(
            r#"{ "parts": [{ "name": "A", "size": [10, 4, 1], "reference": { "face": "sideways" }, "turn": { "axis": "w", "degrees": 5 } }],
            "profiles": [{ "part": "A", "profile": "bead", "size": 0.25, "around": "top" }, { "part": "B", "profile": "cove", "size": 0.25 }] }"#,
        )
        .unwrap();
        let all = build(&bad).err().expect("errors").join(
            "
",
        );
        assert!(
            all.contains("turn axis \"w\"")
                && all.contains("reference face \"sideways\"")
                && all.contains("\"bead\" isn't a profile")
                && all.contains("no part named \"B\""),
            "{all}"
        );
    }

    #[test]
    fn templates_and_millimeters() {
        let recipe = parse(
            r#"{
            "units": "mm",
            "materials": [{ "id": "oak", "library": "White Oak" }],
            "templates": [{ "kind": "table", "name": "Hall table", "at": [1000, 0, 0], "wood": "oak", "sizes": { "width": 900, "depth": 400 } }]
        }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        let (lo, hi) = doc.scene().bounds().unwrap();
        assert!((lo.x - 1000.0 / 25.4).abs() < 1e-6, "{lo}");
        assert!((hi.x - lo.x - 900.0 / 25.4).abs() < 1e-6, "900 mm wide: {}", hi.x - lo.x);
        assert!(doc.scene().joints.len() >= 8, "the table's mortises and tenons");
        let bad = parse(r#"{ "templates": [{ "kind": "table", "sizes": { "colour": 3 } }] }"#).unwrap();
        assert!(build(&bad).err().expect("an error")[0].contains("Table has no size \"colour\""));
    }

    #[test]
    fn a_recipe_chooses_its_loose_tenons_and_where_they_go() {
        // The reporter's Festool DF 500: a 6 x 40 tenon, the depths set to stops it has, and the
        // mortises laid out from the reference edge rather than spread for us (#16).
        let recipe = parse(
            r#"{
            "units": "mm",
            "materials": [{ "id": "oak", "library": "White Oak" }],
            "parts": [
                { "name": "Side", "material": "oak", "size": [762, 286, 19], "at": [0, 0, 0], "length": "z", "width": "y" },
                { "name": "Shelf", "material": "oak", "size": [508, 286, 19], "at": [19, 0, 305], "length": "x", "width": "y" }
            ],
            "joints": [{ "kind": "loose_tenons", "part": "Shelf", "into": "Side",
                         "options": { "tenon": "6x40", "count": 3, "face_depth": 12, "end_depth": 28, "offset": 40, "spacing": 100 } }]
        }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        let joint = &doc.scene().joints[0];
        assert!(joint.detail.contains("3 x 6 x 20 x 40 mm loose tenon"), "{}", joint.detail);
        assert!(joint.detail.contains("12mm deep in the face") && joint.detail.contains("28mm in the end"), "{}", joint.detail);
        // Read back, the recipe says the same thing rather than the sizes we'd have guessed.
        let (read, _notes) = crate::recipe_of::from_document(&doc);
        let options = &read.joints[0].options;
        assert_eq!(options.get("tenon").and_then(|v| v.as_str()), Some("6x40"));
        for (key, inches) in [("face_depth", 12.0 / 25.4), ("end_depth", 28.0 / 25.4), ("offset", 40.0 / 25.4), ("spacing", 100.0 / 25.4)] {
            let back = options.get(key).and_then(serde_json::Value::as_f64).unwrap_or_else(|| panic!("{key} comes back: {options:?}"));
            assert!((back - inches).abs() < 0.01, "{key}: {back} vs {inches}");
        }
        let bad = parse(
            r#"{ "materials": [{ "id": "oak", "library": "White Oak" }],
                 "parts": [{ "name": "Side", "material": "oak", "size": [30, 11.25, 0.75], "at": [0, 0, 0], "length": "z", "width": "y" },
                           { "name": "Shelf", "material": "oak", "size": [20, 11.25, 0.75], "at": [0.75, 0, 12], "length": "x", "width": "y" }],
                 "joints": [{ "kind": "loose_tenons", "part": "Shelf", "into": "Side", "options": { "tenon": "7x45" } }] }"#,
        )
        .unwrap();
        assert!(build(&bad).err().expect("an error")[0].contains("isn't a loose tenon size"), "{:?}", build(&bad).err());
    }

    #[test]
    fn a_joiners_own_depth_stops_and_a_center_each() {
        // The machine's stops instead of arithmetic: 3/4" stock leaves room for 12 mm in the
        // face, and a DF 500's 28 mm takes the rest of a 40 mm tenon. Mortises placed one by
        // one, too, for a layout that isn't a spacing at all (#16).
        let door = |options: &str| {
            parse(&format!(
                r#"{{
                "units": "mm",
                "materials": [{{ "id": "oak", "library": "White Oak" }}],
                "parts": [
                    {{ "name": "Side", "material": "oak", "size": [762, 286, 19], "at": [0, 0, 0], "length": "z", "width": "y" }},
                    {{ "name": "Shelf", "material": "oak", "size": [508, 286, 19], "at": [19, 0, 305], "length": "x", "width": "y" }}
                ],
                "joints": [{{ "kind": "loose_tenons", "part": "Shelf", "into": "Side", "options": {{ "tenon": "6x40", {options} }} }}]
            }}"#
            ))
            .unwrap()
        };
        let doc = build(&door(r#""stops": [12, 15, 20, 25, 28]"#)).unwrap_or_else(|e| panic!("{e:?}"));
        let detail = doc.scene().joints[0].detail.clone();
        assert!(detail.contains("12mm deep in the face") && detail.contains("28mm in the end"), "{detail}");
        // A center each: three mortises where they were asked for, and the count follows them.
        let doc = build(&door(r#""centers": [40, 140, 240]"#)).unwrap_or_else(|e| panic!("{e:?}"));
        let detail = doc.scene().joints[0].detail.clone();
        assert!(detail.starts_with("3 x 6 x 20 x 40 mm loose tenon"), "{detail}");
        let (read, _notes) = crate::recipe_of::from_document(&doc);
        let back = read.joints[0].options.get("centers").and_then(|v| v.as_array()).expect("the centers come back").clone();
        let back: Vec<f64> = back.iter().filter_map(serde_json::Value::as_f64).collect();
        for (had, got) in [40.0, 140.0, 240.0].iter().zip(&back) {
            assert!((got - had / 25.4).abs() < 0.01, "{back:?}");
        }
        // Stops that can't hold the tenon between them, and a mortise off the end of the joint.
        assert!(build(&door(r#""stops": [6, 8]"#)).err().expect("an error")[0].contains("hold the tenon"));
        assert!(build(&door(r#""centers": [40, 900]"#)).err().expect("an error")[0].contains("off the end of the joint"));
    }

    #[test]
    fn a_recipe_works_its_sizes_out_from_named_numbers() {
        // The shape of a parametric component (#9): one number changes the piece. The panel is
        // the opening, the stiles stay as wide as they are, and the shelves follow the height.
        let door = |width: &str| {
            parse(&format!(
                r#"{{
                "parameters": [
                    {{ "name": "width", "value": {width} }},
                    {{ "name": "height", "value": 24 }},
                    {{ "name": "stile", "value": 2.25 }},
                    {{ "name": "stock", "value": "3/4\"" }},
                    {{ "name": "opening", "value": "width - 2*stile" }}
                ],
                "materials": [{{ "id": "oak", "library": "White Oak" }}],
                "parts": [
                    {{ "name": "Left stile", "called": "Stile", "material": "oak", "size": ["height", "stile", "stock"], "at": [0, 0, 0], "length": "z", "width": "x" }},
                    {{ "name": "Right stile", "called": "Stile", "material": "oak", "size": ["height", "stile", "stock"], "at": ["width - stile", 0, 0], "length": "z", "width": "x" }},
                    {{ "name": "Panel", "material": "oak", "size": ["height - 2*stile", "opening", 0.25], "at": ["stile", 0.25, "stile"], "length": "z", "width": "x" }}
                ]
            }}"#
            ))
            .unwrap()
        };
        let built = |width: &str| {
            let doc = build(&door(width)).unwrap_or_else(|e| panic!("{e:?}"));
            let (lo, hi) = doc.scene().bounds().expect("geometry");
            (hi.x - lo.x, summary(&doc))
        };
        let (wide, summary) = built("16");
        assert!((wide - 16.0).abs() < 1e-9, "16\" wide: {wide}");
        assert!(summary.contains("Stile x2 (24\" x 2 1/4\" x 3/4\")"), "{summary}");
        assert!(summary.contains("Panel x1 (19 1/2\" x 11 1/2\" x 1/4\")"), "the opening, worked out: {summary}");
        // One number, and every part that reads it follows.
        let (wide, summary) = built("30");
        assert!((wide - 30.0).abs() < 1e-9, "30\" wide: {wide}");
        assert!(summary.contains("Panel x1 (25 1/2\" x 19 1/2\" x 1/4\")"), "the cut list says the long way first: {summary}");
        assert!(summary.contains("Stile x2 (24\" x 2 1/4\" x 3/4\")"), "the stiles stay put: {summary}");
    }

    #[test]
    fn a_count_follows_the_parameters_too() {
        // "A shelf every foot" and "two doors over 24 inches": the rules people actually have.
        // In a count a bare number is a count, so a length inside one says its unit (#9).
        let cabinet = |height: &str| {
            parse(&format!(
                r#"{{
                "parameters": [{{ "name": "height", "value": {height} }}, {{ "name": "rise", "value": 12 }}],
                "materials": [{{ "id": "oak", "library": "White Oak" }}],
                "templates": [{{ "kind": "cabinet", "name": "Case", "wood": "oak",
                                "sizes": {{ "height": "height", "width": 30, "depth": 12, "shelves": "floor(height / rise) - 1" }} }}]
            }}"#
            ))
            .unwrap()
        };
        let shelves = |height: &str| {
            let doc = build(&cabinet(height)).unwrap_or_else(|e| panic!("{e:?}"));
            let scene = doc.scene();
            // Every part the case is made of, counted by name.
            scene
                .root
                .instances()
                .filter_map(|(_, i)| scene.definition(i.definition))
                .flat_map(|d| d.container.instances().filter_map(|(_, i)| scene.definition(i.definition)))
                .filter(|d| d.name == "Shelf")
                .count()
        };
        assert_eq!(shelves("36"), 2, "three feet, a shelf a foot, less the top");
        assert_eq!(shelves("60"), 4, "five feet");
        // A joint's count can follow them as well, and a length in one keeps its unit.
        let recipe = parse(
            r#"{
            "parameters": [{ "name": "wide", "value": 11.25 }],
            "materials": [{ "id": "oak", "library": "White Oak" }],
            "parts": [
                { "name": "Side", "material": "oak", "size": [30, "wide", 0.75], "at": [0, 0, 0], "length": "z", "width": "y" },
                { "name": "Shelf", "material": "oak", "size": [20, "wide", 0.75], "at": [0.75, 0, 12], "length": "x", "width": "y" }
            ],
            "joints": [{ "kind": "dowels", "part": "Shelf", "into": "Side",
                         "options": { "count": "floor(wide / 76mm)", "depth": "wide / 16" } }]
        }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        let joint = &doc.scene().joints[0];
        assert!(joint.detail.starts_with("3 x"), "11 1/4\" over 76mm is three dowels: {}", joint.detail);
        assert!(joint.detail.contains("11/16\" deep"), "11 1/4 / 16: {}", joint.detail);
    }

    #[test]
    fn a_sum_in_an_option_that_cant_be_worked_out_says_so() {
        let recipe = parse(
            r#"{
            "materials": [{ "id": "oak", "library": "White Oak" }],
            "parts": [
                { "name": "Side", "material": "oak", "size": [30, 11.25, 0.75], "at": [0, 0, 0], "length": "z", "width": "y" },
                { "name": "Shelf", "material": "oak", "size": [20, 11.25, 0.75], "at": [0.75, 0, 12], "length": "x", "width": "y" }
            ],
            "joints": [{ "kind": "dowels", "part": "Shelf", "into": "Side", "options": { "count": "wide / 2" } }]
        }"#,
        )
        .unwrap();
        let said = build(&recipe).err().unwrap_or_default().join(" | ");
        assert!(said.contains("joints[0]") && said.contains("count is there is no parameter \"wide\""), "{said}");
    }

    #[test]
    fn a_named_number_that_cant_be_worked_out_says_which_one() {
        let bad = |parameters: &str| {
            let recipe = parse(&format!(
                r#"{{ "parameters": {parameters}, "materials": [{{ "id": "oak", "library": "White Oak" }}],
                     "parts": [{{ "name": "Shelf", "material": "oak", "size": ["wide", 10, 0.75], "at": [0, 0, 0] }}] }}"#
            ))
            .unwrap();
            build(&recipe).err().unwrap_or_default().join(" | ")
        };
        assert!(bad(r#"[{ "name": "wide", "value": "deep * 2" }]"#).contains("no parameter \"deep\""), "a name nobody has");
        assert!(bad(r#"[{ "name": "wide", "value": "high" }, { "name": "high", "value": "wide" }]"#).contains("read each other"), "a knot");
        assert!(bad(r#"[{ "name": "wide", "value": 10 }, { "name": "wide", "value": 20 }]"#).contains("two parameters called"), "the same name twice");
        assert!(bad(r#"[{ "name": "wi de", "value": 10 }]"#).contains("letters, digits and underscores"), "a name with a space");
        assert!(bad(r#"[{ "name": "wide", "value": 10, "choices": [12, 18, 24] }]"#).contains("isn't one of its choices"), "off the list");
    }

    #[test]
    fn a_door_is_a_template_of_its_own() {
        // A door to hang on something that isn't a WoodSketch cabinet (#17): its own sizes, in
        // the style and joint asked for.
        let recipe = parse(
            r#"{
            "materials": [{ "id": "oak", "library": "White Oak" }],
            "templates": [{ "kind": "door", "name": "Left door", "wood": "oak",
                            "sizes": { "width": 18, "height": 30, "stile": 2, "rail": 2.5, "joints": "Dowels" } }]
        }"#,
        )
        .unwrap();
        let doc = build(&recipe).unwrap_or_else(|e| panic!("{e:?}"));
        let (lo, hi) = doc.scene().bounds().unwrap();
        assert!((hi.x - lo.x - 18.0).abs() < 1e-9 && (hi.z - lo.z - 30.0).abs() < 1e-9, "18 x 30: {lo} {hi}");
        let frame = summary(&doc);
        assert!(frame.contains("Door stile x2") && frame.contains("Door rail x2") && frame.contains("Door panel x1"), "{frame}");
        assert!(frame.contains("4 dowels") && frame.contains("4 groove"), "dowelled frame, panel in grooves: {frame}");
        // A slab door is one board, and then the frame sizes don't apply.
        let slab = parse(r#"{ "templates": [{ "kind": "door", "sizes": { "style": "Slab", "width": 18, "height": 30 } }] }"#).unwrap();
        let doc = build(&slab).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(doc.scene().joints.len(), 0);
        let one_board = summary(&doc);
        assert!(one_board.contains("Door x1"), "{one_board}");
        let bad = parse(r#"{ "templates": [{ "kind": "door", "sizes": { "stile": 0.5 } }] }"#).unwrap();
        assert!(build(&bad).err().expect("an error")[0].contains("Stiles and rails must be at least 1 1/2\""));
    }
}

#[cfg(test)]
mod guide {
    /// Every example in the agents' guide builds, with no wood movement warnings.
    #[test]
    fn the_guides_examples_build() {
        let guide = include_str!("../../../docs/AGENTS.md");
        let mut summaries = Vec::new();
        let mut rest = guide;
        while let Some(at) = rest.find("```json") {
            let after = &rest[at + "```json".len()..];
            let example = &after[..after.find("```").expect("a block that closes")];
            let doc = super::build(&super::parse(example).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
            summaries.push(super::summary(&doc));
            rest = &after[example.len()..];
        }
        assert_eq!(summaries.len(), 5, "the nightstand, the panel worked out from parameters, the metric shelf, the component, and the door");
        assert!(summaries[0].contains("Joints: 2 dado, 2 notch"), "{}", summaries[0]);
        assert!(summaries[1].contains("Panel x1 (25 1/2\" x 19 1/2\" x 1/4\")"), "worked out from the parameters: {}", summaries[1]);
        assert!(summaries[2].contains("Shelf x1"), "the shelf in 12 mm plywood: {}", summaries[2]);
        // The parametric component: both its parts come out 24" long because its own `width` says
        // so, which is the point of it being a component rather than two loose boards. Alike, so
        // the cut list puts them on one row.
        assert!(summaries[3].contains("Shelf/Top x2 (24\" x 11 1/4\" x 3/4\")"), "built from the component's numbers: {}", summaries[3]);
        assert!(summaries[4].contains("Joints: 4 loose tenons, 4 groove"), "{}", summaries[4]);
        assert!(summaries.iter().all(|s| s.contains("Wood movement: no conflicts")), "{summaries:?}");
    }
}
