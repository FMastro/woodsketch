//! Groups and components, SketchUp style.
//!
//! A [`Definition`] holds geometry (and nested instances) in its own local coordinates. An
//! [`Instance`] places a definition with a transform. A group is a definition with one instance;
//! a component's definition is shared, so editing it changes every instance. Copying a group
//! shares its definition until one copy is edited, which then gets its own (as in SketchUp).
//!
//! The top level of a drawing and the inside of every definition are both a [`Container`]:
//! loose geometry plus instances. A [`Path`] of instance ids from the root names the container
//! being edited.
use serde::{Deserialize, Serialize};

use std::collections::BTreeSet;

use glam::{DAffine3, DVec3};

use crate::arena::Arena;
use crate::{EdgeId, Entity, FaceId, GuideId, Model, VertexId};

/// An instance within one [`Container`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct InstanceId(pub(crate) u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DefinitionId(u32);

/// Instances from the root down to the container being edited; empty for the top level.
pub type Path = [InstanceId];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefinitionKind {
    Group,
    Component,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Definition {
    pub name: String,
    pub kind: DefinitionKind,
    pub container: Container,
    /// Its woodworking properties as a part (grain, cut); older files have the defaults.
    #[serde(default)]
    pub part: crate::part::PartInfo,
    /// The template it was made from, so its sizes can be changed (see [`crate::template`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<crate::template::Made>,
    /// The recipe it was built from, so its own numbers can be changed and it can be built
    /// again (see [`crate::parametric`]). A drawing from before these existed has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parametric: Option<Box<crate::parametric::Parametric>>,
    /// Hardware (a drawer slide, a hinge, a pull): the piece it is, for the shopping list. Not a
    /// part to cut (see [`crate::hardware`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<String>,
    /// A reference image: the picture this group shows over its rectangle (see [`crate::image`]).
    /// Not a part, so the cut list, the movement check and the build sheets leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<crate::image::ImageId>,
    /// A drawer or door: it moves in its case, so its parts aren't checked against the case's for
    /// wood movement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moves: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Instance {
    pub definition: DefinitionId,
    /// Definition coordinates → container coordinates. Rigid (rotation and translation).
    pub transform: DAffine3,
    /// `None` is SketchUp's "Untagged", which is always visible.
    pub tag: Option<TagId>,
    /// Painted material, shown on every face inside that has none of its own.
    pub material: Option<MaterialId>,
    /// Hidden on its own (Edit > Hide), as against hidden because its tag is off. SketchUp keeps
    /// the two apart and so do we: a tag is turned off to put a whole class of thing away, this
    /// is for the one object in the way right now, and View > Hidden Objects shows only these.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Locked (Edit > Lock): can't be moved, edited, opened or deleted, but can still be snapped
    /// to -- which SketchUp calls the point of it, "boundaries for convenient snapping". It is a
    /// latch, not a safe: whoever locked it can unlock it, and the aim is only to stop a finished
    /// carcass being dragged out of place while something beside it is being fitted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MaterialId(u32);

#[cfg(test)]
impl MaterialId {
    pub(crate) fn for_tests(id: u32) -> Self {
        Self(id)
    }
}

/// What a material is, for cut lists (the categories OpenCutList uses).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialKind {
    /// Boards milled from rough stock; has grain; parts listed with their thickness.
    SolidWood,
    /// Plywood, MDF and such, bought as sheets of a fixed thickness.
    SheetGood,
    /// Ready-milled lumber like a 2x4, bought by section and length.
    DimensionalLumber,
    /// Hinges, screws: counted, not cut.
    Hardware,
    Other,
}

impl MaterialKind {
    pub const ALL: [Self; 5] = [Self::SolidWood, Self::SheetGood, Self::DimensionalLumber, Self::Hardware, Self::Other];

    /// What the kind is called where it is read as data rather than as words: an export's header,
    /// a note to a program, a test. `said` is the same list for anybody reading it.
    pub fn name(self) -> &'static str {
        match self {
            Self::SolidWood => "Solid wood",
            Self::SheetGood => "Sheet good",
            Self::DimensionalLumber => "Dimensional lumber",
            Self::Hardware => "Hardware",
            Self::Other => "Other",
        }
    }

    /// What the kind is called on a sheet or in the window, in the language it is set to. The
    /// kind is not the material's own name, which is data and stays as it was written; it is one
    /// of five words this program chose, so there is a translation for it.
    pub fn said(self) -> String {
        match self {
            Self::SolidWood => woodsketch_i18n::t!("material-kind-solid-wood"),
            Self::SheetGood => woodsketch_i18n::t!("material-kind-sheet-good"),
            Self::DimensionalLumber => woodsketch_i18n::t!("material-kind-lumber"),
            Self::Hardware => woodsketch_i18n::t!("material-kind-hardware"),
            Self::Other => woodsketch_i18n::t!("material-kind-other"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedMaterial")]
pub struct Material {
    pub name: String,
    /// sRGB.
    pub color: [u8; 3],
    pub kind: MaterialKind,
    /// Whether the material has a grain direction (solid wood, most plywood) that parts must
    /// follow when laid out for cutting.
    pub grained: bool,
    /// The standard stock it comes in (thicknesses, sheet sizes, lumber sections, lengths); the
    /// cut list picks the right one for each part.
    pub standard: crate::cutplan::Standard,
    /// Solid wood: how much it moves with moisture (from its species); `None` for stable
    /// materials and woods we don't have data for.
    pub movement: Option<crate::movement::Movement>,
}

impl Material {
    /// A material of `kind` with that type's standard stock (US defaults).
    pub fn new(name: impl Into<String>, color: [u8; 3], kind: MaterialKind, grained: bool) -> Self {
        Self { name: name.into(), color, kind, grained, standard: crate::cutplan::Standard::for_kind(kind), movement: None }
    }
}

/// Only drawings without a `standard` field need the old thickness and size overrides.
/// An empty standard is a choice to clear every size.
#[derive(Deserialize)]
struct SavedMaterial {
    name: String,
    color: [u8; 3],
    kind: MaterialKind,
    grained: bool,
    standard: Option<crate::cutplan::Standard>,
    movement: Option<crate::movement::Movement>,
    thickness: Option<f64>,
    #[serde(default)]
    stock: crate::cutplan::StockOverride,
}

impl From<SavedMaterial> for Material {
    fn from(saved: SavedMaterial) -> Self {
        let SavedMaterial { name, color, kind, grained, standard, mut movement, thickness, stock } = saved;
        if movement.is_none() && matches!(kind, MaterialKind::SolidWood | MaterialKind::DimensionalLumber) {
            movement = crate::movement::species(&name);
        }
        let standard = standard.unwrap_or_else(|| {
            let mut standard = crate::cutplan::Standard::for_kind(kind);
            if let Some(t) = thickness
                && matches!(kind, MaterialKind::SheetGood | MaterialKind::SolidWood)
                && !standard.thicknesses.iter().any(|s| (s - t).abs() < 1e-9)
            {
                standard.thicknesses.push(t);
                standard.thicknesses.sort_by(f64::total_cmp);
            }
            if let Some(sheet) = stock.sheet {
                standard.sheets = vec![sheet];
            }
            if let Some(lengths) = stock.lengths {
                standard.lengths = lengths;
            }
            if let Some(widths) = stock.widths {
                standard.widths = widths;
            }
            standard
        });
        Self { name, color, kind, grained, standard, movement }
    }
}

/// A tag (SketchUp's renamed layers). Tags go on groups and components; hiding a tag hides
/// everything tagged with it. A tag can be a folder holding other tags and folders (SketchUp's tag
/// folders): hiding a folder hides everything in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TagId(u32);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,
    pub visible: bool,
    /// The folder it's in, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<TagId>,
    /// A folder: holds tags, but isn't put on anything itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder: bool,
    /// A folder folded shut in the Tags panel. Saved with the drawing, so the tree is the shape
    /// it was left in: SketchUp opens every folder collapsed each time, and its own users ask
    /// for a way to stop it, so this is deliberately not parity. Only meaningful on a folder.
    ///
    /// Folding is not an edit -- no undo step, no `*` in the title -- for the same reason the
    /// camera isn't: it is how the drawing is being looked at, not part of what it is made of.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
}

/// Loose geometry plus placed instances.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Container {
    pub model: Model,
    instances: Arena<Instance>,
}

impl Container {
    pub fn instance(&self, id: InstanceId) -> Option<&Instance> {
        self.instances.get(id.0)
    }

    pub fn instance_mut(&mut self, id: InstanceId) -> Option<&mut Instance> {
        self.instances.get_mut(id.0)
    }

    pub fn instances(&self) -> impl Iterator<Item = (InstanceId, &Instance)> {
        self.instances.iter().map(|(i, inst)| (InstanceId(i), inst))
    }

    pub fn add_instance(&mut self, instance: Instance) -> InstanceId {
        InstanceId(self.instances.insert(instance))
    }

    pub fn remove_instance(&mut self, id: InstanceId) -> Option<Instance> {
        self.instances.remove(id.0)
    }

    pub fn contains(&self, entity: Entity) -> bool {
        match entity {
            Entity::Instance(id) => self.instance(id).is_some(),
            other => self.model.contains(other),
        }
    }
}

/// What a drawing is made of (Model Info > Statistics).
/// The word for carrying no tag, as the Tags panel shows it.
pub const UNTAGGED: &str = "Untagged";
/// The word for wearing no paint, as Entity Info shows it.
pub const DEFAULT_PAINT: &str = "Default";
/// What `tag_path` puts between a folder and the tag inside it.
const TAG_SEPARATOR: &str = " / ";

/// One group or component as it stands in the drawing: what it is called, what it is inside,
/// and what it carries. A placement, not a definition, so a component placed four times is here
/// four times -- which is what "select all the walnut" is counting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The definition's name: the part name the cut list and every tool takes.
    pub name: String,
    /// The groups it sits inside, outermost first, so two parts of one name are told apart.
    pub inside: Vec<String>,
    /// The tag it carries as `Folder / Tag`; `None` is Untagged.
    pub tag: Option<String>,
    /// What it is painted: its own paint, else the nearest group's. `None` is the default.
    pub material: Option<String>,
    /// Not in the drawing as it stands -- hidden itself, inside something hidden, or carrying a
    /// tag that is off. Said rather than left out, since a program asking what is walnut wants
    /// the lot.
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    pub edges: usize,
    pub faces: usize,
    pub guides: usize,
    /// Group and component *definitions*, which is what a purge can take.
    pub groups: usize,
    pub components: usize,
    /// How many times those definitions are placed, which is what you see.
    pub placements: usize,
    pub materials: usize,
    /// Tags, not counting folders.
    pub tags: usize,
}

/// What Purge Unused took out, so it can say so instead of appearing to do nothing -- which is
/// what SketchUp's does on a tidy drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Purged {
    pub definitions: usize,
    pub materials: usize,
    pub tags: usize,
}

impl Purged {
    pub fn total(&self) -> usize {
        self.definitions + self.materials + self.tags
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

/// Everything in a drawing: the top-level container and all definitions.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Scene {
    pub root: Container,
    definitions: Arena<Definition>,
    tags: Arena<Tag>,
    materials: Arena<Material>,
    /// Stock sizes and kerf for the cutting diagrams (older files get the US defaults).
    #[serde(default)]
    pub cut_settings: crate::cutplan::Settings,
    /// Reference images, kept once each however many groups show them (see [`crate::image`]).
    #[serde(default)]
    images: Arena<crate::image::Reference>,
    /// Joints made between parts, for listing them (older files have none).
    #[serde(default)]
    pub joints: Vec<crate::joinery::Joint>,
    /// How parts looked before their first joint, to rebuild them when one is taken out.
    #[serde(default)]
    pub joint_bases: Vec<(crate::DefinitionId, crate::Model)>,
    /// Cuts made by the joint being made, until it's recorded.
    #[serde(skip)]
    pub(crate) pending_ops: Vec<crate::joinery::JointOp>,
    /// Edge profiles made on parts, for listing them.
    #[serde(default)]
    pub profiles: Vec<crate::profile::ProfileRecord>,
    /// Hidden objects drawn ghosted (View > Hidden Objects), so they can be picked and unhidden.
    /// Not saved: it is a way of looking at the drawing while you work, not part of the drawing,
    /// and a file that opened with it on would look broken.
    #[serde(skip)]
    pub hidden_objects_shown: bool,
    /// Guides hidden (View > Guides): not drawn, picked or snapped to.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guides_hidden: bool,
    /// Dimensions hidden (View > Dimensions).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dimensions_hidden: bool,
    /// Text notes hidden (View > Text).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_hidden: bool,
    /// The seasonal moisture swing wood movement is checked for, percent (`None`: 4%).
    #[serde(default)]
    pub moisture_swing: Option<f64>,
    /// Where the sun stands and how its shadows are drawn (View > Shadows). Saved, because the
    /// time of day a piece is drawn in is part of designing it: the whole reason to put the sun
    /// on a window seat is to see where the light falls at four o'clock in December, and a
    /// drawing that forgot it every time it was closed would make that work twice. Older
    /// drawings get the defaults, which draw no shadows at all, so nothing opens looking
    /// different from the way it was left.
    ///
    /// Setting it is **not an edit** (`Document::set_shadows`), as the camera isn't: dragging
    /// the time slider leaves no undo step and no `*` in the title, because where the sun is
    /// standing is how the drawing is being looked at rather than part of what it is made of.
    #[serde(default)]
    pub shadows: crate::sun::Shadows,
    /// How lengths are shown and typed in this drawing (View > Units). Saved in the file's
    /// header rather than here (`file::File::units`), which has carried the drawing's unit since
    /// the first version; `file` moves it in and out. `None` in a drawing that came from
    /// somewhere with no unit of its own, such as a SketchUp model.
    #[serde(skip)]
    pub units: Option<crate::units::Units>,
    /// Where the camera stood when the drawing was last saved, so opening it puts the view back
    /// where it was left rather than framing the drawing afresh. Saved in the file's header
    /// beside `units` (`file::File::camera`), for the same reason: it is how the drawing is
    /// *looked at*, not part of what it is made of. `None` in a drawing saved before this, or
    /// built from a recipe, which is then framed by Zoom Extents as before.
    ///
    /// Setting it is not an edit (`Document::set_camera`): it starts no undo step and leaves the
    /// unsaved-changes mark alone, so moving the camera never makes a drawing need saving.
    #[serde(skip)]
    pub camera: Option<woodsketch_view::OrbitCamera>,
    /// The drawing's red, green and blue axes (the Axes tool). Saved, because it is what every
    /// typed length and every inference in the drawing was read against; older files have the
    /// world's own.
    #[serde(default)]
    pub axes: crate::axes::Axes,
    /// Counters for default names, like SketchUp's "Group#1", "Component#1".
    next_group: u32,
    next_component: u32,
}

impl Scene {
    pub fn definition(&self, id: DefinitionId) -> Option<&Definition> {
        self.definitions.get(id.0)
    }

    pub fn definition_mut(&mut self, id: DefinitionId) -> Option<&mut Definition> {
        self.definitions.get_mut(id.0)
    }

    /// Keep `image` and answer which one it is, for a [`Definition::image`] to point at.
    pub fn add_image(&mut self, image: crate::image::Reference) -> crate::image::ImageId {
        crate::image::ImageId(self.images.insert(image))
    }

    pub fn image(&self, id: crate::image::ImageId) -> Option<&crate::image::Reference> {
        self.images.get(id.0)
    }

    pub fn images(&self) -> impl Iterator<Item = (crate::image::ImageId, &crate::image::Reference)> {
        self.images.iter().map(|(i, image)| (crate::image::ImageId(i), image))
    }

    /// Add a definition as it is (pasted from another drawing).
    pub(crate) fn add_definition(&mut self, definition: Definition) -> DefinitionId {
        DefinitionId(self.definitions.insert(definition))
    }

    pub fn definitions(&self) -> impl Iterator<Item = (DefinitionId, &Definition)> {
        self.definitions.iter().map(|(i, d)| (DefinitionId(i), d))
    }

    pub fn tags(&self) -> impl Iterator<Item = (TagId, &Tag)> {
        self.tags.iter().map(|(i, t)| (TagId(i), t))
    }

    pub fn tag(&self, id: TagId) -> Option<&Tag> {
        self.tags.get(id.0)
    }

    pub fn tag_mut(&mut self, id: TagId) -> Option<&mut Tag> {
        self.tags.get_mut(id.0)
    }

    pub fn add_tag(&mut self, name: impl Into<String>) -> TagId {
        TagId(self.tags.insert(Tag { name: name.into(), visible: true, parent: None, folder: false, closed: false }))
    }

    /// Add a tag folder, in `parent` (`None`: at the top).
    pub fn add_tag_folder(&mut self, name: impl Into<String>, parent: Option<TagId>) -> TagId {
        TagId(self.tags.insert(Tag { name: name.into(), visible: true, parent, folder: true, closed: false }))
    }

    /// Put `tag` in `folder` (`None`: at the top). Refused unless `folder` is a folder that isn't
    /// `tag` itself or inside it.
    pub fn move_tag(&mut self, tag: TagId, folder: Option<TagId>) -> bool {
        if self.tag(tag).is_none() {
            return false;
        }
        if let Some(f) = folder
            && (!self.tag(f).is_some_and(|t| t.folder) || self.tag_ancestors(f).any(|a| a == tag))
        {
            return false;
        }
        self.tags.get_mut(tag.0).expect("checked").parent = folder;
        true
    }

    /// `tag`, then the folder it's in, and so on up.
    pub fn tag_ancestors(&self, tag: TagId) -> impl Iterator<Item = TagId> + '_ {
        let mut next = self.tag(tag).map(|_| tag);
        let mut steps = 0;
        std::iter::from_fn(move || {
            let at = next?;
            steps += 1;
            // A loop in a damaged file can't hang the app.
            next = self.tag(at).and_then(|t| t.parent).filter(|_| steps < 64);
            Some(at)
        })
    }

    /// Which definitions a search for `wanted` leaves standing: those whose name holds it, and
    /// those holding one that does, however deep.
    ///
    /// The Outliner is a tree of definitions -- a row's name is its definition's, and so is
    /// everything under it -- so this is the whole question a filter there asks, answered once
    /// for the drawing rather than once per row. A group is kept when something inside it
    /// matches, because hiding the group would hide the match with it.
    ///
    /// Case is ignored. An empty search is not asked here: nothing filtered is not the same as
    /// nothing matched, and the panel tells those apart.
    pub fn definitions_matching(&self, wanted: &str) -> std::collections::HashSet<DefinitionId> {
        let wanted = wanted.trim().to_lowercase();
        let mut keep = std::collections::HashSet::new();
        if wanted.is_empty() {
            return keep;
        }
        // Deepest first would need the tree sorted; instead ask each definition and remember the
        // answer, so a component placed two hundred times is walked once.
        let mut known: std::collections::HashMap<DefinitionId, bool> = std::collections::HashMap::new();
        let ids: Vec<DefinitionId> = self.definitions().map(|(id, _)| id).collect();
        for id in ids {
            if self.holds_match(id, &wanted, &mut known, 0) {
                keep.insert(id);
            }
        }
        keep
    }

    fn holds_match(&self, id: DefinitionId, wanted: &str, known: &mut std::collections::HashMap<DefinitionId, bool>, depth: usize) -> bool {
        if let Some(&answer) = known.get(&id) {
            return answer;
        }
        // A drawing can't nest this deep, and a definition that somehow held itself would
        // otherwise spin here rather than answer.
        if depth > 64 {
            return false;
        }
        let Some(def) = self.definition(id) else { return false };
        let inside: Vec<DefinitionId> = def.container.instances().map(|(_, i)| i.definition).collect();
        let answer = def.name.to_lowercase().contains(wanted) || inside.into_iter().any(|child| self.holds_match(child, wanted, known, depth + 1));
        known.insert(id, answer);
        answer
    }

    /// Every tag under `folder`, however deep, and `folder` itself when it is a tag rather than
    /// a folder. What a folder means as an answer to "everything with this tag": everything with
    /// any tag inside it.
    pub fn tags_under(&self, folder: TagId) -> Vec<TagId> {
        self.tags().filter(|(id, tag)| !tag.folder && self.tag_ancestors(*id).any(|a| a == folder)).map(|(id, _)| id).collect()
    }

    /// Whether a tag shows: it and every folder it's in are visible.
    /// Whether View > Guides, Dimensions or Text hides `guide`.
    pub fn guide_hidden(&self, guide: &crate::Guide) -> bool {
        match guide {
            crate::Guide::Dimension { .. } => self.dimensions_hidden,
            crate::Guide::Text { .. } => self.text_hidden,
            _ => self.guides_hidden,
        }
    }

    pub fn tag_shown(&self, tag: TagId) -> bool {
        self.tag_ancestors(tag).all(|t| self.tag(t).is_some_and(|t| t.visible))
    }

    /// A tag's name with its folders, like `Deck / Joist`.
    pub fn tag_path(&self, tag: TagId) -> String {
        let mut names: Vec<&str> = self.tag_ancestors(tag).filter_map(|t| self.tag(t).map(|t| t.name.as_str())).collect();
        names.reverse();
        names.join(" / ")
    }

    /// What the drawing is made of, for Model Info > Statistics -- the same place SketchUp keeps
    /// the count beside the Purge Unused button, so you can see what the purge took.
    /// Every group and component in the whole drawing, at any depth, with what it carries.
    pub fn placed(&self) -> Vec<Placed> {
        let mut found = Vec::new();
        self.place_into(&self.root, &[], None, false, &mut found);
        found
    }

    fn place_into(&self, container: &Container, inside: &[String], paint: Option<MaterialId>, hidden: bool, found: &mut Vec<Placed>) {
        for (_, instance) in container.instances() {
            let Some(def) = self.definition(instance.definition) else { continue };
            // A group's paint shows on everything inside it that has none of its own, so that is
            // what the thing is painted, and it is carried down.
            let paint = instance.material.or(paint);
            let hidden = hidden || !self.is_visible(instance);
            found.push(Placed {
                name: def.name.clone(),
                inside: inside.to_vec(),
                tag: instance.tag.map(|t| self.tag_path(t)),
                material: paint.and_then(|m| self.material(m)).map(|m| m.name.clone()),
                hidden,
            });
            let mut deeper = inside.to_vec();
            deeper.push(def.name.clone());
            self.place_into(&def.container, &deeper, paint, hidden, found);
        }
    }

    /// "Select all the walnut", "select all the rafters", for a program rather than a window:
    /// every group and component carrying `tag` and painted with `material` (`None` either way
    /// means any), or everything else when `invert` -- which is Invert Selection.
    ///
    /// It reaches the whole drawing at any depth, which no selection in the window can: a
    /// selection holds entities of one container, so a tag or a material used both at the top
    /// level and inside a group is only ever half caught there (SketchUp's own shortfall, which
    /// the window says out loud). A program has no container open, so there is nothing to scope
    /// it to and nothing left behind.
    ///
    /// Both are names, matched whole with case ignored: a tag by its own name, its
    /// `Folder / Tag` path, or the name of a folder it is under (as the Tags panel's own Select
    /// takes a folder to mean every tag in it). `Untagged` and `Default` are the words for
    /// carrying no tag and wearing no paint, which is how you find what you forgot.
    pub fn select(&self, tag: Option<&str>, material: Option<&str>, invert: bool) -> Vec<Placed> {
        let wanted = |thing: &Placed| {
            let tag_fits = match (tag, thing.tag.as_deref()) {
                (None, _) => true,
                (Some(want), None) => want.eq_ignore_ascii_case(UNTAGGED),
                (Some(want), Some(path)) => {
                    let leaf = path.rsplit(TAG_SEPARATOR).next().unwrap_or(path);
                    path.eq_ignore_ascii_case(want)
                        || leaf.eq_ignore_ascii_case(want)
                        || path.to_lowercase().starts_with(&format!("{}{TAG_SEPARATOR}", want.to_lowercase()))
                }
            };
            let paint_fits = match (material, thing.material.as_deref()) {
                (None, _) => true,
                (Some(want), None) => want.eq_ignore_ascii_case(DEFAULT_PAINT),
                (Some(want), Some(name)) => name.eq_ignore_ascii_case(want),
            };
            tag_fits && paint_fits
        };
        self.placed().into_iter().filter(|thing| wanted(thing) != invert).collect()
    }

    pub fn statistics(&self) -> Statistics {
        let containers = || std::iter::once(&self.root).chain(self.definitions.iter().map(|(_, d)| &d.container));
        let (mut groups, mut components) = (0, 0);
        for (_, d) in self.definitions() {
            match d.kind {
                DefinitionKind::Group => groups += 1,
                DefinitionKind::Component => components += 1,
            }
        }
        Statistics {
            edges: containers().map(|c| c.model.edges().count()).sum(),
            faces: containers().map(|c| c.model.faces().count()).sum(),
            guides: containers().map(|c| c.model.guides().count()).sum(),
            // Definitions, which is what a purge can take; `placements` is how many are drawn.
            groups,
            components,
            placements: containers().map(|c| c.instances().count()).sum(),
            materials: self.materials().count(),
            tags: self.tags().filter(|(_, t)| !t.folder).count(),
        }
    }

    /// Everything nothing uses, taken out: definitions no instance places, materials painted on
    /// nothing and tags on nothing (SketchUp's Purge Unused, minus styles, which we have none of).
    ///
    /// Definitions go round until nothing more falls out, because a definition is reached through
    /// another's container: throwing away an unused cabinet makes its doors unused in turn, and
    /// one pass would leave them. An imported model brings in hundreds of these.
    ///
    /// A tag folder counts as used while anything is under it, so a folder of tags that are all
    /// in use survives; one left empty by the tags under it going is itself unused on the next
    /// round, which is why tags go round too.
    pub fn purge_unused(&mut self) -> Purged {
        let mut purged = Purged::default();
        loop {
            let unused: Vec<DefinitionId> = self.definitions().map(|(id, _)| id).filter(|&id| self.instance_count(id) == 0).collect();
            if unused.is_empty() {
                break;
            }
            for id in unused {
                if self.definitions.remove(id.0).is_some() {
                    purged.definitions += 1;
                }
            }
        }
        // Painted on an instance, or on a face of any container.
        let used_material = |scene: &Self, id: MaterialId| {
            std::iter::once(&scene.root)
                .chain(scene.definitions.iter().map(|(_, d)| &d.container))
                .any(|c| c.instances().any(|(_, i)| i.material == Some(id)) || c.model.faces().any(|(_, f)| f.material == Some(id)))
        };
        for id in self.materials().map(|(id, _)| id).collect::<Vec<_>>() {
            if !used_material(self, id) && self.remove_material(id).is_some() {
                purged.materials += 1;
            }
        }
        loop {
            let used_tag = |scene: &Self, id: TagId| {
                let on_something = std::iter::once(&scene.root)
                    .chain(scene.definitions.iter().map(|(_, d)| &d.container))
                    .any(|c| c.instances().any(|(_, i)| i.tag == Some(id)));
                on_something || scene.tags().any(|(_, t)| t.parent == Some(id))
            };
            let unused: Vec<TagId> = self.tags().map(|(id, _)| id).filter(|&id| !used_tag(self, id)).collect();
            if unused.is_empty() {
                break;
            }
            for id in unused {
                if self.remove_tag(id).is_some() {
                    purged.tags += 1;
                }
            }
        }
        purged
    }

    /// Delete a tag; everything that had it becomes Untagged (SketchUp's default choice). A deleted
    /// folder's tags and folders move up into its own folder.
    pub fn remove_tag(&mut self, id: TagId) -> Option<Tag> {
        let tag = self.tags.remove(id.0)?;
        for t in self.tags.iter_mut() {
            if t.parent == Some(id) {
                t.parent = tag.parent;
            }
        }
        let containers = std::iter::once(&mut self.root).chain(self.definitions.iter_mut().map(|d| &mut d.container));
        for container in containers {
            for instance in container.instances.iter_mut() {
                if instance.tag == Some(id) {
                    instance.tag = None;
                }
            }
        }
        Some(tag)
    }

    pub fn materials(&self) -> impl Iterator<Item = (MaterialId, &Material)> {
        self.materials.iter().map(|(i, m)| (MaterialId(i), m))
    }

    pub fn material(&self, id: MaterialId) -> Option<&Material> {
        self.materials.get(id.0)
    }

    pub fn material_mut(&mut self, id: MaterialId) -> Option<&mut Material> {
        self.materials.get_mut(id.0)
    }

    pub fn add_material(&mut self, material: Material) -> MaterialId {
        MaterialId(self.materials.insert(material))
    }

    /// Delete a material; everything painted with it goes back to the default.
    pub fn remove_material(&mut self, id: MaterialId) -> Option<Material> {
        let material = self.materials.remove(id.0)?;
        let containers = std::iter::once(&mut self.root).chain(self.definitions.iter_mut().map(|d| &mut d.container));
        for container in containers {
            container.model.forget_material(id);
            for instance in container.instances.iter_mut() {
                if instance.material == Some(id) {
                    instance.material = None;
                }
            }
        }
        Some(material)
    }

    /// Whether an instance is shown: not hidden on its own, and Untagged or its tag and its
    /// folders are visible. This is the one question everything downstream asks -- the cut list,
    /// the export, the build sheets, the movement check, the renderer and picking -- so hiding
    /// something takes it out of all of them at once, which is what hiding means.
    pub fn is_visible(&self, instance: &Instance) -> bool {
        !instance.hidden && instance.tag.is_none_or(|t| self.tag_shown(t))
    }

    /// Whether an instance is drawn: shown, or hidden on its own with View > Hidden Objects on,
    /// which is how something hidden is got at again. A tag that is off stays off -- in SketchUp
    /// too, tag visibility is the Tags panel's business and this toggle does not reach it.
    pub fn is_drawn(&self, instance: &Instance) -> bool {
        self.is_visible(instance) || (instance.hidden && self.hidden_objects_shown && instance.tag.is_none_or(|t| self.tag_shown(t)))
    }

    /// How many instances of `definition` exist anywhere.
    pub fn instance_count(&self, definition: DefinitionId) -> usize {
        std::iter::once(&self.root)
            .chain(self.definitions.iter().map(|(_, d)| &d.container))
            .flat_map(|c| c.instances())
            .filter(|(_, inst)| inst.definition == definition)
            .count()
    }

    /// The container at `path`, if every step exists.
    pub fn container(&self, path: &Path) -> Option<&Container> {
        let mut container = &self.root;
        for &id in path {
            container = &self.definition(container.instance(id)?.definition)?.container;
        }
        Some(container)
    }

    pub fn container_mut(&mut self, path: &Path) -> Option<&mut Container> {
        let mut definition = None;
        let mut container = &self.root;
        for &id in path {
            let def = container.instance(id)?.definition;
            container = &self.definition(def)?.container;
            definition = Some(def);
        }
        match definition {
            None => Some(&mut self.root),
            Some(def) => self.definition_mut(def).map(|d| &mut d.container),
        }
    }

    /// The transform from the container at `path` to the root (world) coordinates.
    pub fn transform(&self, path: &Path) -> DAffine3 {
        let mut transform = DAffine3::IDENTITY;
        let mut container = &self.root;
        for &id in path {
            let Some(instance) = container.instance(id) else { break };
            transform *= instance.transform;
            let Some(definition) = self.definition(instance.definition) else { break };
            container = &definition.container;
        }
        transform
    }

    /// Add `contents` as a new group in the container at `path`, placed by `transform` and
    /// painted with `material`. Returns the new instance.
    pub fn place_group(&mut self, path: &Path, contents: Container, transform: DAffine3, material: Option<MaterialId>) -> Option<InstanceId> {
        self.container(path)?;
        self.next_group += 1;
        let name = format!("Group#{}", self.next_group);
        let definition = DefinitionId(self.definitions.insert(Definition {
            name,
            kind: DefinitionKind::Group,
            container: contents,
            part: Default::default(),
            template: None,
            parametric: None,
            hardware: None,
            image: None,
            moves: false,
        }));
        Some(self.container_mut(path)?.add_instance(Instance { definition, transform, tag: None, material, hidden: false, locked: false }))
    }

    /// Group (or componentize) `entities` of the container at `path`: their geometry and
    /// instances move into a new definition, replaced by one instance of it. The definition's
    /// origin is the corner of their bounding box. Returns the new instance, or `None` if
    /// there's nothing to group.
    pub fn group(&mut self, path: &Path, entities: &[Entity], kind: DefinitionKind) -> Option<InstanceId> {
        let container = self.container(path)?;
        let model = &container.model;
        let faces: Vec<FaceId> = entities.iter().filter_map(|e| if let Entity::Face(f) = e { Some(*f) } else { None }).collect();
        let mut edges: BTreeSet<EdgeId> = entities.iter().filter_map(|e| if let Entity::Edge(id) = e { Some(*id) } else { None }).collect();
        // Faces take their edges along.
        edges.extend(faces.iter().flat_map(|&f| model.face_edges(f)));
        let instances: Vec<InstanceId> = entities.iter().filter_map(|e| if let Entity::Instance(i) = e { Some(*i) } else { None }).collect();

        // The origin: the bounding box's minimum corner, over geometry and instance boxes.
        let mut points: Vec<DVec3> = model.entity_vertices(edges.iter().map(|&e| Entity::Edge(e))).iter().map(|&v| model.vertex(v)).collect();
        for &id in &instances {
            if let Some(inst) = container.instance(id) {
                points.extend(self.instance_box_corners(inst));
            }
        }
        let origin = points.iter().copied().reduce(DVec3::min)?;
        let to_local = DAffine3::from_translation(-origin);

        // Build the definition's contents in local coordinates.
        let mut inside = Container::default();
        for &f in &faces {
            let Some(face) = model.face(f) else { continue };
            let local = |ids: &[VertexId]| -> Vec<DVec3> { ids.iter().map(|&v| model.vertex(v) - origin).collect() };
            let holes: Vec<Vec<DVec3>> = face.holes.iter().map(|h| local(h)).collect();
            if let Some(copy) = inside.model.add_face_with_holes(&local(&face.outer), &holes) {
                inside.model.set_face_material(copy, face.material);
            }
        }
        for &e in &edges {
            let Some(edge) = model.edge(e) else { continue };
            let (a, b) = (inside.model.add_vertex(model.vertex(edge.a) - origin), inside.model.add_vertex(model.vertex(edge.b) - origin));
            inside.model.add_edge(a, b);
        }
        for &id in &instances {
            if let Some(&inst) = container.instance(id) {
                inside.add_instance(Instance { transform: to_local * inst.transform, ..inst });
            }
        }

        let name = match kind {
            DefinitionKind::Group => {
                self.next_group += 1;
                format!("Group#{}", self.next_group)
            }
            DefinitionKind::Component => {
                self.next_component += 1;
                format!("Component#{}", self.next_component)
            }
        };
        let definition = DefinitionId(self.definitions.insert(Definition {
            name,
            kind,
            container: inside,
            part: Default::default(),
            template: None,
            parametric: None,
            hardware: None,
            image: None,
            moves: false,
        }));

        // Take the originals out: faces, then edges no remaining face needs.
        let container = self.container_mut(path)?;
        container.model.erase(faces.iter().map(|&f| Entity::Face(f)));
        let still_used: BTreeSet<EdgeId> = container.model.faces().flat_map(|(f, _)| container.model.face_edges(f)).collect();
        let loose: Vec<Entity> = edges.iter().filter(|e| !still_used.contains(e)).map(|&e| Entity::Edge(e)).collect();
        container.model.erase(loose);
        for &id in &instances {
            container.remove_instance(id);
        }
        Some(container.add_instance(Instance {
            definition,
            transform: DAffine3::from_translation(origin),
            tag: None,
            material: None,
            hidden: false,
            locked: false,
        }))
    }

    /// Replace `instance` (in the container at `path`) with its definition's contents, placed
    /// where the instance was. Returns what was added.
    pub fn explode(&mut self, path: &Path, instance: InstanceId) -> Vec<Entity> {
        let Some(container) = self.container(path) else { return Vec::new() };
        let Some(&inst) = container.instance(instance) else { return Vec::new() };
        let Some(definition) = self.definition(inst.definition).cloned() else { return Vec::new() };
        let Some(container) = self.container_mut(path) else { return Vec::new() };
        container.remove_instance(instance);
        let place = |p: DVec3| inst.transform.transform_point3(p);
        let everything: Vec<Entity> = definition.container.model.entities().collect();
        let mut added = container.model.copy_entities_with_from(&definition.container.model, &everything, place);
        for (_, nested) in definition.container.instances() {
            let id = container.add_instance(Instance { transform: inst.transform * nested.transform, ..*nested });
            added.push(Entity::Instance(id));
        }
        added
    }

    /// A group's definition shared with copies gets its own before editing, so the edit
    /// changes only this copy (SketchUp's behavior). Components stay shared.
    /// Turn a group into a component or back, in place (no wrapper around it). A definition
    /// shared with other copies gets its own first. A default name (`Group#3`) becomes the next
    /// default of the new kind; a name the user gave is kept.
    pub fn convert_instance(&mut self, path: &Path, instance: InstanceId, kind: DefinitionKind) -> bool {
        let Some(definition) = self.container(path).and_then(|c| c.instance(instance)).map(|i| i.definition) else { return false };
        let Some(def) = self.definition(definition) else { return false };
        if def.kind == kind {
            return false;
        }
        let definition = if self.instance_count(definition) > 1 {
            let new = DefinitionId(self.definitions.insert(def.clone()));
            if let Some(inst) = self.container_mut(path).and_then(|c| c.instance_mut(instance)) {
                inst.definition = new;
            }
            new
        } else {
            definition
        };
        let default_name = |name: &str| ["Group#", "Component#"].iter().any(|p| name.strip_prefix(p).is_some_and(|n| n.parse::<u32>().is_ok()));
        let rename = self.definition(definition).is_some_and(|d| default_name(&d.name));
        let name = match kind {
            DefinitionKind::Group if rename => {
                self.next_group += 1;
                Some(format!("Group#{}", self.next_group))
            }
            DefinitionKind::Component if rename => {
                self.next_component += 1;
                Some(format!("Component#{}", self.next_component))
            }
            _ => None,
        };
        if let Some(def) = self.definition_mut(definition) {
            def.kind = kind;
            if let Some(name) = name {
                def.name = name;
            }
        }
        true
    }

    /// Give `instance` its own copy of its definition when other instances share it (group or
    /// component); returns the definition it has now.
    pub fn make_unique(&mut self, path: &Path, instance: InstanceId) -> Option<DefinitionId> {
        let definition = self.container(path)?.instance(instance)?.definition;
        if self.instance_count(definition) < 2 {
            return Some(definition);
        }
        let copy = self.definition(definition)?.clone();
        let new = DefinitionId(self.definitions.insert(copy));
        self.container_mut(path)?.instance_mut(instance)?.definition = new;
        Some(new)
    }

    pub fn make_unique_if_group(&mut self, path: &Path, instance: InstanceId) {
        let Some(container) = self.container(path) else { return };
        let Some(inst) = container.instance(instance) else { return };
        let definition = inst.definition;
        let Some(def) = self.definition(definition) else { return };
        if def.kind != DefinitionKind::Group || self.instance_count(definition) < 2 {
            return;
        }
        let copy = def.clone();
        let new = DefinitionId(self.definitions.insert(copy));
        if let Some(inst) = self.container_mut(path).and_then(|c| c.instance_mut(instance)) {
            inst.definition = new;
        }
    }

    /// The eight corners of an instance's bounding box, in its container's coordinates.
    pub fn instance_box_corners(&self, instance: &Instance) -> Vec<DVec3> {
        let Some((lo, hi)) = self.definition_bounds(instance.definition) else { return Vec::new() };
        (0..8)
            .map(|i| {
                let corner = DVec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
                instance.transform.transform_point3(corner)
            })
            .collect()
    }

    /// A definition's bounding box in its own coordinates, nested instances included.
    pub fn definition_bounds(&self, definition: DefinitionId) -> Option<(DVec3, DVec3)> {
        let def = self.definition(definition)?;
        let mut points: Vec<DVec3> = def.container.model.vertices().map(|(_, p)| p).collect();
        for (_, inst) in def.container.instances() {
            points.extend(self.instance_box_corners(inst));
        }
        let lo = points.iter().copied().reduce(DVec3::min)?;
        let hi = points.iter().copied().reduce(DVec3::max)?;
        Some((lo, hi))
    }

    /// How many guides, dimensions and pieces of text stand in the drawing, counted **once per
    /// placement**: a group holding a dimension and placed twice shows that dimension twice, and
    /// what is on the drawing is what a reader would miss.
    ///
    /// One answer rather than two, because two things ask it and they have to agree: the
    /// round-trip measurement ([`crate::roundtrip::Facts`]) counts all of them, and the read-back
    /// takes the top level away from this to say how many are somewhere a recipe can't reach
    /// ([`crate::recipe_of`]).
    pub fn guides_placed(&self) -> usize {
        self.guides_in(&self.root, 0)
    }

    fn guides_in(&self, container: &Container, depth: usize) -> usize {
        let mut found = container.model.guides().count();
        // A drawing can't hold a group inside itself, but a hand-edited file could say so, and
        // counting is not worth a stack overflow.
        if depth >= 64 {
            return found;
        }
        for (_, instance) in container.instances() {
            if let Some(def) = self.definition(instance.definition) {
                found += self.guides_in(&def.container, depth + 1);
            }
        }
        found
    }

    /// Bounds of everything, in world coordinates.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut points: Vec<DVec3> = self.root.model.vertices().map(|(_, p)| p).collect();
        for (_, inst) in self.root.instances() {
            points.extend(self.instance_box_corners(inst));
        }
        let lo = points.iter().copied().reduce(DVec3::min)?;
        let hi = points.iter().copied().reduce(DVec3::max)?;
        Some((lo, hi))
    }
}

/// Who owns a piece of geometry in a [`View`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// Geometry of the container being edited, with the same ids as its model.
    Active,
    /// Inside this instance of the container being edited.
    Instance(InstanceId),
    /// Outside the container being edited (its parents and their other instances).
    Outside,
}

/// Every piece of geometry in the drawing flattened into one [`Model`], in the coordinates of
/// the container being edited. Picking, snapping and drawing all work on this. The edited
/// container's own geometry keeps its ids, so picks on it can be used to edit it directly.
#[derive(Clone, Debug, Default)]
pub struct View {
    model: Model,
    /// Where each owner's appended geometry starts (first vertex, first edge, first face), who
    /// owns it, and the material it inherits from its enclosing groups.
    segments: Vec<Segment>,
    /// The material the edited container's own geometry inherits (from the open groups).
    active_paint: Option<MaterialId>,
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    start: (VertexId, EdgeId, FaceId, GuideId),
    owner: Owner,
    paint: Option<MaterialId>,
}

impl View {
    pub fn build(scene: &Scene, path: &Path) -> Self {
        let Some(active) = scene.container(path) else { return Self::default() };
        // What each depth of the open-group path inherits: the innermost painted group wins.
        let mut inherited = vec![None; path.len() + 1];
        for depth in 0..path.len() {
            let own = scene.container(&path[..depth]).and_then(|c| c.instance(path[depth])).and_then(|i| i.material);
            inherited[depth + 1] = own.or(inherited[depth]);
        }
        let mut view = Self { model: active.model.clone(), segments: Vec::new(), active_paint: inherited[path.len()] };
        for (id, inst) in active.instances() {
            view.append_instance(scene, inst, &DAffine3::IDENTITY, Owner::Instance(id), view.active_paint);
        }
        // Everything outside, brought into the edited container's coordinates.
        let to_local = scene.transform(path).inverse();
        for depth in 0..path.len() {
            let Some(container) = scene.container(&path[..depth]) else { break };
            let transform = to_local * scene.transform(&path[..depth]);
            view.append_model(&container.model, &transform, Owner::Outside, inherited[depth]);
            for (id, inst) in container.instances() {
                if id != path[depth] {
                    view.append_instance(scene, inst, &transform, Owner::Outside, inherited[depth]);
                }
            }
        }
        // View > Guides, Dimensions or Text off: none to draw, pick or snap to.
        if scene.guides_hidden || scene.dimensions_hidden || scene.text_hidden {
            view.model.remove_guides(|g| scene.guide_hidden(g));
        }
        view
    }

    fn append_model(&mut self, model: &Model, transform: &DAffine3, owner: Owner, paint: Option<MaterialId>) {
        self.segments.push(Segment { start: self.model.next_ids(), owner, paint });
        self.model.append(model, transform);
    }

    /// Hidden instances are left out entirely: not drawn, picked or snapped to. Except one hidden
    /// on its own with View > Hidden Objects on, which is in so that it can be clicked and
    /// unhidden -- the renderer draws it faded from the scene, so it reads as a ghost.
    fn append_instance(&mut self, scene: &Scene, instance: &Instance, parent: &DAffine3, owner: Owner, inherited: Option<MaterialId>) {
        if !scene.is_drawn(instance) {
            return;
        }
        let Some(definition) = scene.definition(instance.definition) else { return };
        let transform = *parent * instance.transform;
        let paint = instance.material.or(inherited);
        self.append_model(&definition.container.model, &transform, owner, paint);
        for (_, nested) in definition.container.instances() {
            self.append_instance(scene, nested, &transform, owner, paint);
        }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    fn segment_where(&self, is_past: impl Fn(&(VertexId, EdgeId, FaceId, GuideId)) -> bool) -> Option<&Segment> {
        // Segments are appended in id order, so the ones an id is past form a prefix.
        let past = self.segments.partition_point(|s| is_past(&s.start));
        past.checked_sub(1).map(|i| &self.segments[i])
    }

    fn owner_where(&self, is_past: impl Fn(&(VertexId, EdgeId, FaceId, GuideId)) -> bool) -> Owner {
        self.segment_where(is_past).map_or(Owner::Active, |s| s.owner)
    }

    /// The material a face shows: its own paint, else its enclosing group's, else `None` (the
    /// default material).
    pub fn face_material(&self, id: FaceId) -> Option<MaterialId> {
        let own = self.model.face(id)?.material;
        own.or_else(|| self.segment_where(|start| id >= start.2).map_or(self.active_paint, |s| s.paint))
    }

    pub fn vertex_owner(&self, id: VertexId) -> Owner {
        self.owner_where(|start| id >= start.0)
    }

    pub fn owner(&self, entity: Entity) -> Owner {
        match entity {
            Entity::Edge(id) => self.owner_where(|start| id >= start.1),
            Entity::Face(id) => self.owner_where(|start| id >= start.2),
            Entity::Instance(id) => Owner::Instance(id),
            Entity::Guide(id) => self.owner_where(|start| id >= start.3),
        }
    }

    /// What picking `entity` (of this view) selects in the edited container: the entity itself,
    /// the instance it's inside, or nothing for geometry outside.
    pub fn resolve(&self, entity: Entity) -> Option<Entity> {
        match self.owner(entity) {
            Owner::Active => Some(entity),
            Owner::Instance(id) => Some(Entity::Instance(id)),
            Owner::Outside => None,
        }
    }

    /// The view's vertices belonging to `entities` of the edited container (instances bring all
    /// their geometry).
    pub fn vertices_of(&self, entities: &[Entity]) -> BTreeSet<VertexId> {
        let instances: BTreeSet<InstanceId> = entities.iter().filter_map(|e| if let Entity::Instance(i) = e { Some(*i) } else { None }).collect();
        let mut vertices = self.model.entity_vertices(entities.iter().copied().filter(|e| self.owner(*e) == Owner::Active));
        vertices.extend(self.model.vertices().map(|(v, _)| v).filter(|&v| matches!(self.vertex_owner(v), Owner::Instance(i) if instances.contains(&i))));
        vertices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An 8' 2x4 at `at` as loose geometry in `container`.
    fn board(container: &mut Container, at: DVec3) -> Vec<Entity> {
        let face = container.model.add_rectangle(at, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z).unwrap();
        container.model.push_pull(face, 96.0).unwrap();
        container.model.connected(Entity::Face(face)).into_iter().collect()
    }

    /// Searching the tree keeps what matches and the groups above it: hiding a group would
    /// hide the match inside it, and a drawing of 886 imported parts can't be read by eye --
    /// which is how somebody came to be hunting for a component called "Componente#9".
    #[test]
    fn a_search_keeps_a_match_and_the_groups_it_is_inside() {
        let mut scene = Scene::default();
        let name = |scene: &mut Scene, id: InstanceId, called: &str| {
            let def = scene.root.instance(id).unwrap().definition;
            scene.definition_mut(def).unwrap().name = called.to_owned();
        };
        let leg = board(&mut scene.root, DVec3::ZERO);
        let leg = scene.group(&[], &leg, DefinitionKind::Group).unwrap();
        name(&mut scene, leg, "Componente#9");
        let case = scene.group(&[], &[Entity::Instance(leg)], DefinitionKind::Group).unwrap();
        name(&mut scene, case, "Carcase");
        let other = board(&mut scene.root, DVec3::X * 40.0);
        let other = scene.group(&[], &other, DefinitionKind::Group).unwrap();
        name(&mut scene, other, "Worktop");

        let def_of = |scene: &Scene, id: InstanceId| scene.root.instance(id).unwrap().definition;
        let keep = scene.definitions_matching("componente");
        assert!(keep.contains(&def_of(&scene, case)), "the group above the match stays, or the match is hidden with it");
        assert!(!keep.contains(&def_of(&scene, other)), "and what has nothing to do with it goes");
        // The match itself is in there too, nested though it is.
        let inner = scene.definition(def_of(&scene, case)).unwrap().container.instances().next().unwrap().1.definition;
        assert!(keep.contains(&inner), "the match itself");

        // Case is ignored, a part of a name is enough, and nothing typed is asked of nobody.
        assert_eq!(scene.definitions_matching("WORKTOP").len(), 1);
        assert!(scene.definitions_matching("#9").contains(&inner), "part of a name finds it");
        assert!(scene.definitions_matching("nothing here").is_empty(), "nothing matched");
        assert!(scene.definitions_matching("   ").is_empty(), "and nothing asked");
    }

    /// What stands in for a selection outside the window: the same two questions -- which things
    /// carry this tag, which are painted this -- asked of the whole drawing at once, because a
    /// program has no container open to scope them to.
    #[test]
    fn a_program_asks_the_whole_drawing_what_is_walnut_and_what_is_tagged() {
        let mut scene = Scene::default();
        let walnut = scene.add_material(Material::new("Walnut", [110, 74, 46], MaterialKind::SolidWood, true));
        let maple = scene.add_material(Material::new("Maple", [235, 210, 160], MaterialKind::SolidWood, true));
        let roof = scene.add_tag_folder("Roof", None);
        let rafters = scene.add_tag("Rafters");
        assert!(scene.move_tag(rafters, Some(roof)));

        // A walnut rafter out at the top level, and a case holding a maple one inside it, so a
        // tag and a material are each used in two containers -- where the window can only ever
        // catch half.
        let out = board(&mut scene.root, DVec3::ZERO);
        let out = scene.group(&[], &out, DefinitionKind::Group).unwrap();
        scene.root.instance_mut(out).unwrap().tag = Some(rafters);
        scene.root.instance_mut(out).unwrap().material = Some(walnut);
        scene.definition_mut(scene.root.instance(out).unwrap().definition).unwrap().name = "Rafter".to_owned();

        let inner = board(&mut scene.root, DVec3::X * 20.0);
        let inner = scene.group(&[], &inner, DefinitionKind::Group).unwrap();
        scene.definition_mut(scene.root.instance(inner).unwrap().definition).unwrap().name = "Rafter".to_owned();
        let case = scene.group(&[], &[Entity::Instance(inner)], DefinitionKind::Group).unwrap();
        scene.definition_mut(scene.root.instance(case).unwrap().definition).unwrap().name = "Case".to_owned();
        let within = scene.definition(scene.root.instance(case).unwrap().definition).unwrap().container.instances().next().unwrap().0;
        let def = scene.root.instance(case).unwrap().definition;
        let held = scene.definition_mut(def).unwrap().container.instance_mut(within).unwrap();
        held.tag = Some(rafters);
        held.material = Some(maple);

        let names = |found: &[Placed]| found.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&scene.placed()), vec!["Rafter", "Case", "Rafter"], "every placement, the nested one included");

        let walnut_things = scene.select(None, Some("walnut"), false);
        assert_eq!(names(&walnut_things), vec!["Rafter"], "case ignored");
        assert_eq!(walnut_things[0].tag.as_deref(), Some("Roof / Rafters"), "the tag said with the folder it lives in");

        let tagged = scene.select(Some("Rafters"), None, false);
        assert_eq!(names(&tagged), vec!["Rafter", "Rafter"], "both, in two containers: no selection could hold these at once");
        assert_eq!(tagged[1].inside, vec!["Case"], "where the second one lives");
        assert_eq!(tagged[1].material.as_deref(), Some("Maple"));
        assert_eq!(names(&scene.select(Some("Roof"), None, false)), vec!["Rafter", "Rafter"], "a folder means every tag in it");
        assert_eq!(names(&scene.select(Some("Roof / Rafters"), None, false)), vec!["Rafter", "Rafter"], "or its whole path");

        // Both at once, and the two words for carrying nothing.
        assert_eq!(names(&scene.select(Some("Rafters"), Some("Maple"), false)), vec!["Rafter"]);
        assert_eq!(names(&scene.select(Some(UNTAGGED), None, false)), vec!["Case"], "what you forgot to tag");
        assert_eq!(names(&scene.select(None, Some(DEFAULT_PAINT), false)), vec!["Case"], "what you forgot to paint");

        // Inverted: everything else, which is Invert Selection.
        assert_eq!(names(&scene.select(None, Some("Walnut"), true)), vec!["Case", "Rafter"]);

        // A hidden thing is listed and marked, not left out: a program asking what is walnut
        // wants the lot, and the window's own Select leaves hidden things be.
        scene.tag_mut(rafters).unwrap().visible = false;
        let all = scene.select(Some("Rafters"), None, false);
        assert!(all.iter().all(|p| p.hidden), "the tag is off, so neither is in the drawing as it stands");
    }

    #[test]
    fn grouping_moves_geometry_into_a_definition() {
        let mut scene = Scene::default();
        let entities = board(&mut scene.root, DVec3::new(10.0, 5.0, 0.0));
        let group = scene.group(&[], &entities, DefinitionKind::Group).unwrap();
        assert!(scene.root.model.is_empty());
        let inst = *scene.root.instance(group).unwrap();
        assert_eq!(inst.transform.translation, DVec3::new(10.0, 5.0, 0.0));
        let def = scene.definition(inst.definition).unwrap();
        assert_eq!(def.name, "Group#1");
        assert_eq!(def.container.model.faces().count(), 6);
        assert_eq!(scene.definition_bounds(inst.definition), Some((DVec3::ZERO, DVec3::new(1.5, 3.5, 96.0))));
        assert_eq!(scene.bounds(), Some((DVec3::new(10.0, 5.0, 0.0), DVec3::new(11.5, 8.5, 96.0))));
    }

    #[test]
    fn view_flattens_instances_and_resolves_picks_to_them() {
        let mut scene = Scene::default();
        let a = board(&mut scene.root, DVec3::ZERO);
        let group = scene.group(&[], &a, DefinitionKind::Group).unwrap();
        board(&mut scene.root, DVec3::new(20.0, 0.0, 0.0));
        let view = View::build(&scene, &[]);
        assert_eq!(view.model().faces().count(), 12);
        // Loose geometry keeps its ids; the group's resolves to the instance.
        let loose_face = scene.root.model.faces().next().unwrap().0;
        assert_eq!(view.resolve(Entity::Face(loose_face)), Some(Entity::Face(loose_face)));
        let grouped = view.model().faces().map(|(id, _)| Entity::Face(id)).find(|&e| view.owner(e) != Owner::Active).unwrap();
        assert_eq!(view.resolve(grouped), Some(Entity::Instance(group)));
        assert_eq!(view.vertices_of(&[Entity::Instance(group)]).len(), 8);
    }

    #[test]
    fn editing_inside_sees_the_outside_in_local_coordinates() {
        let mut scene = Scene::default();
        let a = board(&mut scene.root, DVec3::new(10.0, 0.0, 0.0));
        let group = scene.group(&[], &a, DefinitionKind::Group).unwrap();
        board(&mut scene.root, DVec3::new(20.0, 0.0, 0.0));
        let view = View::build(&scene, &[group]);
        // The group's own geometry is active, at local coordinates.
        let active: Vec<_> = view.model().vertices().filter(|(v, _)| view.vertex_owner(*v) == Owner::Active).collect();
        assert_eq!(active.len(), 8);
        assert!(active.iter().all(|(_, p)| p.x <= 1.5));
        // The loose board outside is 10" further along, relative to the group.
        let outside_min_x = view.model().vertices().filter(|(v, _)| view.vertex_owner(*v) == Owner::Outside).map(|(_, p)| p.x).fold(f64::INFINITY, f64::min);
        assert_eq!(outside_min_x, 10.0);
    }

    #[test]
    fn copying_a_group_shares_until_edited_components_stay_shared() {
        let mut scene = Scene::default();
        let a = board(&mut scene.root, DVec3::ZERO);
        let group = scene.group(&[], &a, DefinitionKind::Group).unwrap();
        let inst = *scene.root.instance(group).unwrap();
        let copy = scene.root.add_instance(Instance { transform: DAffine3::from_translation(DVec3::X * 16.0), ..inst });
        assert_eq!(scene.instance_count(inst.definition), 2);
        scene.make_unique_if_group(&[], copy);
        assert_ne!(scene.root.instance(copy).unwrap().definition, inst.definition);

        let b = board(&mut scene.root, DVec3::new(0.0, 20.0, 0.0));
        let leg = scene.group(&[], &b, DefinitionKind::Component).unwrap();
        let leg_inst = *scene.root.instance(leg).unwrap();
        let other = scene.root.add_instance(Instance { transform: DAffine3::from_translation(DVec3::X * 16.0), ..leg_inst });
        scene.make_unique_if_group(&[], other);
        assert_eq!(scene.root.instance(other).unwrap().definition, leg_inst.definition);
    }

    #[test]
    fn grouping_a_group_nests_it_and_explode_restores() {
        let mut scene = Scene::default();
        let a = board(&mut scene.root, DVec3::new(5.0, 0.0, 0.0));
        let inner = scene.group(&[], &a, DefinitionKind::Group).unwrap();
        let outer = scene.group(&[], &[Entity::Instance(inner)], DefinitionKind::Group).unwrap();
        assert_eq!(scene.root.instances().count(), 1);
        assert_eq!(scene.bounds(), Some((DVec3::new(5.0, 0.0, 0.0), DVec3::new(6.5, 3.5, 96.0))));
        let added = scene.explode(&[], outer);
        assert_eq!(added, vec![Entity::Instance(added_instance(&added))]);
        let exploded = scene.explode(&[], added_instance(&added));
        assert_eq!(exploded.iter().filter(|e| matches!(e, Entity::Face(_))).count(), 6);
        assert_eq!(scene.bounds(), Some((DVec3::new(5.0, 0.0, 0.0), DVec3::new(6.5, 3.5, 96.0))));
    }

    fn added_instance(added: &[Entity]) -> InstanceId {
        added.iter().find_map(|e| if let Entity::Instance(i) = e { Some(*i) } else { None }).unwrap()
    }
}

#[cfg(test)]
mod tag_folder_tests {
    use super::*;

    #[test]
    fn a_hidden_folder_hides_whats_in_it() {
        let mut scene = Scene::default();
        let deck = scene.add_tag_folder("Deck", None);
        let framing = scene.add_tag_folder("Framing", Some(deck));
        let joist = scene.add_tag("Joist");
        assert!(scene.move_tag(joist, Some(framing)));
        assert_eq!(scene.tag_path(joist), "Deck / Framing / Joist");
        let instance = Instance { definition: DefinitionId(0), transform: DAffine3::IDENTITY, tag: Some(joist), material: None, hidden: false, locked: false };
        assert!(scene.is_visible(&instance));
        scene.tag_mut(deck).unwrap().visible = false;
        assert!(!scene.is_visible(&instance), "hidden two folders up");
    }

    #[test]
    fn folders_cant_go_inside_themselves_and_tags_arent_folders() {
        let mut scene = Scene::default();
        let outer = scene.add_tag_folder("Outer", None);
        let inner = scene.add_tag_folder("Inner", Some(outer));
        let tag = scene.add_tag("Joist");
        assert!(!scene.move_tag(outer, Some(inner)), "into its own folder");
        assert!(!scene.move_tag(outer, Some(outer)));
        assert!(!scene.move_tag(inner, Some(tag)), "a tag isn't a folder");
        assert!(scene.move_tag(inner, None), "out to the top");
    }

    #[test]
    fn deleting_a_folder_moves_its_tags_up() {
        let mut scene = Scene::default();
        let outer = scene.add_tag_folder("Outer", None);
        let inner = scene.add_tag_folder("Inner", Some(outer));
        let tag = scene.add_tag("Joist");
        scene.move_tag(tag, Some(inner));
        scene.remove_tag(inner);
        assert_eq!(scene.tag(tag).unwrap().parent, Some(outer));
    }
}
