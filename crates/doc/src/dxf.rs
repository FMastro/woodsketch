//! Reading DXF drawings: a plan from a client, or a shop drawing somebody else made.
//!
//! What's read: the linework a plan is made of -- `LINE`, `LWPOLYLINE`, `POLYLINE` (with its
//! `VERTEX` list), `ARC` and `CIRCLE`, with the bulges on a polyline's segments read as the arcs
//! they are -- and `3DFACE`, which is how a 3D model arrives. Each layer becomes a group tagged
//! with the layer's name, which is SketchUp's "Import Layers as Groups" and the only sensible
//! answer here, since a tag in WoodSketch goes on a group rather than on raw geometry.
//!
//! **What a plan says about itself comes too**: its `TEXT` and `MTEXT` as notes and its linear
//! `DIMENSION`s as the marks they are, which is what turns a plan from a shape into a drawing
//! somebody can read. They go in as [`Guide`]s, which [`crate::skp`] already reads SketchUp's own
//! into, so there was nothing to build but DXF's way of saying it: formatting that has to come
//! out of a paragraph before the words can be read, and a rotated dimension, which measures along
//! its own angle rather than between its points and so can only be taken where the two agree.
//!
//! **A block becomes a component and each insert of it an instance**, which is where a real plan
//! keeps every symbol it repeats: a door, a window, a WC. That is not a translation so much as a
//! recognition -- a definition placed many times is what both formats already mean -- and it is
//! what takes an architectural plan from arriving as its walls and little else to arriving whole.
//! The block's own base point is where an insert puts it, so the geometry is moved onto it and the
//! component's origin is its own corner rather than wherever it happened to sit in the file.
//! A block's contents are one group and the layers *inside* it are not kept: the insert's own
//! layer is what the placement is tagged with, which is the rule AutoCAD itself follows for
//! anything drawn on layer 0 inside a block.
//!
//! The linework is drawn through [`Model::add_line`] and its neighbours rather than pushed
//! straight in, which is what makes an imported plan usable instead of merely visible: a closed
//! outline arrives as a face that can be pushed into a part, and a line crossing another splits
//! it, exactly as if it had been drawn with the Line tool.
//!
//! **Units come from the file where it says and from the app where it doesn't**, the same rule as
//! [`crate::obj`] and for the same reason. `$INSUNITS` in the header names them, and a drawing
//! written without it (or marked unitless, which plenty are) is read in whatever the app is
//! showing. Unlike OBJ there is no guessing about which way is up: DXF is Z up as WoodSketch is,
//! so a plan arrives lying on the ground where it belongs.
//!
//! **DWG is deliberately not here.** It is the same request and a different job: the format is
//! undocumented, and every open reader of it (GNU LibreDWG, libdxfrw) is GPL, which WoodSketch
//! cannot link against while it ships under MIT or Apache-2.0 -- see `docs/BACKLOG.md`. Every CAD
//! program writes DXF, so the way in for a DWG is to save it as one.

use std::collections::BTreeMap;

use glam::{DAffine3, DVec3};

use crate::curves::{self, ARC_SEGMENTS, CIRCLE_SEGMENTS};
use crate::export::ExportUnits;
use crate::{Container, Definition, DefinitionId, DefinitionKind, EPS, Guide, Instance, Model, Scene};

/// The most rows or the most columns one insert is read as. One insert can stand for a grid of
/// its block, and a count read out of a file that says something daft would otherwise be built:
/// a plan repeats a symbol a few dozen times at the very outside.
const MOST_PLACED: usize = 1024;

/// How far from its own angle a rotated dimension's two points may lie and still be read as a
/// measurement between them: a tenth of a degree, which is far more than the rounding in a file
/// written to four decimals and far less than any diagonal somebody meant to draw.
const ALONG_ENOUGH: f64 = 0.999_998_476;

/// A DXF file read into a scene: a group per layer, at the top level.
#[derive(Debug)]
pub struct Imported {
    pub scene: Scene,
    /// The entity types in the file that nothing here reads, counted by name. Said out loud
    /// rather than dropped in silence: somebody whose plan came in missing its dimensions should
    /// be told that, not left to notice.
    pub skipped: BTreeMap<String, usize>,
}

/// One DXF group code and its value, as the file writes them: the code on its own line, the value
/// on the next.
type Pair = (i32, String);

/// Read `dxf` as a drawing. `name` is used for geometry on no named layer.
pub fn read(dxf: &str, name: &str, units: ExportUnits) -> Imported {
    let pairs = pairs(dxf);
    // Inches per unit of the file. `ExportUnits::scale` is the other direction (inches out to
    // millimeters), so the app's own answer is its reciprocal.
    let per_unit = header_units(&pairs).unwrap_or(1.0 / units.scale());
    let mut build = Build { scene: Scene::default(), per_unit, blocks: blocks(&pairs), made: BTreeMap::new(), inside: Vec::new(), skipped: BTreeMap::new() };
    let mut layers: Vec<(String, Part)> = Vec::new();
    for (kind, body) in entities(&pairs) {
        let on = layer_of(&body);
        let at = match layers.iter().position(|(layer, _)| *layer == on) {
            Some(at) => at,
            None => {
                layers.push((on, Part::default()));
                layers.len() - 1
            }
        };
        if !build.draw(&kind, &body, &mut layers[at].1) {
            *build.skipped.entry(kind).or_default() += 1;
        }
    }
    for (layer, part) in layers {
        if part.is_empty() {
            continue;
        }
        // A tag per layer, so the drawing comes apart the way it was drawn. Geometry on DXF's own
        // default layer ("0") is the file's unsorted remainder rather than a layer anybody named,
        // so it goes in under the file's name and carries no tag.
        let named = !layer.is_empty() && layer != "0";
        let tag = named.then(|| build.scene.add_tag(layer.clone()));
        let definition = build.scene.add_definition(Definition {
            name: if named { layer } else { name.to_owned() },
            kind: DefinitionKind::Group,
            container: part.finish(),
            part: Default::default(),
            template: None,
            parametric: None,
            hardware: None,
            image: None,
            moves: false,
        });
        build.scene.root.add_instance(Instance { definition, transform: DAffine3::IDENTITY, tag, material: None, hidden: false, locked: false });
    }
    Imported { scene: build.scene, skipped: build.skipped }
}

/// The file as group code and value pairs. A code that isn't a number ends the reading: the rest
/// of such a file cannot be trusted to line up, and half a drawing read confidently is worse than
/// a short one.
fn pairs(dxf: &str) -> Vec<Pair> {
    let mut lines = dxf.lines();
    let mut pairs = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        let Ok(code) = code.trim().parse::<i32>() else { break };
        pairs.push((code, value.trim().to_owned()));
    }
    pairs
}

/// Inches per file unit, where `$INSUNITS` says. `None` where the header doesn't say or says
/// unitless, which is both an answer plenty of programs give and the reason the app's own units
/// are the fall-back rather than a guess at millimeters.
fn header_units(pairs: &[Pair]) -> Option<f64> {
    let at = pairs.iter().position(|(code, value)| *code == 9 && value == "$INSUNITS")?;
    let said: i32 = pairs[at + 1..].iter().find(|(code, _)| *code == 70)?.1.parse().ok()?;
    match said {
        1 => Some(1.0),
        2 => Some(12.0),
        3 => Some(63_360.0),
        4 => Some(1.0 / 25.4),
        5 => Some(1.0 / 2.54),
        6 => Some(1_000.0 / 25.4),
        7 => Some(1_000_000.0 / 25.4),
        // 0 is "unitless", and 8 and up are the small ones nobody draws furniture in.
        _ => None,
    }
}

/// Every entity in the ENTITIES section, as its type and the pairs under it.
fn entities(pairs: &[Pair]) -> Vec<(String, Vec<Pair>)> {
    gather_polylines(records(pairs, "ENTITIES"))
}

/// Every `0`-record in the named section, as its type and the pairs under it. ENTITIES and BLOCKS
/// are written the same way -- a type, then its pairs, until the next type -- which is what lets
/// one walk read both and a block's contents be read by exactly the code that reads a drawing's.
fn records(pairs: &[Pair], section: &str) -> Vec<(String, Vec<Pair>)> {
    let mut found = Vec::new();
    let mut inside = false;
    let mut current: Option<(String, Vec<Pair>)> = None;
    let mut at = 0;
    while at < pairs.len() {
        let (code, value) = (&pairs[at].0, pairs[at].1.as_str());
        if *code == 0 {
            // A new entity, or the end of them: either way the one being gathered is finished.
            if let Some(entity) = current.take() {
                found.push(entity);
            }
            match value {
                "SECTION" => inside = pairs.get(at + 1).is_some_and(|(code, name)| *code == 2 && name == section),
                "ENDSEC" | "EOF" => inside = false,
                // A polyline's vertices are entities in their own right, gathered into it below.
                _ if inside => current = Some((value.to_owned(), Vec::new())),
                _ => {}
            }
        } else if let Some((_, body)) = &mut current {
            body.push(pairs[at].clone());
        }
        at += 1;
    }
    if let Some(entity) = current {
        found.push(entity);
    }
    found
}

/// One block: where its own origin sits, and what is drawn in it.
#[derive(Clone, Debug, Default)]
struct Block {
    base: DVec3,
    drawn: Vec<(String, Vec<Pair>)>,
}

/// The BLOCKS section, by name. Read whether or not anything inserts them, since which blocks are
/// wanted isn't known until the entities have been walked -- but turned into components only on
/// demand, which is what keeps a file's layout blocks (`*Model_Space` and its like, never
/// inserted by anything) out of the drawing.
fn blocks(pairs: &[Pair]) -> BTreeMap<String, Block> {
    let mut found: BTreeMap<String, Block> = BTreeMap::new();
    let mut open: Option<(String, Block)> = None;
    let shut = |open: &mut Option<(String, Block)>, found: &mut BTreeMap<String, Block>| {
        if let Some((name, mut block)) = open.take() {
            block.drawn = gather_polylines(std::mem::take(&mut block.drawn));
            found.insert(name, block);
        }
    };
    for (kind, body) in records(pairs, "BLOCKS") {
        match kind.as_str() {
            "BLOCK" => {
                shut(&mut open, &mut found);
                open = Some((word(&body, 2).unwrap_or_default(), Block { base: point(&body, 0).unwrap_or(DVec3::ZERO), drawn: Vec::new() }));
            }
            "ENDBLK" => shut(&mut open, &mut found),
            _ => {
                if let Some((_, block)) = &mut open {
                    block.drawn.push((kind, body));
                }
            }
        }
    }
    shut(&mut open, &mut found);
    found
}

/// Fold each `VERTEX` into the `POLYLINE` it belongs to, so the old-style polyline is one entity
/// like the lightweight one. `SEQEND` closes the run and is not itself anything.
fn gather_polylines(found: Vec<(String, Vec<Pair>)>) -> Vec<(String, Vec<Pair>)> {
    let mut out: Vec<(String, Vec<Pair>)> = Vec::new();
    let mut open = false;
    for (kind, body) in found {
        match kind.as_str() {
            "POLYLINE" => {
                open = true;
                out.push((kind, body));
            }
            "VERTEX" if open => {
                if let Some((_, into)) = out.last_mut() {
                    // Marked so the reader can tell one vertex's numbers from the next's.
                    into.push((-1, String::new()));
                    into.extend(body);
                }
            }
            // The end of a run of vertices, or of an insert's attributes. Punctuation either
            // way, so it is dropped rather than counted as something nothing could read.
            "SEQEND" => open = false,
            _ => {
                open = false;
                out.push((kind, body));
            }
        }
    }
    out
}

/// The layer an entity is on (code 8), empty where it doesn't say.
fn layer_of(body: &[Pair]) -> String {
    body.iter().find(|(code, _)| *code == 8).map_or_else(String::new, |(_, name)| name.clone())
}

/// The first value of `code`, as it is written.
fn word(body: &[Pair], code: i32) -> Option<String> {
    body.iter().find(|(at, _)| *at == code).map(|(_, value)| value.clone())
}

/// The first value of `code`, as a number.
fn number(body: &[Pair], code: i32) -> Option<f64> {
    body.iter().find(|(at, _)| *at == code)?.1.parse().ok()
}

/// A point from the `n`th group of coordinate codes (10/20/30 is the first, 11/21/31 the second).
fn point(body: &[Pair], n: i32) -> Option<DVec3> {
    let x = number(body, 10 + n)?;
    let y = number(body, 20 + n)?;
    Some(DVec3::new(x, y, number(body, 30 + n).unwrap_or(0.0)))
}

/// A DXF code that is followed by a setting and ended by a semicolon (a font, a height, a width,
/// a colour, tracking, an oblique angle, an alignment, paragraph settings, a stacked fraction).
/// The rest of the switches (`\L`, `\O`, `\K` and their lower-case opposites) carry nothing.
const SETTINGS: [char; 11] = ['f', 'F', 'H', 'W', 'C', 'c', 'T', 'Q', 'A', 'p', 'S'];

/// `+00B0` after a `\U`, as the character it stands for. The cursor is left on whatever follows,
/// so a code that isn't one is passed over rather than eaten.
fn code_point(rest: &mut std::iter::Peekable<std::str::Chars>) -> Option<char> {
    if rest.peek() != Some(&'+') {
        return None;
    }
    let mut digits = rest.clone();
    digits.next();
    let hex: String = digits.by_ref().take(4).collect();
    let found = char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?;
    *rest = digits;
    Some(found)
}

/// A DXF string as it reads on the page: the three characters AutoCAD has always written as
/// `%%` codes, and the `\U+` escapes a modern file uses for everything else.
///
/// `%%o` and `%%u` turn overlining and underlining on and off, which a note has no room for, so
/// they come out. A doubled `%%%` is how a literal percent is written.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '%' if rest.peek() == Some(&'%') => {
                rest.next();
                match rest.next() {
                    Some('d' | 'D') => out.push('\u{b0}'),
                    Some('c' | 'C') => out.push('\u{2300}'),
                    Some('p' | 'P') => out.push('\u{b1}'),
                    Some('%') => out.push('%'),
                    // `o` and `u`, and anything else nobody writes: the switch goes, the text stays.
                    Some(_) | None => {}
                }
            }
            '\\' if rest.peek() == Some(&'U') => {
                let mut after = rest.clone();
                after.next();
                match code_point(&mut after) {
                    Some(found) => {
                        out.push(found);
                        rest = after;
                    }
                    None => out.push('\\'),
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// `MTEXT`'s string with its formatting read past: the words as they read on the page.
///
/// DXF writes a paragraph as one string with everything inline -- `\P` between paragraphs, braces
/// round a run, and a backslash code for each thing that can change, most of them ended by a
/// semicolon. None of it has anywhere to go in a note, so it is taken out rather than shown: a
/// plan whose text arrived as `{\fArial|b0|i0;\C1;Kitchen}` would be worse than one with no text
/// at all. A stacked fraction keeps its numbers and loses its marks, so `\S1/2;` reads as `1/2`.
fn unformatted(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '\\' => match rest.next() {
                Some('P') => out.push('\n'),
                Some('~') => out.push('\u{a0}'),
                Some(c @ ('\\' | '{' | '}')) => out.push(c),
                Some('U') => {
                    if let Some(found) = code_point(&mut rest) {
                        out.push(found);
                    }
                }
                Some('S') => {
                    // The numbers of a stacked fraction, with the `^`, `/` or `#` between them
                    // left as it stands: `1/2` reads as itself and `1^2` as `12`, which is what
                    // a fraction with no bar says.
                    for c in rest.by_ref() {
                        match c {
                            ';' => break,
                            '^' => {}
                            c => out.push(c),
                        }
                    }
                }
                Some(code) if SETTINGS.contains(&code) => {
                    for c in rest.by_ref() {
                        if c == ';' {
                            break;
                        }
                    }
                }
                // `\L`, `\O`, `\K` and anything else: the switch alone, carrying nothing.
                Some(_) | None => {}
            },
            // The braces group a run that a setting applies to, and say nothing themselves.
            '{' | '}' => {}
            c => out.push(c),
        }
    }
    plain(out.trim())
}

/// Which way an entity's own plane faces (codes 210/220/230), +Z where it doesn't say, which is
/// every plan drawn the usual way up.
fn facing(body: &[Pair]) -> DVec3 {
    let normal = DVec3::new(number(body, 210).unwrap_or(0.0), number(body, 220).unwrap_or(0.0), number(body, 230).unwrap_or(1.0));
    if normal.length() > EPS { normal.normalize() } else { DVec3::Z }
}

/// One group's worth of a drawing as it is read: what is drawn in it, and what is placed in it.
#[derive(Default)]
struct Part {
    model: Model,
    placed: Vec<Instance>,
}

impl Part {
    /// Nothing drawn, nothing marked out and nothing placed, so there is no group worth making.
    /// A part holding only placements is not empty: a layer of nothing but doors is a layer of
    /// doors. Nor is one holding only guides -- a plan keeps its dimensions and its notes on
    /// layers of their own, which is the whole reason they can be put away, and a layer of
    /// nothing but dimensions dropped for having no lines in it would take them with it.
    fn is_empty(&self) -> bool {
        self.model.edges().next().is_none() && self.model.faces().next().is_none() && self.model.guides().next().is_none() && self.placed.is_empty()
    }

    /// The container this becomes. `Container`'s own fields are private, so this is the way in,
    /// as [`crate::obj`] does it.
    fn finish(self) -> Container {
        let mut container = Container::default();
        container.model = self.model;
        for instance in self.placed {
            container.add_instance(instance);
        }
        container
    }
}

/// A drawing as it is being read: the scene it is going into, the blocks it can place, and which
/// of them have been made into components already.
struct Build {
    scene: Scene,
    per_unit: f64,
    blocks: BTreeMap<String, Block>,
    /// The component each block became, made once however many inserts name it. `None` is an
    /// answer too: a block the file doesn't have, or holds nothing this reader can draw.
    made: BTreeMap<String, Option<DefinitionId>>,
    /// The blocks being read, so one that inserts itself is refused rather than followed.
    inside: Vec<String>,
    skipped: BTreeMap<String, usize>,
}

impl Build {
    /// Read one entity into `into`. False where nothing here knows the type, so the caller can
    /// count it and the window can say what was left behind.
    fn draw(&mut self, kind: &str, body: &[Pair], into: &mut Part) -> bool {
        let per_unit = self.per_unit;
        match kind {
            "LINE" => {
                if let (Some(a), Some(b)) = (point(body, 0), point(body, 1)) {
                    into.line(a * per_unit, b * per_unit);
                }
                true
            }
            "CIRCLE" => {
                if let (Some(center), Some(radius)) = (point(body, 0), number(body, 40)) {
                    into.model.draw_circle(center * per_unit, facing(body), radius * per_unit, CIRCLE_SEGMENTS);
                }
                true
            }
            "ARC" => {
                into.arc(body, per_unit);
                true
            }
            "LWPOLYLINE" => {
                into.lwpolyline(body, per_unit);
                true
            }
            "POLYLINE" => {
                into.polyline(body, per_unit);
                true
            }
            "3DFACE" => {
                into.face(body, per_unit);
                true
            }
            "TEXT" => {
                into.text(body, per_unit);
                true
            }
            "MTEXT" => {
                into.mtext(body, per_unit);
                true
            }
            "DIMENSION" => into.dimension(body, per_unit),
            // `MINSERT` is the same entity with the grid it stands for filled in, and is read by
            // the same code because `INSERT` carries those fields too.
            "INSERT" | "MINSERT" => self.insert(body, into),
            _ => false,
        }
    }

    /// A placed block: where it goes, how it is turned and scaled, and the rows and columns of it
    /// that one insert can stand for. False where there is no such block to place, which is a
    /// loss worth saying rather than a placement worth inventing.
    ///
    /// Which way the insert's own plane faces (210/220/230) is not read, so a symbol written
    /// against a flipped axis arrives the right way round rather than mirrored -- see
    /// `docs/BACKLOG.md`. Every plan drawn the usual way up is unaffected.
    fn insert(&mut self, body: &[Pair], into: &mut Part) -> bool {
        let Some(name) = word(body, 2) else { return false };
        let Some(definition) = self.block(&name) else { return false };
        let at = point(body, 0).unwrap_or(DVec3::ZERO) * self.per_unit;
        // A scale of nothing would collapse the placement to a point, so it is read as unscaled:
        // plenty of writers put a zero where they mean they never set one.
        let scaled = |said: Option<f64>| said.filter(|s| s.abs() > EPS).unwrap_or(1.0);
        let scale = DVec3::new(scaled(number(body, 41)), scaled(number(body, 42)), scaled(number(body, 43)));
        let turning = DAffine3::from_rotation_z(number(body, 50).unwrap_or(0.0).to_radians());
        let count = |said: Option<f64>| (said.unwrap_or(1.0).max(1.0) as usize).min(MOST_PLACED);
        let (columns, rows) = (count(number(body, 70)), count(number(body, 71)));
        let (across, up) = (number(body, 44).unwrap_or(0.0) * self.per_unit, number(body, 45).unwrap_or(0.0) * self.per_unit);
        for row in 0..rows {
            for column in 0..columns {
                // The grid is laid out the way the symbol is turned, so a row of windows along a
                // wall at an angle runs along that wall rather than along the drawing's own red.
                let step = turning.transform_vector3(DVec3::new(across * column as f64, up * row as f64, 0.0));
                let transform = DAffine3::from_translation(at + step) * turning * DAffine3::from_scale(scale);
                into.placed.push(Instance { definition, transform, tag: None, material: None, hidden: false, locked: false });
            }
        }
        true
    }

    /// The component a block becomes, made once however many inserts name it.
    fn block(&mut self, name: &str) -> Option<DefinitionId> {
        if let Some(made) = self.made.get(name) {
            return *made;
        }
        // A block holding an insert of itself describes a drawing of no finite size, so it is
        // refused where it closes the loop rather than followed until the stack runs out.
        if self.inside.iter().any(|open| open == name) {
            return None;
        }
        let Some(block) = self.blocks.get(name).cloned() else {
            self.made.insert(name.to_owned(), None);
            return None;
        };
        self.inside.push(name.to_owned());
        let mut part = Part::default();
        for (kind, body) in &block.drawn {
            if !self.draw(kind, body, &mut part) {
                *self.skipped.entry(kind.clone()).or_default() += 1;
            }
        }
        self.inside.pop();
        // The block's base point is the spot an insert puts down, so the geometry is moved onto
        // it: the component's own origin is its corner rather than wherever it sat in the file.
        let base = block.base * self.per_unit;
        if base.length() > EPS {
            let drawn: Vec<_> = part.model.vertices().map(|(id, _)| id).collect();
            part.model.translate_vertices(drawn, -base);
            for instance in &mut part.placed {
                instance.transform.translation -= base;
            }
        }
        let made = (!part.is_empty()).then(|| {
            self.scene.add_definition(Definition {
                name: name.to_owned(),
                kind: DefinitionKind::Component,
                container: part.finish(),
                part: Default::default(),
                template: None,
                parametric: None,
                hardware: None,
                image: None,
                moves: false,
            })
        });
        self.made.insert(name.to_owned(), made);
        made
    }
}

impl Part {
    fn line(&mut self, a: DVec3, b: DVec3) {
        if (b - a).length() > EPS {
            self.model.add_line(a, b);
        }
    }

    /// An arc, written as its center, radius and the angles it runs between, counter-clockwise
    /// looking down its own plane's normal.
    fn arc(&mut self, body: &[Pair], per_unit: f64) {
        let (Some(center), Some(radius)) = (point(body, 0), number(body, 40)) else { return };
        let (from, to) = (number(body, 50).unwrap_or(0.0), number(body, 51).unwrap_or(0.0));
        if radius <= EPS {
            return;
        }
        let normal = facing(body);
        let (across, up) = curves::plane_axes(normal);
        let at = |degrees: f64| {
            let turn = degrees.to_radians();
            center * per_unit + (across * turn.cos() + up * turn.sin()) * radius * per_unit
        };
        // DXF writes the end angle as the one you reach going counter-clockwise, so an arc
        // through zero has an end smaller than its start and sweeps the long way round to it.
        let sweep = {
            let span = (to - from).rem_euclid(360.0);
            if span <= EPS { 360.0 } else { span }
        };
        let points = curves::sweep_points(center * per_unit, at(from), normal, sweep.to_radians(), ARC_SEGMENTS);
        self.model.draw_polyline(&points, normal);
    }

    /// The lightweight polyline: its vertices in one run of 10/20 pairs, each with an optional
    /// bulge (42) saying the segment after it is an arc.
    fn lwpolyline(&mut self, body: &[Pair], per_unit: f64) {
        let z = number(body, 38).unwrap_or(0.0);
        let mut points = Vec::new();
        let mut bulges = Vec::new();
        let mut bulge = 0.0;
        for (code, value) in body {
            match code {
                10 => {
                    if !points.is_empty() {
                        bulges.push(std::mem::take(&mut bulge));
                    }
                    points.push(DVec3::new(value.parse().unwrap_or(0.0), 0.0, z));
                }
                20 => {
                    if let (Some(last), Ok(y)) = (points.last_mut(), value.parse()) {
                        last.y = y;
                    }
                }
                42 => bulge = value.parse().unwrap_or(0.0),
                _ => {}
            }
        }
        bulges.push(bulge);
        let closed = number(body, 70).unwrap_or(0.0) as i32 & 1 == 1;
        self.run(&points, &bulges, closed, facing(body), per_unit);
    }

    /// The old-style polyline, whose vertices arrived as entities of their own and were gathered
    /// into it by [`gather_polylines`], each marked with a -1 pair.
    fn polyline(&mut self, body: &[Pair], per_unit: f64) {
        let closed = number(body, 70).unwrap_or(0.0) as i32 & 1 == 1;
        let mut points = Vec::new();
        let mut bulges = Vec::new();
        for vertex in body.split(|(code, _)| *code == -1).skip(1) {
            if let Some(p) = point(vertex, 0) {
                points.push(p);
                bulges.push(number(vertex, 42).unwrap_or(0.0));
            }
        }
        self.run(&points, &bulges, closed, facing(body), per_unit);
    }

    /// Draw a polyline's points, turning each bulged segment into the arc it stands for. A closed
    /// one comes back round, so an outline arrives as something that can be pushed into a part.
    fn run(&mut self, points: &[DVec3], bulges: &[f64], closed: bool, normal: DVec3, per_unit: f64) {
        if points.len() < 2 {
            return;
        }
        let points: Vec<DVec3> = points.iter().map(|p| *p * per_unit).collect();
        let mut drawn: Vec<DVec3> = Vec::new();
        let last = if closed { points.len() } else { points.len() - 1 };
        for i in 0..last {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            let bulge = bulges.get(i).copied().unwrap_or(0.0);
            if bulge.abs() > EPS && (b - a).length() > EPS {
                // DXF's bulge is the tangent of a quarter of the arc's angle, which over a half
                // chord is exactly the height of the bulge that `arc_points` asks for.
                let sagitta = bulge.abs() * (b - a).length() * 0.5;
                let side = normal.cross(b - a) * if bulge < 0.0 { -1.0 } else { 1.0 };
                let arc = curves::arc_points(a, b, normal, sagitta, side, ARC_SEGMENTS);
                drawn.pop();
                drawn.extend(arc);
            } else {
                if drawn.is_empty() {
                    drawn.push(a);
                }
                drawn.push(b);
            }
        }
        if closed {
            // The loop above came back round to where it started, and `draw_polygon` closes the
            // outline itself and refuses one whose points aren't distinct -- so the point it
            // came back to has to go, or the whole outline is dropped and nothing is drawn.
            while drawn.len() > 1 && drawn[0].distance(drawn[drawn.len() - 1]) <= EPS {
                drawn.pop();
            }
            self.model.draw_polygon(&drawn, normal);
        } else {
            self.model.draw_polyline(&drawn, normal);
        }
    }

    /// A 3D face: three or four corners, the fourth repeated where it is a triangle.
    /// A line of text (`TEXT`), as the note it is.
    ///
    /// Its height, rotation and justification are read past: a WoodSketch note is drawn at a size
    /// the reader picks rather than at a size in the drawing, so there is nowhere for any of them
    /// to go. Where the text is justified anything but the default, DXF puts the point it is
    /// actually set against in 11/21/31 and leaves 10/20/30 as it was, so that is the one to take.
    fn text(&mut self, body: &[Pair], per_unit: f64) {
        let Some(words) = word(body, 1) else { return };
        let words = plain(&words);
        if words.is_empty() {
            return;
        }
        let justified = number(body, 72).unwrap_or(0.0) != 0.0 || number(body, 73).unwrap_or(0.0) != 0.0;
        let at = justified.then(|| point(body, 1)).flatten().or_else(|| point(body, 0));
        let Some(at) = at else { return };
        self.model.add_guide(Guide::Text { at: at * per_unit, offset: DVec3::ZERO, text: words });
    }

    /// A paragraph of text (`MTEXT`), as one note.
    ///
    /// The words arrive split across a run of 3s and a final 1, each at most 250 characters, so
    /// they are put back together in the order the file wrote them before anything is made of
    /// them. Its wrapping width (41) is read past with its height, for the same reason as
    /// [`Part::text`].
    fn mtext(&mut self, body: &[Pair], per_unit: f64) {
        let mut words = String::new();
        for (code, value) in body {
            if *code == 3 || *code == 1 {
                words.push_str(value);
            }
        }
        let words = unformatted(&words);
        if words.is_empty() {
            return;
        }
        let Some(at) = point(body, 0) else { return };
        self.model.add_guide(Guide::Text { at: at * per_unit, offset: DVec3::ZERO, text: words });
    }

    /// A linear dimension (`DIMENSION`), as the mark it is: the two points it measures between,
    /// and how far off them its line is drawn.
    ///
    /// False where it is a dimension there is no mark for, so the caller counts it and the window
    /// says so rather than the plan quietly arriving short. Angular, radial, diameter and ordinate
    /// dimensions are four of those. The fifth is subtler and is the reason this cannot simply
    /// take every linear one: a **rotated** dimension measures along its own angle rather than
    /// between its points, so one drawn across a diagonal says the horizontal distance and not the
    /// slope. A WoodSketch dimension always measures between its two points -- deliberately, so it
    /// stays right when the drawing changes -- so reading that one in would mean writing the number
    /// down, which is the one thing it will not do. Where the points already lie along the angle,
    /// which is every horizontal dimension of a horizontal pair of points, the two agree and it is
    /// taken.
    fn dimension(&mut self, body: &[Pair], per_unit: f64) -> bool {
        // 0 rotated, horizontal or vertical; 1 aligned. The bits above those three say it carries
        // a block and where its text was dragged to, neither of which changes what it measures.
        #[allow(clippy::cast_possible_truncation)]
        let kind = number(body, 70).unwrap_or(0.0) as i64 & 7;
        if kind != 0 && kind != 1 {
            return false;
        }
        let (Some(a), Some(b), Some(on_line)) = (point(body, 3), point(body, 4), point(body, 0)) else {
            return false;
        };
        let span = b - a;
        if span.length() <= EPS {
            return false;
        }
        let dir = span.normalize();
        if kind == 0 {
            let turn = number(body, 50).unwrap_or(0.0).to_radians();
            let along = DVec3::new(turn.cos(), turn.sin(), 0.0);
            if dir.dot(along).abs() < ALONG_ENOUGH {
                return false;
            }
        }
        let (a, b, on_line) = (a * per_unit, b * per_unit, on_line * per_unit);
        // Where the dimension line is drawn, as a vector off the line being measured: square to
        // it, since that is the only part of it a WoodSketch dimension has anywhere to keep.
        let across = on_line - a;
        self.model.add_guide(Guide::Dimension { a, b, offset: across - across.dot(dir) * dir });
        true
    }

    fn face(&mut self, body: &[Pair], per_unit: f64) {
        let mut corners: Vec<DVec3> = (0..4).filter_map(|n| point(body, n)).map(|p| p * per_unit).collect();
        corners.dedup();
        while corners.len() > 1 && corners.first() == corners.last() {
            corners.pop();
        }
        if corners.len() >= 3 {
            let normal = crate::model::newell_normal(&corners);
            if normal.length() > EPS {
                self.model.draw_polygon(&corners, normal.normalize());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A DXF written by hand, as a plan arrives: the header, then the entities, nothing else. A
    /// real file carries tables and a blocks section too, which the reader walks past.
    fn file(entities: &str) -> String {
        format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n")
    }

    fn inches(entities: &str) -> Imported {
        read(&file(entities), "plan", ExportUnits::Inches)
    }

    /// A DXF with a blocks section as well, which is how a real plan keeps every symbol it
    /// repeats and the shape an architectural plan actually arrives in.
    fn with_blocks(blocks: &str, entities: &str) -> Imported {
        let text = format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n0\nENDSEC\n\
             0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n\
             0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"
        );
        read(&text, "plan", ExportUnits::Inches)
    }

    /// A block of `name` whose own origin is `base`, holding `drawn`.
    fn block(name: &str, base: (f64, f64), drawn: &str) -> String {
        format!("0\nBLOCK\n8\n0\n2\n{name}\n70\n0\n10\n{}\n20\n{}\n30\n0.0\n{drawn}0\nENDBLK\n8\n0\n", base.0, base.1)
    }

    /// An insert of `name` on `layer` at `at`, with whatever else the placement says.
    fn insert(name: &str, layer: &str, at: (f64, f64), extra: &str) -> String {
        format!("0\nINSERT\n8\n{layer}\n2\n{name}\n10\n{}\n20\n{}\n30\n0.0\n{extra}", at.0, at.1)
    }

    /// Something to draw in a block: a closed 3 by 1 outline, so it can be measured and has a
    /// corner at (3, 0) to follow through a placement.
    const PANEL: &str = "0\nLWPOLYLINE\n8\n0\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n3.0\n20\n0.0\n10\n3.0\n20\n1.0\n10\n0.0\n20\n1.0\n";

    /// The container a named group or component became.
    fn named<'a>(imported: &'a Imported, name: &str) -> &'a Container {
        imported
            .scene
            .definitions()
            .find(|(_, d)| d.name == name)
            .map(|(_, d)| &d.container)
            .unwrap_or_else(|| panic!("nothing called {name}: {:?}", imported.scene.definitions().map(|(_, d)| d.name.clone()).collect::<Vec<_>>()))
    }

    /// Where each of a container's placements puts its definition down, in reading order.
    fn placements(container: &Container) -> Vec<DVec3> {
        let mut at: Vec<DVec3> = container.instances().map(|(_, i)| i.transform.translation).collect();
        at.sort_by(|a, b| a.to_array().partial_cmp(&b.to_array()).expect("no NaN"));
        at
    }

    /// Only one group is made, so these read the whole drawing's geometry.
    fn only(imported: &Imported) -> &Model {
        let (_, instance) = imported.scene.root.instances().next().expect("a group");
        &imported.scene.definition(instance.definition).expect("its definition").container.model
    }

    /// The straight lines a plan is mostly made of, and the two round things.
    #[test]
    fn the_entities_a_plan_is_drawn_with() {
        let plan = inches(
            "0\nLINE\n8\nWALLS\n10\n0.0\n20\n0.0\n30\n0.0\n11\n10.0\n21\n0.0\n31\n0.0\n\
             0\nCIRCLE\n8\nWALLS\n10\n5.0\n20\n5.0\n40\n2.0\n\
             0\nARC\n8\nWALLS\n10\n0.0\n20\n0.0\n40\n4.0\n50\n0.0\n51\n90.0\n",
        );
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        let model = only(&plan);
        // The line itself, the circle as its segments, and a quarter of an arc as its own.
        assert!(model.edges().count() >= 1 + CIRCLE_SEGMENTS as usize + ARC_SEGMENTS as usize, "{}", model.edges().count());
        // The circle closed, so it is a face somebody can push into a part.
        assert!(model.faces().next().is_some(), "a closed circle makes a face");
        // The arc runs a quarter turn of a 4" radius, so it reaches (0,4) from (4,0).
        let points: Vec<DVec3> = model.vertices().map(|(_, p)| p).collect();
        assert!(points.iter().any(|p| (*p - DVec3::new(0.0, 4.0, 0.0)).length() < 1e-9), "the arc ends where its end angle says");
    }

    /// The whole point of reading the linework through the Line tool's own machinery: a closed
    /// outline arrives as a face, which is what makes an imported plan something to build from
    /// rather than a picture to trace over.
    #[test]
    fn a_closed_outline_arrives_as_a_face_to_push() {
        let plan = inches("0\nLWPOLYLINE\n8\nSLAB\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n12.0\n20\n0.0\n10\n12.0\n20\n8.0\n10\n0.0\n20\n8.0\n");
        let model = only(&plan);
        let face = model.faces().next().expect("the outline closed into a face");
        assert_eq!(model.face(face.0).expect("it").outer.len(), 4, "four corners, not a fan of triangles");
        let (lo, hi) = model.bounds().expect("it has a size");
        assert!((hi - lo - DVec3::new(12.0, 8.0, 0.0)).length() < 1e-9, "{lo:?} {hi:?}");
    }

    /// The old-style polyline, whose vertices are separate entities. This is the shape WoodSketch
    /// writes itself, so it is also the one most likely to arrive from a shop.
    #[test]
    fn an_old_style_polyline_gathers_its_own_vertices() {
        let plan = inches(
            "0\nPOLYLINE\n8\nOUTLINE\n70\n1\n\
             0\nVERTEX\n8\nOUTLINE\n10\n0.0\n20\n0.0\n\
             0\nVERTEX\n8\nOUTLINE\n10\n6.0\n20\n0.0\n\
             0\nVERTEX\n8\nOUTLINE\n10\n6.0\n20\n6.0\n\
             0\nVERTEX\n8\nOUTLINE\n10\n0.0\n20\n6.0\n\
             0\nSEQEND\n8\nOUTLINE\n",
        );
        assert!(plan.skipped.is_empty(), "a VERTEX is part of its polyline, not an unknown entity: {:?}", plan.skipped);
        let model = only(&plan);
        assert!(model.faces().next().is_some(), "closed, so it makes a face");
        let (lo, hi) = model.bounds().expect("a size");
        assert!((hi - lo - DVec3::new(6.0, 6.0, 0.0)).length() < 1e-9, "{lo:?} {hi:?}");
    }

    /// A bulge says the segment after it is an arc, as the tangent of a quarter of its angle. A
    /// bulge of 1 is a half circle, which is the one worth checking because it is the only value
    /// whose answer can be worked out by hand.
    #[test]
    fn a_bulged_segment_is_the_arc_it_stands_for() {
        let plan = inches("0\nLWPOLYLINE\n8\nEDGE\n90\n2\n10\n0.0\n20\n0.0\n42\n1.0\n10\n10.0\n20\n0.0\n");
        let model = only(&plan);
        let (lo, hi) = model.bounds().expect("a size");
        // A half circle on a 10" chord reaches 5" out, and no further.
        assert!((hi.x - lo.x - 10.0).abs() < 1e-9, "the chord is still 10 wide: {lo:?} {hi:?}");
        assert!((hi.y - lo.y - 5.0).abs() < 0.05, "and it bulges a radius out: {lo:?} {hi:?}");
        // A straight segment is still straight, so the bulge is read and not assumed.
        let straight = inches("0\nLWPOLYLINE\n8\nEDGE\n90\n2\n10\n0.0\n20\n0.0\n10\n10.0\n20\n0.0\n");
        let (lo, hi) = only(&straight).bounds().expect("a size");
        assert!((hi.y - lo.y).abs() < 1e-9, "no bulge, no arc: {lo:?} {hi:?}");
    }

    /// Units are the file's where it says and the app's where it doesn't, which is the same rule
    /// as OBJ and for the same reason: a number with no unit beside it is not a length.
    #[test]
    fn units_come_from_the_file_where_it_says_and_the_app_where_it_doesnt() {
        let line = "0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n25.4\n21\n0.0\n";
        let said = |insunits: &str| {
            let text = format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{insunits}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{line}0\nENDSEC\n0\nEOF\n");
            let imported = read(&text, "plan", ExportUnits::Inches);
            let (lo, hi) = only(&imported).bounds().expect("a size");
            hi.x - lo.x
        };
        assert!((said("4") - 1.0).abs() < 1e-9, "25.4 millimeters is an inch");
        assert!((said("1") - 25.4).abs() < 1e-9, "25.4 inches is 25.4 inches");
        assert!((said("2") - 25.4 * 12.0).abs() < 1e-6, "and 25.4 feet is longer still");
        // Unitless, which plenty of programs write, falls back to what the app is showing.
        assert!((said("0") - 25.4).abs() < 1e-9, "unitless is read in the app's own units");
        let (lo, hi) = only(&read(&file(line), "plan", ExportUnits::Millimeters)).bounds().expect("a size");
        assert!((hi.x - lo.x - 1.0).abs() < 1e-9, "no header at all, and the app is in millimeters");
    }

    /// A layer becomes a group with a tag of its own, so the plan comes apart the way it was
    /// drawn. DXF's default layer is the unsorted remainder rather than a layer anybody named.
    #[test]
    fn every_layer_becomes_a_group_with_its_own_tag() {
        let plan = inches(
            "0\nLINE\n8\nWALLS\n10\n0.0\n20\n0.0\n11\n10.0\n21\n0.0\n\
             0\nLINE\n8\nDOORS\n10\n0.0\n20\n5.0\n11\n3.0\n21\n5.0\n\
             0\nLINE\n8\n0\n10\n0.0\n20\n9.0\n11\n1.0\n21\n9.0\n",
        );
        let named: Vec<(String, Option<String>)> = plan
            .scene
            .root
            .instances()
            .map(|(_, i)| {
                let name = plan.scene.definition(i.definition).expect("it").name.clone();
                (name, i.tag.and_then(|t| plan.scene.tag(t)).map(|t| t.name.clone()))
            })
            .collect();
        assert!(named.contains(&("WALLS".to_owned(), Some("WALLS".to_owned()))), "{named:?}");
        assert!(named.contains(&("DOORS".to_owned(), Some("DOORS".to_owned()))), "{named:?}");
        assert!(named.contains(&("plan".to_owned(), None)), "layer 0 takes the file's name and no tag: {named:?}");
    }

    /// What the reader has no answer for is counted and said, not dropped. Somebody whose plan
    /// came in without its dimensions should be told that rather than left to notice.
    #[test]
    fn an_entity_nothing_reads_is_counted_rather_than_dropped() {
        let plan = inches(
            "0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n1.0\n21\n0.0\n\
             0\nSPLINE\n8\nCURVES\n10\n0.0\n20\n0.0\n\
             0\nSPLINE\n8\nCURVES\n10\n1.0\n20\n0.0\n\
             0\nELLIPSE\n8\nCURVES\n10\n0.0\n20\n0.0\n\
             0\nDIMENSION\n8\nDIMS\n10\n0.0\n20\n0.0\n\
             0\nMTEXT\n8\nNOTES\n10\n0.0\n20\n0.0\n1\nSEE SHEET 2\n",
        );
        assert_eq!(plan.skipped.get("SPLINE"), Some(&2));
        assert_eq!(plan.skipped.get("ELLIPSE"), Some(&1));
        // A dimension with no points to measure between is not a dimension, however it is typed.
        assert_eq!(plan.skipped.get("DIMENSION"), Some(&1));
        assert_eq!(plan.skipped.get("LINE"), None, "what it does read is not counted as missed");
        assert_eq!(plan.skipped.get("MTEXT"), None, "nor is a note");
    }

    /// A 3D model arrives as 3DFACE, three or four corners at a time, the fourth repeated where
    /// it is a triangle.
    #[test]
    fn a_3d_model_arrives_as_its_faces() {
        let plan = inches(
            "0\n3DFACE\n8\nSHELL\n10\n0.0\n20\n0.0\n30\n0.0\n11\n4.0\n21\n0.0\n31\n0.0\n12\n4.0\n22\n3.0\n32\n0.0\n13\n0.0\n23\n3.0\n33\n0.0\n\
             0\n3DFACE\n8\nSHELL\n10\n0.0\n20\n0.0\n30\n0.0\n11\n4.0\n21\n0.0\n31\n0.0\n12\n4.0\n22\n3.0\n32\n0.0\n13\n4.0\n23\n3.0\n33\n0.0\n",
        );
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        let model = only(&plan);
        assert!(model.faces().next().is_some(), "the quad is a face");
        let (lo, hi) = model.bounds().expect("a size");
        assert!((hi - lo - DVec3::new(4.0, 3.0, 0.0)).length() < 1e-9, "{lo:?} {hi:?}");
    }

    /// WoodSketch writes DXF already, so the strongest thing to check is that it can read its
    /// own: a cut part written out and read back has to come back the size it went out, on the
    /// layers it was written on. Reader and writer are the two halves of one format, and this is
    /// the test that holds them to the same reading of it.
    #[test]
    fn what_woodsketch_writes_it_reads_back() {
        let doc = crate::recipe::build(
            &crate::recipe::parse(
                r#"{ "materials": [{ "id": "ply", "library": "Plywood" }],
                "parts": [{ "name": "Side", "material": "ply", "size": [30, 12, 0.75], "at": [0, 0, 0], "length": "x", "width": "y" }] }"#,
            )
            .unwrap(),
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let parts = crate::flat::flat_parts(doc.scene());
        let written = crate::flat::to_dxf(&parts, ExportUnits::Inches);
        let back = read(&written, "Side", ExportUnits::Inches);

        // The outline came back, on the layer it was written on and tagged with it.
        let groups: Vec<String> = back.scene.root.instances().map(|(_, i)| back.scene.definition(i.definition).expect("it").name.clone()).collect();
        assert!(groups.iter().any(|g| g == "OUTLINE"), "{groups:?}");

        let outline = back
            .scene
            .root
            .instances()
            .find(|(_, i)| back.scene.definition(i.definition).expect("it").name == "OUTLINE")
            .map(|(_, i)| &back.scene.definition(i.definition).expect("it").container.model)
            .expect("the outline layer");
        let (lo, hi) = outline.bounds().expect("a size");
        // 30 by 12, as it was cut, however the writer laid it out on the sheet.
        assert!((hi.x - lo.x - 30.0).abs() < 1e-6 && (hi.y - lo.y - 12.0).abs() < 1e-6, "{lo:?} {hi:?}");
        assert!(outline.faces().next().is_some(), "a closed outline, so it reads back as a face");

        // The part's label is text rather than geometry, and comes back as the note it is: one
        // a part, nothing counted as missing.
        assert!(back.skipped.is_empty(), "nothing lost reading our own writing back: {:?}", back.skipped);
        let labels: usize = back.scene.definitions().map(|(_, d)| d.container.model.guides().filter(|(_, g)| matches!(g, Guide::Text { .. })).count()).sum();
        assert_eq!(labels, parts.len(), "one label a part, all read");
    }

    /// The gap this was all for: a plan keeps every symbol it repeats in a block and places it
    /// with inserts, so a plan read without them arrives as its walls and little else. A block is
    /// a component and an insert is one of it, which is what both formats already mean.
    #[test]
    fn a_block_arrives_as_a_component_and_each_insert_as_one_of_it() {
        let plan = with_blocks(
            &block("DOOR", (0.0, 0.0), PANEL),
            &format!("{}{}", insert("DOOR", "DOORS", (10.0, 0.0), ""), insert("DOOR", "DOORS", (20.0, 5.0), "")),
        );
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);

        // One definition for the symbol however many times it is placed, which is the whole point
        // of a component: two doors are two placements of one door, not two doors' worth of
        // geometry. A group drawn twice is what a cut list and a renderer both count once.
        let doors: Vec<_> = plan.scene.definitions().filter(|(_, d)| d.name == "DOOR").collect();
        assert_eq!(doors.len(), 1, "one block, one definition");
        assert_eq!(doors[0].1.kind, DefinitionKind::Component, "a symbol repeated is a component, not a group");
        assert!(doors[0].1.container.model.faces().next().is_some(), "the block's own outline came in with it");

        // Both placements are in the group of the layer the inserts are on, pointing at it.
        let on_layer = named(&plan, "DOORS");
        assert_eq!(placements(on_layer), vec![DVec3::new(10.0, 0.0, 0.0), DVec3::new(20.0, 5.0, 0.0)]);
        assert!(on_layer.instances().all(|(_, i)| i.definition == doors[0].0), "both are of the one door");

        // And the layer still carries its tag, so the doors put away with the rest of the layer.
        let tagged = plan
            .scene
            .root
            .instances()
            .find(|(_, i)| plan.scene.definition(i.definition).expect("it").name == "DOORS")
            .and_then(|(_, i)| i.tag)
            .and_then(|t| plan.scene.tag(t))
            .map(|t| t.name.clone());
        assert_eq!(tagged.as_deref(), Some("DOORS"), "a layer of nothing but placements is still a tagged layer");
    }

    /// An insert is a placement, so everything a placement can say has to arrive with it: where it
    /// goes, which way it is turned, and how big it is drawn. A corner followed through all three
    /// is the one assertion that holds the whole transform rather than a third of it.
    #[test]
    fn an_insert_turns_and_scales_the_block_it_places() {
        let plan = with_blocks(&block("SINK", (0.0, 0.0), PANEL), &insert("SINK", "FIXTURES", (10.0, 0.0), "41\n2.0\n42\n2.0\n50\n90.0\n"));
        let (_, placed) = named(&plan, "FIXTURES").instances().next().expect("the sink is placed");
        // The panel's far corner is (3, 0): twice as big is (6, 0), turned a quarter is (0, 6),
        // and put down at (10, 0) that is (10, 6).
        let corner = placed.transform.transform_point3(DVec3::new(3.0, 0.0, 0.0));
        assert!((corner - DVec3::new(10.0, 6.0, 0.0)).length() < 1e-9, "{corner:?}");
        // A scale of nothing is a placement collapsed to a point, so it is read as unscaled.
        let none = with_blocks(&block("SINK", (0.0, 0.0), PANEL), &insert("SINK", "FIXTURES", (0.0, 0.0), "41\n0.0\n42\n0.0\n"));
        let (_, placed) = named(&none, "FIXTURES").instances().next().expect("still placed");
        let corner = placed.transform.transform_point3(DVec3::new(3.0, 0.0, 0.0));
        assert!((corner - DVec3::new(3.0, 0.0, 0.0)).length() < 1e-9, "a zero scale is no scale at all: {corner:?}");
    }

    /// One insert can stand for a grid of its block, which is how a run of windows along a wall or
    /// a row of studs is written. The grid is laid out the way the symbol is turned, so a row
    /// along a wall at an angle runs along that wall.
    #[test]
    fn one_insert_can_stand_for_a_grid_of_its_block() {
        let plan = with_blocks(&block("STUD", (0.0, 0.0), PANEL), &insert("STUD", "FRAMING", (0.0, 0.0), "70\n3\n71\n2\n44\n5.0\n45\n4.0\n"));
        assert_eq!(
            placements(named(&plan, "FRAMING")),
            vec![
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(0.0, 4.0, 0.0),
                DVec3::new(5.0, 0.0, 0.0),
                DVec3::new(5.0, 4.0, 0.0),
                DVec3::new(10.0, 0.0, 0.0),
                DVec3::new(10.0, 4.0, 0.0)
            ],
            "three columns 5 apart, two rows 4 apart"
        );
        // Turned a quarter, the columns run up the green instead of along the red.
        let turned = with_blocks(&block("STUD", (0.0, 0.0), PANEL), &insert("STUD", "FRAMING", (0.0, 0.0), "70\n2\n44\n5.0\n50\n90.0\n"));
        let along = placements(named(&turned, "FRAMING"));
        assert!(along.iter().any(|p| (*p - DVec3::new(0.0, 5.0, 0.0)).length() < 1e-9), "{along:?}");
    }

    /// A block's own base point is the spot an insert puts down, so a symbol drawn out in the
    /// corner of the file still lands where the plan says it goes rather than that far away again.
    #[test]
    fn a_block_is_placed_by_its_own_base_point() {
        let plan = with_blocks(&block("MARK", (3.0, 0.0), PANEL), &insert("MARK", "NOTES", (10.0, 0.0), ""));
        // The component's geometry is moved onto its base point, so its own origin is its corner.
        let (lo, hi) = named(&plan, "MARK").model.bounds().expect("a size");
        assert!((lo.x + 3.0).abs() < 1e-9 && hi.x.abs() < 1e-9, "the base point is the origin now: {lo:?} {hi:?}");
        // And in the drawing it stands where the insert says, measured from that same point.
        let (_, placed) = named(&plan, "NOTES").instances().next().expect("placed");
        let corner = placed.transform.transform_point3(DVec3::new(-3.0, 0.0, 0.0));
        assert!((corner - DVec3::new(7.0, 0.0, 0.0)).length() < 1e-9, "{corner:?}");
    }

    /// A block holds blocks of its own: a door leaf and its swing inside a door, a window inside a
    /// bay of them. Each comes in as what it is, nested as it was drawn.
    #[test]
    fn a_block_inside_a_block_comes_in_as_one_inside_the_other() {
        let plan = with_blocks(
            &format!("{}{}", block("LEAF", (0.0, 0.0), PANEL), block("DOOR", (0.0, 0.0), &insert("LEAF", "0", (2.0, 0.0), ""))),
            &insert("DOOR", "DOORS", (10.0, 10.0), ""),
        );
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert_eq!(placements(named(&plan, "DOORS")), vec![DVec3::new(10.0, 10.0, 0.0)], "the door is placed in the drawing");
        assert_eq!(placements(named(&plan, "DOOR")), vec![DVec3::new(2.0, 0.0, 0.0)], "and the leaf inside the door");
        assert!(named(&plan, "LEAF").model.faces().next().is_some(), "the leaf is where the geometry actually is");
    }

    /// A block holding an insert of itself describes a drawing of no finite size. It is refused
    /// where it closes the loop rather than followed until the stack runs out, and what the file
    /// does say is still read.
    #[test]
    fn a_block_that_inserts_itself_is_refused_rather_than_followed() {
        let plan =
            with_blocks(&block("LOOP", (0.0, 0.0), &format!("{PANEL}{}", insert("LOOP", "0", (1.0, 0.0), ""))), &insert("LOOP", "SYMBOLS", (0.0, 0.0), ""));
        assert_eq!(placements(named(&plan, "SYMBOLS")), vec![DVec3::ZERO], "the outer placement is fine");
        assert!(named(&plan, "LOOP").model.faces().next().is_some(), "and what it does draw came in");
        assert_eq!(plan.skipped.get("INSERT"), Some(&1), "the one that closed the loop is said, not dropped");
    }

    /// An insert of a block the file hasn't got, and an insert of one holding nothing this reader
    /// can draw. Both are a symbol that didn't arrive, so both are counted and named rather than
    /// passed off as placed.
    #[test]
    fn an_insert_that_places_nothing_is_counted_rather_than_dropped() {
        let missing = with_blocks("", &insert("GHOST", "DOORS", (0.0, 0.0), ""));
        assert_eq!(missing.skipped.get("INSERT"), Some(&1));
        assert_eq!(missing.scene.root.instances().count(), 0, "no group for a layer that got nothing");

        let hollow = with_blocks(&block("CURVY", (0.0, 0.0), "0\nSPLINE\n8\n0\n10\n0.0\n20\n0.0\n"), &insert("CURVY", "DOORS", (0.0, 0.0), ""));
        assert_eq!(hollow.skipped.get("SPLINE"), Some(&1), "what was inside it is said");
        assert_eq!(hollow.skipped.get("INSERT"), Some(&1), "and so is the placement that came to nothing");

        // But a block holding only a label is a symbol, not nothing: a plan's WC, its north
        // arrow and its room names are often exactly that, and dropping them would be the very
        // loss this counts.
        let wordy = with_blocks(&block("LABEL", (0.0, 0.0), "0\nTEXT\n8\n0\n10\n0.0\n20\n0.0\n1\nWC\n"), &insert("LABEL", "NOTES", (0.0, 0.0), ""));
        assert!(wordy.skipped.is_empty(), "nothing lost: {:?}", wordy.skipped);
        assert_eq!(wordy.scene.root.instances().count(), 1, "the layer it was placed on");
    }

    /// Nothing worth reading, and nothing invented: an empty file, a file that is not one at all,
    /// and a file whose pairs stop lining up part way through.
    #[test]
    fn a_file_with_nothing_in_it_makes_nothing() {
        for text in ["", "not a dxf at all", "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n"] {
            let imported = read(text, "plan", ExportUnits::Inches);
            assert_eq!(imported.scene.root.instances().count(), 0, "{text:?}");
        }
        // Half a file: what was read before the pairs stopped lining up is kept, and the rest is
        // not guessed at.
        let cut = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n5.0\n21\n0.0\n0\nLINE\n8\n0\n10\nnot-a-code";
        let imported = read(cut, "plan", ExportUnits::Inches);
        assert_eq!(imported.scene.root.instances().count(), 1, "the line that did read is kept");
    }

    #[test]
    fn a_plans_notes_come_in_as_the_text_they_are() {
        let found = inches("0\nTEXT\n8\nNotes\n10\n2.0\n20\n3.0\n40\n0.25\n1\nKitchen\n");
        let (_, definition) = found.scene.definitions().next().expect("a layer");
        let notes: Vec<_> = definition.container.model.guides().map(|(_, g)| g.clone()).collect();
        assert_eq!(notes, vec![Guide::Text { at: DVec3::new(2.0, 3.0, 0.0), offset: DVec3::ZERO, text: "Kitchen".into() }]);
        assert!(found.skipped.is_empty(), "nothing left behind: {:?}", found.skipped);
    }

    #[test]
    fn justified_text_is_read_where_it_is_actually_set() {
        // 10/20/30 is left where it was when the text is justified anything but the default, and
        // 11/21/31 is the point it really sits against. Taking the first would put every centred
        // label on a plan in the wrong place.
        let body = "0\nTEXT\n8\n0\n10\n0.0\n20\n0.0\n11\n5.0\n21\n7.0\n40\n0.25\n1\nWC\n72\n1\n";
        let found = inches(body);
        let (_, definition) = found.scene.definitions().next().expect("a layer");
        let Some((_, Guide::Text { at, .. })) = definition.container.model.guides().next() else { panic!("a note") };
        assert_eq!(*at, DVec3::new(5.0, 7.0, 0.0));

        // And with the default justification it is 10/20/30, 11 or no 11.
        let found = inches("0\nTEXT\n8\n0\n10\n1.0\n20\n2.0\n11\n9.0\n21\n9.0\n40\n0.25\n1\nWC\n");
        let (_, definition) = found.scene.definitions().next().expect("a layer");
        let Some((_, Guide::Text { at, .. })) = definition.container.model.guides().next() else { panic!("a note") };
        assert_eq!(*at, DVec3::new(1.0, 2.0, 0.0));
    }

    #[test]
    fn a_paragraph_arrives_as_its_words_and_not_its_formatting() {
        // MTEXT splits a long string over a run of 3s with the last piece in 1, and writes the
        // formatting inline. Both have to be undone before the words read as words.
        let body = "0\nMTEXT\n8\nNotes\n10\n4.0\n20\n5.0\n40\n0.25\n3\n{\\fArial|b1|i0;\\C1;ALL WALLS\\P\\H0.8x;\n1\n2x4 UNLESS NOTED}\n";
        let found = inches(body);
        let (_, definition) = found.scene.definitions().next().expect("a layer");
        let Some((_, Guide::Text { at, text, .. })) = definition.container.model.guides().next() else { panic!("a note") };
        assert_eq!(*at, DVec3::new(4.0, 5.0, 0.0));
        assert_eq!(text, "ALL WALLS\n2x4 UNLESS NOTED");
    }

    #[test]
    fn the_codes_a_plan_writes_its_marks_with_read_as_the_characters_they_are() {
        // The three `%%` codes AutoCAD has always had, the escape a modern file uses for
        // everything else, and the switches that have nowhere to go in a note.
        assert_eq!(plain("45%%d BEVEL"), "45\u{b0} BEVEL");
        assert_eq!(plain("%%c1/2 ROD"), "\u{2300}1/2 ROD");
        assert_eq!(plain("3/4 %%p1/32"), "3/4 \u{b1}1/32");
        assert_eq!(plain("50%%% MORE"), "50% MORE");
        assert_eq!(plain("%%uUNDERLINED%%u"), "UNDERLINED");
        assert_eq!(plain("\\U+00B0 UP"), "\u{b0} UP");
        // Not a code: the text keeps every backslash that isn't one.
        assert_eq!(plain("C:\\PLANS"), "C:\\PLANS");

        assert_eq!(unformatted("{\\C1;RED}"), "RED");
        assert_eq!(unformatted("A\\PB"), "A\nB");
        assert_eq!(unformatted("\\LUNDER\\l"), "UNDER");
        assert_eq!(unformatted("\\S1/2;\" PLY"), "1/2\" PLY");
        assert_eq!(unformatted("\\S1^2; HOLES"), "12 HOLES");
        assert_eq!(unformatted("A\\~B"), "A\u{a0}B");
        assert_eq!(unformatted("100\\\\%%d"), "100\\\u{b0}");
    }

    #[test]
    fn an_aligned_dimension_measures_between_the_points_it_was_drawn_on() {
        // 13 and 14 are the two corners it measures between; 10 is a point on the line it is
        // drawn along, 2" above them here.
        let body = "0\nDIMENSION\n8\nDims\n70\n1\n13\n0.0\n23\n0.0\n14\n12.0\n24\n0.0\n10\n6.0\n20\n2.0\n";
        let found = inches(body);
        let (_, definition) = found.scene.definitions().next().expect("a layer");
        let Some((_, Guide::Dimension { a, b, offset })) = definition.container.model.guides().next() else { panic!("a dimension") };
        assert_eq!(*a, DVec3::ZERO);
        assert_eq!(*b, DVec3::new(12.0, 0.0, 0.0));
        assert_eq!(*offset, DVec3::new(0.0, 2.0, 0.0));
        // The length is measured where it is drawn, never written down, so it is the one number
        // a dimension read in this way cannot get wrong.
        assert!((b.distance(*a) - 12.0).abs() < EPS);
    }

    #[test]
    fn a_dimension_the_drawing_would_read_wrong_is_left_behind_rather_than_guessed_at() {
        // A rotated dimension (type 0) measures along its own angle. Across a diagonal that is
        // not the distance between its points, which is all a WoodSketch dimension can say, so
        // it is counted instead of imported with a length nobody drew.
        let across = "0\nDIMENSION\n8\nDims\n70\n0\n50\n0.0\n13\n0.0\n23\n0.0\n14\n12.0\n24\n9.0\n10\n6.0\n20\n12.0\n";
        let found = inches(across);
        assert_eq!(found.skipped.get("DIMENSION"), Some(&1), "{:?}", found.skipped);
        assert!(found.scene.definitions().next().is_none(), "nothing was drawn for it");

        // The same dimension over a pair of points that do lie along its angle is the common
        // case -- every horizontal dimension of a horizontal wall -- and the two agree there.
        let along = "0\nDIMENSION\n8\nDims\n70\n0\n50\n0.0\n13\n0.0\n23\n0.0\n14\n12.0\n24\n0.0\n10\n6.0\n20\n4.0\n";
        let found = inches(along);
        assert!(found.skipped.is_empty(), "{:?}", found.skipped);
        let (_, definition) = found.scene.definitions().next().expect("a layer");
        assert_eq!(definition.container.model.guides().count(), 1);

        // And the kinds there is no mark at all for say so rather than arriving as something else.
        for kind in [2, 3, 4, 5, 6] {
            let body = format!("0\nDIMENSION\n8\nDims\n70\n{kind}\n13\n0.0\n23\n0.0\n14\n12.0\n24\n0.0\n10\n6.0\n20\n2.0\n");
            assert_eq!(inches(&body).skipped.get("DIMENSION"), Some(&1), "type {kind} should be counted");
        }
    }

    #[test]
    fn a_vertical_dimension_is_read_the_same_way_round_as_a_horizontal_one() {
        // Written as a rotated dimension turned a quarter, which is what "vertical" is in DXF.
        let body = "0\nDIMENSION\n8\nDims\n70\n0\n50\n90.0\n13\n0.0\n23\n0.0\n14\n0.0\n24\n8.0\n10\n3.0\n20\n4.0\n";
        let found = inches(body);
        assert!(found.skipped.is_empty(), "{:?}", found.skipped);
        let (_, definition) = found.scene.definitions().next().expect("a layer");
        let Some((_, Guide::Dimension { a, b, offset })) = definition.container.model.guides().next() else { panic!("a dimension") };
        assert_eq!(b.distance(*a), 8.0);
        assert_eq!(*offset, DVec3::new(3.0, 0.0, 0.0));
    }

    #[test]
    fn the_notes_on_a_plan_land_on_the_layer_they_were_drawn_on() {
        // The whole reason for reading them: a plan comes apart by layer, and its dimensions are
        // on a layer of their own that somebody will want to put away.
        let body = "0\nLINE\n8\nWalls\n10\n0.0\n20\n0.0\n11\n10.0\n21\n0.0\n\
                    0\nTEXT\n8\nNotes\n10\n2.0\n20\n3.0\n40\n0.25\n1\nKitchen\n\
                    0\nDIMENSION\n8\nDims\n70\n1\n13\n0.0\n23\n0.0\n14\n10.0\n24\n0.0\n10\n5.0\n20\n2.0\n";
        let found = inches(body);
        let layers: Vec<_> = found.scene.definitions().map(|(_, d)| (d.name.clone(), d.container.model.guides().count())).collect();
        assert_eq!(layers, vec![("Walls".to_owned(), 0), ("Notes".to_owned(), 1), ("Dims".to_owned(), 1)]);
    }

    #[test]
    fn a_plan_in_millimeters_puts_its_notes_where_the_inches_are() {
        // $INSUNITS 4 is millimeters, so the drawing's own numbers are not the drawing's inches.
        let text = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
                    0\nTEXT\n8\n0\n10\n254.0\n20\n0.0\n40\n3.0\n1\nHERE\n\
                    0\nDIMENSION\n8\n0\n70\n1\n13\n0.0\n23\n0.0\n14\n254.0\n24\n0.0\n10\n127.0\n20\n25.4\n\
                    0\nENDSEC\n0\nEOF\n";
        let found = read(text, "plan", ExportUnits::Inches);
        let (_, definition) = found.scene.definitions().next().expect("a layer");
        let marks: Vec<_> = definition.container.model.guides().map(|(_, g)| g.clone()).collect();
        let Some(Guide::Text { at, .. }) = marks.iter().find(|g| matches!(g, Guide::Text { .. })) else { panic!("a note") };
        assert!((at.x - 10.0).abs() < EPS, "254 mm is ten inches, got {}", at.x);
        let Some(Guide::Dimension { b, offset, .. }) = marks.iter().find(|g| matches!(g, Guide::Dimension { .. })) else { panic!("a dimension") };
        assert!((b.x - 10.0).abs() < EPS);
        assert!((offset.y - 1.0).abs() < EPS, "25.4 mm is one inch, got {}", offset.y);
    }
}
