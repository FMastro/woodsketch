//! A model plus its selection and undo history.

use std::collections::{BTreeMap, BTreeSet};

use glam::{DAffine3, DVec3};

use crate::scene::{Container, DefinitionId, DefinitionKind, Instance, InstanceId, Material, MaterialId, MaterialKind, Scene, TagId, View};
use crate::{EdgeId, Entity, FaceId, Model, MoveError, PushPullError, VertexId};

/// Snapshots kept for undo. Models are small enough that whole-model snapshots are cheap.
const MAX_UNDO: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection(BTreeSet<Entity>);

impl Selection {
    pub fn contains(&self, entity: Entity) -> bool {
        self.0.contains(&entity)
    }

    pub fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.0.iter().copied()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn extend(&mut self, entities: impl IntoIterator<Item = Entity>) {
        self.0.extend(entities);
    }

    pub fn remove(&mut self, entities: impl IntoIterator<Item = Entity>) {
        for entity in entities {
            self.0.remove(&entity);
        }
    }

    pub fn toggle(&mut self, entities: impl IntoIterator<Item = Entity>) {
        for entity in entities {
            if !self.0.remove(&entity) {
                self.0.insert(entity);
            }
        }
    }
}

/// What undo restores: the drawing and which group was being edited.
#[derive(Clone, Default)]
struct State {
    scene: Scene,
    path: Vec<InstanceId>,
}

pub struct Document {
    state: State,
    selection: Selection,
    undo: Vec<State>,
    redo: Vec<State>,
    /// The whole drawing flattened for picking, snapping and drawing; rebuilt on every change.
    view: View,
    model_version: u64,
    /// The key of the last merging edit, while further edits with it join the same undo step.
    coalescing: Option<String>,
    version: u64,
    /// Tells this drawing apart from others opened in the same run (for pasting).
    drawing: u64,
    /// Set while a drawing is being built from a recipe, which turns off the two things every
    /// edit does for the window's sake. See [`Document::start_building`].
    building: bool,
}

static NEXT_DRAWING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Default for Document {
    fn default() -> Self {
        let state = State::default();
        let view = View::build(&state.scene, &state.path);
        Self {
            state,
            selection: Selection::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            view,
            model_version: 0,
            coalescing: None,
            version: 0,
            drawing: NEXT_DRAWING.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            building: false,
        }
    }
}

/// A part's reference marks to draw over it ([`Document::reference_marks`]).
#[derive(Clone, Debug, Default)]
pub struct ReferenceMarks {
    pub face: Option<[DVec3; 4]>,
    pub edge: Option<[DVec3; 2]>,
    /// The face mark, the edge mark and the end's line, as polylines.
    pub symbols: Vec<Vec<DVec3>>,
}

impl Document {
    /// A document for a drawing just opened: top level, nothing selected, no undo history.
    pub fn from_scene(scene: Scene) -> Self {
        let mut doc = Self::default();
        doc.state.scene = scene;
        doc.changed();
        doc
    }

    pub(crate) fn drawing(&self) -> u64 {
        self.drawing
    }

    pub fn scene(&self) -> &Scene {
        &self.state.scene
    }

    /// Where the camera stands, to be written with the drawing (`Scene::camera`).
    pub fn camera(&self) -> Option<&woodsketch_view::OrbitCamera> {
        self.state.scene.camera.as_ref()
    }

    /// Remember where the camera stands, for the next save. **Not an edit:** it changes nothing
    /// about the drawing, so it starts no undo step and doesn't bump `model_version`, which is
    /// what the title bar's `*` and "Save changes?" are decided by -- looking at a drawing from
    /// somewhere else is not a change to it, and being asked to save because you orbited would
    /// be a lie. The window writes it in just before saving, so what lands in the file is where
    /// the view actually is rather than wherever it was when something last called this.
    pub fn set_camera(&mut self, camera: woodsketch_view::OrbitCamera) {
        self.state.scene.camera = Some(camera);
    }

    /// Where the sun stands and how its shadows are drawn (`Scene::shadows`).
    pub fn shadows(&self) -> crate::sun::Shadows {
        self.state.scene.shadows
    }

    /// Move the sun. **Not an edit**, for the same reason as [`Document::set_camera`]: dragging
    /// the time slider is looking at the drawing in a different light, not changing it, and
    /// sixty undo steps for one drag would bury whatever was being worked on. It is saved with
    /// the drawing all the same, so the piece opens in the light it was left in.
    pub fn set_shadows(&mut self, shadows: crate::sun::Shadows) {
        self.state.scene.shadows = shadows;
    }

    /// The groups being edited, outermost first; empty at the top level.
    pub fn path(&self) -> &[InstanceId] {
        &self.state.path
    }

    /// The names of the open groups and components, outermost first.
    pub fn path_names(&self) -> Vec<String> {
        let scene = &self.state.scene;
        let path = &self.state.path;
        (0..path.len())
            .filter_map(|depth| {
                let instance = scene.container(&path[..depth])?.instance(path[depth])?;
                scene.definition(instance.definition).map(|d| d.name.clone())
            })
            .collect()
    }

    /// The box around everything in the open group, in its own coordinates (SketchUp draws it
    /// dashed while you edit inside). `None` at the top level or for an empty group.
    pub fn editing_box(&self) -> Option<(DVec3, DVec3)> {
        if self.state.path.is_empty() {
            return None;
        }
        let container = self.container();
        let points = container.model.vertices().map(|(_, p)| p).chain(container.instances().flat_map(|(_, inst)| self.state.scene.instance_box_corners(inst)));
        points.fold(None, |acc, p| Some(acc.map_or((p, p), |(lo, hi): (DVec3, DVec3)| (lo.min(p), hi.max(p)))))
    }

    /// The container being edited.
    pub fn container(&self) -> &Container {
        self.state.scene.container(&self.state.path).unwrap_or(&self.state.scene.root)
    }

    /// Loose geometry of the container being edited, in its own coordinates.
    pub fn model(&self) -> &Model {
        &self.container().model
    }

    pub fn view(&self) -> &View {
        debug_assert!(!self.building, "the flattened view is stale while a drawing is being built");
        &self.view
    }

    /// Coordinates of the container being edited → world coordinates.
    pub fn context_transform(&self) -> DAffine3 {
        self.state.scene.transform(&self.state.path)
    }

    /// Bounds of the whole drawing, in world coordinates.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        self.state.scene.bounds()
    }

    /// Rename a group or component (its definition, so every copy of a component shares the
    /// name). Typing a name merges into one undo step.
    pub fn rename_instance(&mut self, id: InstanceId, name: &str) {
        let Some(definition) = self.container().instance(id).map(|i| i.definition) else { return };
        let name = name.trim();
        if name.is_empty() || self.instance_name(id) == Some(name) {
            return;
        }
        self.edit_scene_merging(&format!("rename {definition:?}"), |scene, _| {
            if let Some(def) = scene.definition_mut(definition) {
                def.name = name.to_owned();
            }
        });
    }

    /// A text note's words, in the container being edited.
    pub fn note_text(&self, id: crate::GuideId) -> Option<&str> {
        match self.model().guide(id)? {
            crate::Guide::Text { text, .. } => Some(text),
            _ => None,
        }
    }

    /// Change a text note's words (typing merges into one undo step). Blank words are refused.
    pub fn set_note_text(&mut self, id: crate::GuideId, text: &str) {
        let text = text.trim();
        if text.is_empty() || self.note_text(id).is_none_or(|t| t == text) {
            return;
        }
        self.edit_scene_merging(&format!("note {id:?}"), |scene, path| {
            let model = &mut scene.container_mut(path).expect("the editing path stays valid").model;
            model.set_note_text(id, text);
        });
    }

    /// A group's or component's woodworking properties (grain, cut).
    pub fn part_info(&self, id: InstanceId) -> Option<crate::part::PartInfo> {
        let definition = self.container().instance(id)?.definition;
        self.state.scene.definition(definition).map(|d| d.part)
    }

    /// Change a group's or component's woodworking properties (shared by every copy of a
    /// component), as one undo step.
    pub fn edit_part(&mut self, id: InstanceId, change: impl FnOnce(&mut crate::part::PartInfo)) {
        let Some(definition) = self.container().instance(id).map(|i| i.definition) else { return };
        let Some(mut info) = self.part_info(id) else { return };
        change(&mut info);
        if self.part_info(id) == Some(info) {
            return;
        }
        self.edit_scene(|scene, _| {
            if let Some(def) = scene.definition_mut(definition) {
                def.part = info;
            }
        });
    }

    /// The size of a group or component as a part (`[length, width, thickness]`, length along
    /// the grain), or `None` for an assembly of other parts.
    pub fn part_size(&self, id: InstanceId) -> Option<crate::part::PartSize> {
        let instance = self.container().instance(id)?;
        let linear = self.context_transform().matrix3 * instance.transform.matrix3;
        self.state.scene.part_size(instance.definition, linear)
    }

    /// A line through the middle of a part along its grain, in the edited container's
    /// coordinates (most of its length), for showing the grain direction. `None` for assemblies.
    pub fn grain_line(&self, id: InstanceId) -> Option<[DVec3; 2]> {
        let instance = *self.container().instance(id)?;
        let def = self.state.scene.definition(instance.definition)?;
        let extents = self.part_extents(id)?;
        let (lo, hi) = def.container.model.bounds()?;
        let axis = def.part.grain.map_or_else(|| (0..3).max_by(|&a, &b| extents[a].total_cmp(&extents[b])).unwrap_or(0), crate::part::PartAxis::index);
        let center = (lo + hi) * 0.5;
        let half = DVec3::AXES[axis] * (hi - lo)[axis] * 0.4;
        Some([center - half, center + half].map(|p| instance.transform.transform_point3(p)))
    }

    /// Set a part's reference face or edge from the side of it facing `normal` (in its own axes,
    /// as clicked): one of its wide faces sets the face, one of its long edges the edge. Says
    /// which it set; an end, or an assembly, can't be one.
    pub fn set_reference(&mut self, id: InstanceId, normal: DVec3) -> Result<&'static str, &'static str> {
        let (Some(extents), Some(info)) = (self.part_extents(id), self.part_info(id)) else {
            return Err("Pick a face of a single part.");
        };
        let [_, width, thickness] = crate::part::axes(extents, &info);
        let side = crate::part::Side::facing(normal);
        let axis = side.axis.index();
        if axis == thickness {
            self.edit_part(id, |p| p.reference_face = Some(side));
            Ok("Reference face set: it's measured from this face.")
        } else if axis == width {
            self.edit_part(id, |p| p.reference_edge = Some(side));
            Ok("Reference edge set: it's measured from this edge.")
        } else {
            self.edit_part(id, |p| p.reference_end = Some(side));
            Ok("Reference end set: lengths are measured from this end.")
        }
    }

    /// Where a part's reference face, edge and end are, in the edited container's coordinates: an
    /// outline just inside the face, a line along the middle of the edge, and the woodworker's
    /// marks: the face mark's loop running to the edge, the edge mark's caret pointing to the face,
    /// and a line across the reference end.
    pub fn reference_marks(&self, id: InstanceId) -> ReferenceMarks {
        let none = ReferenceMarks::default();
        let (Some(instance), Some(extents), Some(info)) = (self.container().instance(id).copied(), self.part_extents(id), self.part_info(id)) else {
            return none;
        };
        let Some((lo, hi)) = self.state.scene.definition(instance.definition).and_then(|d| d.container.model.bounds()) else { return none };
        let [l, w, t] = crate::part::axes(extents, &info);
        let at = |side: crate::part::Side| if side.positive { hi[side.axis.index()] } else { lo[side.axis.index()] };
        let place = |p: DVec3| instance.transform.transform_point3(p);
        let point = |coords: [(usize, f64); 3]| {
            let mut p = DVec3::ZERO;
            for (axis, v) in coords {
                p[axis] = v;
            }
            p
        };
        let inset = |axis: usize, k: f64| lo[axis] + (hi[axis] - lo[axis]) * k;
        let face = info.reference_face.filter(|s| s.axis.index() == t).map(|side| {
            let z = at(side);
            [(0.12, 0.2), (0.88, 0.2), (0.88, 0.8), (0.12, 0.8)].map(|(a, b)| place(point([(l, inset(l, a)), (w, inset(w, b)), (t, z)])))
        });
        let edge = info.reference_edge.filter(|s| s.axis.index() == w).map(|side| {
            let y = at(side);
            [0.12, 0.88].map(|a| place(point([(l, inset(l, a)), (w, y), (t, inset(t, 0.5))])))
        });
        let middle = (lo + hi) * 0.5;
        let mut symbols = Vec::new();
        if let Some(face) = info.reference_face.filter(|s| s.axis.index() == t) {
            let r = (hi[l] - lo[l]).min(hi[w] - lo[w]) * 0.12;
            let tail = info.reference_edge.filter(|s| s.axis.index() == w).map_or(-(hi[w] - lo[w]) * 0.35, |e| (at(e) - middle[w]) * 0.9);
            let z = at(face);
            symbols.push(crate::part::face_mark(r, tail).into_iter().map(|p| place(point([(l, middle[l] + p.x), (w, middle[w] + p.y), (t, z)]))).collect());
        }
        if let Some(edge) = info.reference_edge.filter(|s| s.axis.index() == w) {
            let r = (hi[t] - lo[t]) * 0.35;
            let toward = info.reference_face.filter(|s| s.axis.index() == t).map_or(-1.0, |f| if f.positive { 1.0 } else { -1.0 });
            let y = at(edge);
            symbols.push(crate::part::edge_mark(r, toward).into_iter().map(|p| place(point([(l, middle[l] + p.x), (w, y), (t, middle[t] + p.y)]))).collect());
        }
        if let Some(end) = info.reference_end.filter(|s| s.axis.index() == l) {
            let x = at(end);
            symbols.push([0.15, 0.85].iter().map(|&k| place(point([(l, x), (w, inset(w, k)), (t, middle[t])]))).collect());
        }
        ReferenceMarks { face, edge, symbols }
    }

    /// How long a part is along each of its own axes (red, green, blue), or `None` for an
    /// assembly.
    pub fn part_extents(&self, id: InstanceId) -> Option<DVec3> {
        let instance = self.container().instance(id)?;
        let linear = self.context_transform().matrix3 * instance.transform.matrix3;
        crate::part::extents(self.state.scene.definition(instance.definition)?, linear)
    }

    /// Change the drawing's stock sizes and kerf. Edits merge into one undo step.
    pub fn set_cut_settings(&mut self, settings: crate::cutplan::Settings) {
        if self.state.scene.cut_settings == settings {
            return;
        }
        self.edit_scene_merging("cut settings", |scene, _| scene.cut_settings = settings);
    }

    pub fn instance_name(&self, id: InstanceId) -> Option<&str> {
        let instance = self.container().instance(id)?;
        self.state.scene.definition(instance.definition).map(|d| d.name.as_str())
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    pub fn selection_mut(&mut self) -> &mut Selection {
        self.version += 1;
        &mut self.selection
    }

    /// Changes whenever the drawing, the selection or the editing context changes.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Changes whenever the drawing changes, including undo and redo.
    pub fn model_version(&self) -> u64 {
        self.model_version
    }

    /// Change the loose geometry being edited, as one undoable step.
    pub fn edit<R>(&mut self, change: impl FnOnce(&mut Model) -> R) -> R {
        self.edit_container(|container| change(&mut container.model))
    }

    /// Change the container being edited (geometry and instances), as one undoable step.
    pub fn edit_container<R>(&mut self, change: impl FnOnce(&mut Container) -> R) -> R {
        self.edit_scene(|scene, path| change(scene.container_mut(path).expect("the editing path stays valid")))
    }

    /// Change the scene (e.g. adding definitions), as one undoable step.
    pub fn edit_scene<R>(&mut self, change: impl FnOnce(&mut Scene, &[InstanceId]) -> R) -> R {
        self.coalescing = None;
        self.push_undo();
        let result = change(&mut self.state.scene, &self.state.path);
        self.changed();
        result
    }

    /// Like [`Self::edit_scene`], but consecutive edits with the same `key` (e.g. dragging a
    /// color picker) merge into one undo step.
    pub fn edit_scene_merging<R>(&mut self, key: &str, change: impl FnOnce(&mut Scene, &[InstanceId]) -> R) -> R {
        if self.coalescing.as_deref() != Some(key) || !self.redo.is_empty() {
            self.push_undo();
        }
        self.coalescing = Some(key.to_owned());
        let result = change(&mut self.state.scene, &self.state.path);
        self.changed();
        result
    }

    /// Keep the numbers the joint just made was made with (in the picker's order) on it, so Change
    /// can start from them. Part of that joint's undo step.
    pub fn note_joint_sizes(&mut self, sizes: Vec<f64>) {
        if let Some(joint) = self.state.scene.joints.last_mut() {
            joint.sizes = sizes;
        }
    }

    /// Keep `sizes` on the joint just made, if one was (there were `before` joints): joints made
    /// from anywhere (a recipe, a template) know their sizes, as the Joinery panel's do.
    pub(crate) fn note_sizes_if_new(&mut self, before: usize, sizes: Vec<f64>) {
        if self.state.scene.joints.len() > before
            && let Some(joint) = self.state.scene.joints.last_mut()
            && joint.sizes.is_empty()
        {
            joint.sizes = sizes;
        }
    }

    /// Run `change`, however many edits it makes, as one undo step; on an error the drawing is
    /// left as it was.
    /// Say that what follows is a drawing being built rather than edited, until
    /// [`Self::finish_building`].
    ///
    /// Every edit does two things for the window's sake: it keeps a copy of the whole drawing so
    /// the edit can be undone, and it flattens the whole drawing again so the next frame can
    /// draw and pick it. Both cost the size of the drawing so far, so doing them once per part
    /// costs the square of it -- which nobody noticed while the drawings were furniture. An
    /// imported site of 886 parts took **37 minutes** to build and 1.8 GB, and almost all of it
    /// was those two: copying a scene that grew to hundreds of megabytes, 886 times, and
    /// flattening it 886 times.
    ///
    /// While building, neither happens. Nothing is lost: a drawing being built has no history
    /// worth keeping (the undo list is cleared at the end, as a newly built drawing's always
    /// was) and nobody is looking at it, so the flattened view is built once when the building
    /// is finished. Reading [`Self::view`] in between is a bug, and says so in a debug build.
    pub fn start_building(&mut self) {
        self.building = true;
    }

    /// The drawing is built: catch up on everything [`Self::start_building`] put off.
    pub fn finish_building(&mut self) {
        self.building = false;
        self.undo.clear();
        self.redo.clear();
        self.context_changed();
    }

    pub fn as_one_step<R, E>(&mut self, change: impl FnOnce(&mut Self) -> Result<R, E>) -> Result<R, E> {
        let before = self.state.clone();
        let undo = std::mem::take(&mut self.undo);
        let redo = std::mem::take(&mut self.redo);
        let result = change(self);
        self.undo = undo;
        self.coalescing = None;
        if result.is_ok() {
            self.undo.push(before);
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
        } else {
            self.state = before;
            self.redo = redo;
        }
        self.changed();
        result
    }

    /// Make the last edit part of the undo step before it (a paste, and where it was put down).
    pub fn join_last_step(&mut self) {
        if self.undo.len() >= 2 {
            self.undo.pop();
        }
    }

    /// Take in a drawing read from somewhere else as one undo step, keeping this one's history:
    /// the file changed on disk while it was open (an assistant working through
    /// `woodsketch-cli`, a synced folder, a checkout), so Ctrl+Z goes back to what was on screen.
    /// The editing path is dropped, since the groups it pointed into may be gone.
    pub fn reload_from(&mut self, other: &Self) {
        self.push_undo();
        self.state = State { scene: other.state.scene.clone(), path: Vec::new() };
        self.coalescing = None;
        self.changed();
    }

    fn push_undo(&mut self) {
        // Nothing to go back to while a drawing is being built: see `start_building`.
        if self.building {
            return;
        }
        self.undo.push(self.state.clone());
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        self.coalescing = None;
        let Some(previous) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.state, previous));
        self.changed();
        true
    }

    pub fn redo(&mut self) -> bool {
        self.coalescing = None;
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.state, next));
        self.changed();
        true
    }

    pub fn erase_selection(&mut self) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        let doomed: Vec<Entity> = self.selection.iter().collect();
        self.erase(&doomed);
        true
    }

    /// Erase entities of the edited container, as one undo step (the Eraser tool). Locked ones
    /// are left alone: that is what locking is for, and the Eraser drags over a lot at once.
    /// A locked thing inside a group still goes when the group does, as in SketchUp -- this
    /// guards what is being erased, not what encloses it.
    pub fn erase(&mut self, entities: &[Entity]) {
        let locked = self.locked_instances();
        let doomed: Vec<Entity> = entities.iter().filter(|e| !matches!(e, Entity::Instance(id) if locked.contains(id))).copied().collect();
        if doomed.is_empty() {
            return;
        }
        self.edit_container(|container| {
            for &entity in &doomed {
                if let Entity::Instance(id) = entity {
                    container.remove_instance(id);
                }
            }
            container.model.erase(doomed);
        });
    }

    /// Scale everything in the container being edited by `factor` about its origin (the Tape
    /// Measure's resize: a measured distance made the typed length), as one undo step.
    pub fn resize(&mut self, factor: f64) -> Result<(), MoveError> {
        if !(factor.is_finite() && factor > 0.0) {
            return Err(MoveError::WouldCollapse);
        }
        let container = self.container();
        let all: Vec<Entity> = container.model.entities().chain(container.instances().map(|(id, _)| Entity::Instance(id))).collect();
        self.transform_entities(&all, &[DAffine3::from_scale(DVec3::splat(factor))], false).map(|_| ())
    }

    /// Take out everything nothing uses, as one undo step (SketchUp's Purge Unused). Worth undoing
    /// as one, since a drawing can lose hundreds of definitions at once and nobody checks first.
    pub fn purge_unused(&mut self) -> crate::Purged {
        self.edit_scene(|scene, _| scene.purge_unused())
    }

    /// Lock the selected groups and components (SketchUp's Edit > Lock): they can still be seen
    /// and snapped to, which is the point of it, but not moved, opened, deleted or edited.
    pub fn lock_selection(&mut self) -> usize {
        self.set_locked(true)
    }

    /// Unlock them again. The menu item is the same one, reading Unlock, as SketchUp's does.
    pub fn unlock_selection(&mut self) -> usize {
        self.set_locked(false)
    }

    fn set_locked(&mut self, locked: bool) -> usize {
        let ids: Vec<InstanceId> = self.selected_instances();
        if ids.is_empty() {
            return 0;
        }
        self.edit_scene(|scene, path| {
            if let Some(container) = scene.container_mut(path) {
                for id in &ids {
                    if let Some(inst) = container.instance_mut(*id) {
                        inst.locked = locked;
                    }
                }
            }
        });
        ids.len()
    }

    /// Whether everything selected is locked, which is when Edit > Lock reads Unlock instead.
    pub fn selection_locked(&self) -> bool {
        let container = self.container();
        let mut instances = self.selected_instances().into_iter().peekable();
        instances.peek().is_some() && instances.all(|id| container.instance(id).is_some_and(|i| i.locked))
    }

    /// Whether any of `entities` is a locked instance of the container being edited.
    pub fn any_locked(&self, entities: &[Entity]) -> bool {
        let container = self.container();
        entities.iter().any(|e| matches!(e, Entity::Instance(id) if container.instance(*id).is_some_and(|i| i.locked)))
    }

    /// The locked instances of the container being edited, which the renderer highlights in red
    /// rather than blue when they are selected -- as SketchUp marks a locked object.
    pub fn locked_instances(&self) -> std::collections::BTreeSet<InstanceId> {
        self.container().instances().filter(|(_, i)| i.locked).map(|(id, _)| id).collect()
    }

    /// Hide every group and component in the selection (SketchUp's Edit > Hide), so it is out of
    /// the way and out of the cut list, the export and the build sheets with it. Returns how many.
    /// Nothing else can be hidden: in SketchUp a loose face or edge can be, but tags and hiding
    /// here are both about whole objects, and `docs/BACKLOG.md` keeps the rest.
    pub fn hide_selection(&mut self) -> usize {
        let hiding: Vec<InstanceId> = self.selected_instances();
        if hiding.is_empty() {
            return 0;
        }
        self.edit_scene(|scene, path| {
            if let Some(container) = scene.container_mut(path) {
                for id in &hiding {
                    if let Some(inst) = container.instance_mut(*id) {
                        inst.hidden = true;
                    }
                }
            }
        });
        // A hidden thing can't stay selected with nothing on screen to show it is: `changed()`
        // would drop it at the next edit anyway, and leaving it in means Delete hits what the
        // person can no longer see.
        self.selection_mut().clear();
        hiding.len()
    }

    /// Unhide what is selected (SketchUp's Edit > Unhide > Selected). Only reachable with
    /// View > Hidden Objects on, which is the only way to get hold of a hidden thing to select.
    pub fn unhide_selection(&mut self) -> usize {
        let showing: Vec<InstanceId> = self.selected_instances();
        self.unhide(&showing)
    }

    /// Unhide everything in the container being edited (SketchUp's Edit > Unhide > All), which is
    /// its scope there too: what is hidden inside a group stays hidden until that group is opened.
    pub fn unhide_all(&mut self) -> usize {
        let Some(container) = self.state.scene.container(&self.state.path) else { return 0 };
        let all: Vec<InstanceId> = container.instances().filter(|(_, i)| i.hidden).map(|(id, _)| id).collect();
        self.unhide(&all)
    }

    fn unhide(&mut self, ids: &[InstanceId]) -> usize {
        let showing: Vec<InstanceId> = ids.to_vec();
        if showing.is_empty() {
            return 0;
        }
        self.edit_scene(|scene, path| {
            if let Some(container) = scene.container_mut(path) {
                for id in &showing {
                    if let Some(inst) = container.instance_mut(*id) {
                        inst.hidden = false;
                    }
                }
            }
        });
        showing.len()
    }

    /// The instances in the selection, which is all that hiding and locking act on.
    fn selected_instances(&self) -> Vec<InstanceId> {
        self.selection().iter().filter_map(|e| if let Entity::Instance(id) = e { Some(id) } else { None }).collect()
    }

    /// View > Hidden Objects. Deliberately not an edit: it is a way of looking at the drawing
    /// while you work, like the camera, so it starts no undo step and puts no `*` in the title.
    pub fn show_hidden_objects(&mut self, shown: bool) {
        if self.state.scene.hidden_objects_shown == shown {
            return;
        }
        self.state.scene.hidden_objects_shown = shown;
        // The view is what holds the ghosts, so it has to be rebuilt; `changed` does that and
        // drops a now-invisible thing from the selection, which is right when turning it off.
        self.changed();
    }

    pub fn hidden_objects_shown(&self) -> bool {
        self.state.scene.hidden_objects_shown
    }

    /// Whether everything selected is hidden, which is when Edit > Hide reads Unhide instead.
    pub fn selection_hidden(&self) -> bool {
        let container = self.container();
        let mut instances = self.selected_instances().into_iter().peekable();
        instances.peek().is_some() && instances.all(|id| container.instance(id).is_some_and(|i| i.hidden))
    }

    /// Whether anything in the container being edited is hidden, which is when Unhide All has
    /// something to do.
    pub fn anything_hidden(&self) -> bool {
        self.container().instances().any(|(_, i)| i.hidden)
    }

    /// Select every visible group and component of the container being edited that carries one of
    /// `tags` (a `None` in the list means Untagged) -- SketchUp's Select All with Same Tag, and
    /// Select All Tagged in its Tags panel. Returns how many were selected. Hidden ones are left
    /// out, because a selection is pruned of what can't be seen at the next edit anyway.
    /// With `adding`, what is found joins the selection instead of replacing it, so several tags
    /// can be gathered into one selection a tag at a time (Shift and Select All Tagged). SketchUp
    /// has no answer here -- its panel multi-selects tags but nothing says what Select All Tagged
    /// then does -- so this is ours, and it follows the Shift that already adds to a selection in
    /// the drawing. Returns how many this tag put in, not the size of the selection.
    pub fn select_tagged(&mut self, tags: &[Option<TagId>], adding: bool) -> usize {
        let scene = &self.state.scene;
        let container = scene.container(&self.state.path).expect("the editing path stays valid");
        let found: Vec<Entity> =
            container.instances().filter(|(_, inst)| tags.contains(&inst.tag) && scene.is_visible(inst)).map(|(id, _)| Entity::Instance(id)).collect();
        let count = found.len();
        let selection = self.selection_mut();
        if !adding {
            selection.clear();
        }
        selection.extend(found);
        count
    }

    /// Whether anything carrying one of `tags` sits in a container other than the one being
    /// edited, where one selection can't reach it: a selection holds entities of a single
    /// container, so a tag used both out here and inside a group can only ever be half caught.
    /// Said out loud rather than quietly coming up short, which is what SketchUp does.
    pub fn tagged_elsewhere(&self, tags: &[Option<TagId>]) -> bool {
        let scene = &self.state.scene;
        let edited = self.edited_definition();
        let used = |container: &Container| container.instances().any(|(_, inst)| tags.contains(&inst.tag));
        (edited.is_some() && used(&scene.root)) || scene.definitions().any(|(id, d)| Some(id) != edited && used(&d.container))
    }

    /// Select everything in the container being edited that is painted with `material`: the faces
    /// painted with it and the groups and components painted with it -- SketchUp's Select > All
    /// with same Material, and the Select on a row of its Materials panel. "Select all the walnut"
    /// is the same question as "select all the rafters", so this is [`Document::select_tagged`]'s
    /// twin and behaves as it does: `adding` gathers instead of replacing, hidden things are left
    /// out, and the count is how many this material put in.
    ///
    /// Painted *with* means painted directly, which is what the Paint Bucket set: a face left
    /// unpainted inside a walnut group shows walnut but belongs to the group, and taking it on its
    /// own would be a selection nobody asked for.
    pub fn select_painted(&mut self, material: MaterialId, adding: bool) -> usize {
        let scene = &self.state.scene;
        let container = scene.container(&self.state.path).expect("the editing path stays valid");
        let faces = container.model.faces().filter(|(_, f)| f.material == Some(material)).map(|(id, _)| Entity::Face(id));
        let instances = container.instances().filter(|(_, inst)| inst.material == Some(material) && scene.is_visible(inst)).map(|(id, _)| Entity::Instance(id));
        let found: Vec<Entity> = faces.chain(instances).collect();
        let count = found.len();
        let selection = self.selection_mut();
        if !adding {
            selection.clear();
        }
        selection.extend(found);
        count
    }

    /// Whether anything painted with `material` sits in a container other than the one being
    /// edited, where one selection can't reach it. The same shortfall tags have, said out loud
    /// for the same reason -- and the one SketchUp's own users report as "it only works within
    /// the same group".
    pub fn painted_elsewhere(&self, material: MaterialId) -> bool {
        let scene = &self.state.scene;
        let edited = self.edited_definition();
        let used = |container: &Container| {
            container.model.faces().any(|(_, f)| f.material == Some(material)) || container.instances().any(|(_, i)| i.material == Some(material))
        };
        (edited.is_some() && used(&scene.root)) || scene.definitions().any(|(id, d)| Some(id) != edited && used(&d.container))
    }

    /// The definition whose container is being edited; `None` at the top level.
    fn edited_definition(&self) -> Option<DefinitionId> {
        let scene = &self.state.scene;
        let mut container = &scene.root;
        let mut definition = None;
        for &id in &self.state.path {
            let id = container.instance(id)?.definition;
            container = &scene.definition(id)?.container;
            definition = Some(id);
        }
        definition
    }

    pub fn select_all(&mut self) {
        let container = self.container();
        let all: Vec<Entity> = container.model.entities().chain(container.instances().map(|(id, _)| Entity::Instance(id))).collect();
        let selection = self.selection_mut();
        selection.clear();
        selection.extend(all);
    }

    /// SketchUp's Edit > Invert Selection (Ctrl+Shift+I): everything selectable in the container
    /// being edited that isn't selected becomes the selection, and what was selected is dropped.
    /// The other half of selecting by tag, and the quickest way to say "everything but this".
    ///
    /// Selectable means what [`Document::select_all`] would take, minus anything hidden: a hidden
    /// instance isn't in the drawing to click, so inverting onto it would hand back a selection
    /// that empties itself at the next edit (which is what `changed` does).
    pub fn invert_selection(&mut self) {
        let container = self.container();
        let scene = &self.state.scene;
        let all: Vec<Entity> =
            container.model.entities().chain(container.instances().filter(|(_, i)| scene.is_drawn(i)).map(|(id, _)| Entity::Instance(id))).collect();
        let was: BTreeSet<Entity> = self.selection.iter().collect();
        let selection = self.selection_mut();
        selection.clear();
        selection.extend(all.into_iter().filter(|e| !was.contains(e)));
    }

    /// SketchUp's Select > Bounding Edges: the edges around every selected face, added to the
    /// selection. Offered where a face is selected.
    ///
    /// Returns how many were added, so the window can say nothing happened rather than look
    /// broken when the edges were already in the selection.
    pub fn select_bounding_edges(&mut self) -> usize {
        let faces: Vec<FaceId> = self.selection.iter().filter_map(|e| if let Entity::Face(f) = e { Some(f) } else { None }).collect();
        let model = &self.container().model;
        let edges: Vec<Entity> = faces.iter().flat_map(|&f| model.face_edges(f)).map(Entity::Edge).collect();
        self.add_to_selection(edges)
    }

    /// SketchUp's Select > Connected Faces: every face touching a selected edge, added to the
    /// selection. Offered where an edge is selected.
    pub fn select_connected_faces(&mut self) -> usize {
        let edges: Vec<EdgeId> = self.selection.iter().filter_map(|e| if let Entity::Edge(id) = e { Some(id) } else { None }).collect();
        let model = &self.container().model;
        let faces: Vec<Entity> = edges.iter().flat_map(|&e| model.edge_faces(e)).map(Entity::Face).collect();
        self.add_to_selection(faces)
    }

    /// SketchUp's Select > All Connected: everything joined to the selection, followed as far as
    /// it goes -- the whole shell a face belongs to, which is what triple-clicking it gives.
    ///
    /// The walk is over shared *vertices* rather than shared edges, because two faces of a solid
    /// meet at an edge but a pair of edges meeting at a corner share only the corner, and
    /// SketchUp's All Connected follows those too.
    pub fn select_connected(&mut self) -> usize {
        let model = &self.container().model;
        // Which geometry touches each vertex, so the walk is a lookup rather than a scan per step.
        let mut touching: BTreeMap<VertexId, Vec<Entity>> = BTreeMap::new();
        for (id, edge) in model.edges() {
            for v in [edge.a, edge.b] {
                touching.entry(v).or_default().push(Entity::Edge(id));
            }
        }
        for (id, face) in model.faces() {
            for &v in face.loops().flatten() {
                touching.entry(v).or_default().push(Entity::Face(id));
            }
        }
        let corners = |entity: Entity| -> Vec<VertexId> {
            match entity {
                Entity::Edge(id) => model.edge(id).map(|e| vec![e.a, e.b]).unwrap_or_default(),
                Entity::Face(id) => model.face(id).map(|f| f.loops().flatten().copied().collect()).unwrap_or_default(),
                _ => Vec::new(),
            }
        };
        let mut found: BTreeSet<Entity> = self.selection.iter().filter(|e| matches!(e, Entity::Edge(_) | Entity::Face(_))).collect();
        let mut queue: Vec<Entity> = found.iter().copied().collect();
        while let Some(entity) = queue.pop() {
            for vertex in corners(entity) {
                for &next in touching.get(&vertex).into_iter().flatten() {
                    if found.insert(next) {
                        queue.push(next);
                    }
                }
            }
        }
        let reached: Vec<Entity> = found.into_iter().collect();
        self.add_to_selection(reached)
    }

    /// Add to the selection, answering how many weren't already in it.
    fn add_to_selection(&mut self, entities: Vec<Entity>) -> usize {
        let was: BTreeSet<Entity> = self.selection.iter().collect();
        let new: Vec<Entity> = entities.into_iter().filter(|e| !was.contains(e)).collect();
        let added = new.len();
        self.selection_mut().extend(new);
        added
    }

    /// Push/pull a face of the container being edited, as one undoable step. When
    /// `auto_group` is set and the face was free-standing, the new solid becomes a group, so
    /// every board is a separate part (SketchUp best practice, and what cut lists need).
    /// Returns the new group, if any.
    pub fn push_pull(&mut self, face: FaceId, distance: f64, auto_group: bool) -> Result<Option<InstanceId>, PushPullError> {
        let model = self.model();
        let free = model.face_edges(face).into_iter().all(|e| model.edge_faces(e).len() <= 1);
        let mut trial = model.clone();
        trial.push_pull(face, distance)?;
        Ok(self.edit_scene(|scene, path| {
            let container = scene.container_mut(path).expect("the editing path stays valid");
            container.model = trial;
            if !(free && auto_group) {
                return None;
            }
            let solid: Vec<Entity> = container.model.connected(Entity::Face(face)).into_iter().collect();
            scene.group(path, &solid, DefinitionKind::Group)
        }))
    }

    /// Push/pull with Ctrl: `face` stays and a new face is made `distance` away, joined by new
    /// walls (see [`Model::push_pull_copy`]). One undoable step.
    pub fn push_pull_copy(&mut self, face: FaceId, distance: f64) -> Result<(), PushPullError> {
        let mut trial = self.model().clone();
        trial.push_pull_copy(face, distance)?;
        self.edit_scene(|scene, path| scene.container_mut(path).expect("the editing path stays valid").model = trial);
        Ok(())
    }

    /// Move, rotate or mirror `entities` of the container being edited by `transforms[0]`, or
    /// with `copy`, place one copy per transform (arrays). Loose geometry stretches connected
    /// faces; groups and components move whole, and copies of them are new instances of the same
    /// definition. A mirroring transform turns loose geometry inside out, so the faces it moved
    /// whole are wound back and keep the side that was their front. One undoable step; on error
    /// nothing changes. Returns the copies.
    pub fn transform_entities(&mut self, entities: &[Entity], transforms: &[DAffine3], copy: bool) -> Result<Vec<Entity>, MoveError> {
        // A copy of a locked thing is fine -- the locked one stays where it is -- but moving it
        // is not. Refused whole: a move that left one piece of a selection behind would take the
        // drawing apart more quietly than it would help.
        if !copy && self.any_locked(entities) {
            return Err(MoveError::Locked);
        }
        let mut trial = self.container().clone();
        let loose: Vec<Entity> = entities.iter().copied().filter(|e| !matches!(e, Entity::Instance(_))).collect();
        let instances: Vec<InstanceId> = entities.iter().filter_map(|e| if let Entity::Instance(i) = e { Some(*i) } else { None }).collect();
        let guides: Vec<crate::GuideId> = entities.iter().filter_map(|e| if let Entity::Guide(g) = e { Some(*g) } else { None }).collect();
        let mut copies = Vec::new();
        if copy {
            for t in transforms {
                let made = trial.model.copy_entities_with(&loose, |p| t.transform_point3(p));
                if t.matrix3.determinant() < 0.0 {
                    for &entity in &made {
                        if let Entity::Face(f) = entity {
                            trial.model.reverse_face(f);
                        }
                    }
                }
                copies.extend(made);
                for &g in &guides {
                    if let Some(moved) = trial.model.guide(g).map(|guide| guide.transformed(t)) {
                        copies.push(Entity::Guide(trial.model.add_guide(moved)));
                    }
                }
                for &id in &instances {
                    if let Some(&inst) = trial.instance(id) {
                        let new = trial.add_instance(Instance { transform: *t * inst.transform, ..inst });
                        copies.push(Entity::Instance(new));
                    }
                }
            }
        } else if let Some(t) = transforms.first() {
            let vertices = trial.model.entity_vertices(loose);
            trial.model.transform_vertices(&vertices, |p| t.transform_point3(p))?;
            if t.matrix3.determinant() < 0.0 {
                trial.model.rewind_mirrored_faces(&vertices);
            }
            for &g in &guides {
                trial.model.transform_guide(g, t);
            }
            for &id in &instances {
                if let Some(inst) = trial.instance_mut(id) {
                    inst.transform = *t * inst.transform;
                }
            }
        }
        self.edit_container(|container| *container = trial);
        Ok(copies)
    }

    /// Add a tag named like SketchUp's defaults ("Tag", "Tag1", "Tag2", ...).
    pub fn add_tag(&mut self) -> TagId {
        let taken = |name: &str| self.state.scene.tags().any(|(_, t)| t.name == name);
        let name = std::iter::once("Tag".to_owned()).chain((1..).map(|i| format!("Tag{i}"))).find(|n| !taken(n)).expect("some name is free");
        self.edit_scene(|scene, _| scene.add_tag(name))
    }

    /// Add a tag folder at the top, with a free name ("Folder", "Folder1"...).
    pub fn add_tag_folder(&mut self) -> TagId {
        let taken = |name: &str| self.state.scene.tags().any(|(_, t)| t.name == name);
        let name = std::iter::once("Folder".to_owned()).chain((1..).map(|i| format!("Folder{i}"))).find(|n| !taken(n)).expect("some name is free");
        self.edit_scene(|scene, _| scene.add_tag_folder(name, None))
    }

    /// Put a tag or folder in `folder` (`None`: at the top). `false` if that can't be done (into
    /// itself, or into something that isn't a folder).
    pub fn move_tag(&mut self, tag: TagId, folder: Option<TagId>) -> bool {
        let mut trial = self.state.scene.clone();
        if !trial.move_tag(tag, folder) || self.state.scene.tag(tag).is_some_and(|t| t.parent == folder) {
            return false;
        }
        self.edit_scene(|scene, _| scene.move_tag(tag, folder))
    }

    /// The drawing's own axes, which everything typed and every inference is read against.
    pub fn axes(&self) -> crate::axes::Axes {
        self.scene().axes
    }

    /// Move or turn them (the Axes tool, and its Reset). **An edit**, unlike setting the camera:
    /// where red points is part of what the drawing says, not how it is being looked at, so it
    /// takes an undo step and marks the drawing as needing saving.
    pub fn set_axes(&mut self, axes: crate::axes::Axes) {
        if self.scene().axes == axes {
            return;
        }
        self.edit_scene(|scene, _| scene.axes = axes);
    }

    pub fn rename_tag(&mut self, tag: TagId, name: &str) {
        let name = name.trim();
        if name.is_empty() || self.state.scene.tag(tag).is_none_or(|t| t.name == name) {
            return;
        }
        self.edit_scene(|scene, _| {
            if let Some(t) = scene.tag_mut(tag) {
                t.name = name.to_owned();
            }
        });
    }

    /// Delete a tag; what had it becomes Untagged.
    pub fn delete_tag(&mut self, tag: TagId) {
        if self.state.scene.tag(tag).is_some() {
            self.edit_scene(|scene, _| scene.remove_tag(tag));
        }
    }

    /// Show or hide everything with this tag.
    /// Fold or unfold a tag folder. Deliberately not an edit, as [`Document::set_camera`] isn't:
    /// the shape of the tree is how the drawing is being looked at. It is still written into the
    /// drawing, so it is there the next time the file is opened.
    pub fn set_tag_closed(&mut self, tag: TagId, closed: bool) {
        if let Some(t) = self.state.scene.tag_mut(tag) {
            t.closed = closed;
        }
    }

    /// The folders folded shut, named by their place in the tree (`Scene::tag_path`), sorted.
    ///
    /// Folding is not an edit, so nothing ever asks to save it: a drawing folded and then closed
    /// without being edited would open with its tree the old shape. This is how the shape can be
    /// kept outside the drawing as well as in it (`ui-egui::folds`), named rather than by id so
    /// it still means the same folders after the file has been edited somewhere else.
    pub fn closed_folders(&self) -> Vec<String> {
        let scene = &self.state.scene;
        let mut closed: Vec<String> = scene.tags().filter(|(_, t)| t.folder && t.closed).map(|(id, _)| scene.tag_path(id)).collect();
        closed.sort();
        closed
    }

    /// Fold exactly these folders, named as [`Self::closed_folders`] names them, and open the
    /// rest. A name no folder has is nothing to fold: the tree has been rearranged since.
    /// Not an edit, as [`Self::set_tag_closed`] isn't.
    pub fn fold_folders(&mut self, closed: &[String]) {
        let scene = &self.state.scene;
        let folders: Vec<(TagId, bool)> =
            scene.tags().filter(|(_, t)| t.folder).map(|(id, _)| (id, closed.iter().any(|path| *path == scene.tag_path(id)))).collect();
        for (folder, shut) in folders {
            self.set_tag_closed(folder, shut);
        }
    }

    /// Every folder at once (the Tags panel's Expand All and Collapse All).
    pub fn fold_all_tags(&mut self, closed: bool) {
        let folders: Vec<TagId> = self.state.scene.tags().filter(|(_, t)| t.folder).map(|(id, _)| id).collect();
        for folder in folders {
            self.set_tag_closed(folder, closed);
        }
    }

    pub fn set_tag_visible(&mut self, tag: TagId, visible: bool) {
        if self.state.scene.tag(tag).is_some_and(|t| t.visible != visible) {
            self.edit_scene(|scene, _| {
                if let Some(t) = scene.tag_mut(tag) {
                    t.visible = visible;
                }
            });
        }
    }

    /// The tag shared by every selected group or component: `Some(tag)` if they agree
    /// (`Some(None)` for Untagged), `None` if mixed or nothing's selected.
    pub fn selection_tag(&self) -> Option<Option<TagId>> {
        let container = self.container();
        let mut tags = self.selection.iter().filter_map(|e| match e {
            Entity::Instance(id) => container.instance(id).map(|i| i.tag),
            _ => None,
        });
        let first = tags.next()?;
        tags.all(|t| t == first).then_some(first)
    }

    /// Tag the selected groups and components (loose geometry stays Untagged, as SketchUp
    /// recommends). Returns how many were tagged.
    pub fn tag_selection(&mut self, tag: Option<TagId>) -> usize {
        let instances: Vec<InstanceId> = self.selection.iter().filter_map(|e| if let Entity::Instance(i) = e { Some(i) } else { None }).collect();
        if instances.is_empty() {
            return 0;
        }
        self.edit_container(|container| {
            for &id in &instances {
                if let Some(inst) = container.instance_mut(id) {
                    inst.tag = tag;
                }
            }
        });
        instances.len()
    }

    /// Add a material of `kind` with woodworking defaults (name, color, grain, thickness).
    pub fn add_material(&mut self, kind: MaterialKind) -> MaterialId {
        let count = self.state.scene.materials().count();
        // Wood tones first; the palette cycles.
        const PALETTE: [[u8; 3]; 8] = [
            [222, 184, 135], // pine
            [196, 152, 96],  // oak
            [110, 74, 46],   // walnut
            [235, 210, 160], // maple
            [168, 92, 60],   // cherry
            [214, 188, 140], // birch plywood
            [165, 140, 110], // MDF
            [150, 150, 155], // steel
        ];
        let (base, color, grained) = match kind {
            MaterialKind::SolidWood => ("Wood", PALETTE[count % 5], true),
            MaterialKind::SheetGood => ("Plywood", PALETTE[5], true),
            MaterialKind::DimensionalLumber => ("Lumber", PALETTE[0], true),
            MaterialKind::Hardware => ("Hardware", PALETTE[7], false),
            MaterialKind::Other => ("Material", PALETTE[6], false),
        };
        let taken = |name: &str| self.state.scene.materials().any(|(_, m)| m.name == name);
        let name = std::iter::once(base.to_owned()).chain((2..).map(|i| format!("{base} {i}"))).find(|n| !taken(n)).expect("some name is free");
        self.edit_scene(|scene, _| scene.add_material(Material::new(name, color, kind, grained)))
    }

    /// Change a material. Consecutive edits of the same material merge into one undo step.
    pub fn edit_material(&mut self, id: MaterialId, change: impl FnOnce(&mut Material)) {
        let Some(mut edited) = self.state.scene.material(id).cloned() else { return };
        change(&mut edited);
        if self.state.scene.material(id) == Some(&edited) {
            return;
        }
        self.edit_scene_merging(&format!("material {id:?}"), |scene, _| {
            if let Some(m) = scene.material_mut(id) {
                *m = edited;
            }
        });
    }

    /// Delete a material; everything painted with it goes back to the default.
    pub fn delete_material(&mut self, id: MaterialId) {
        if self.state.scene.material(id).is_some() {
            self.edit_scene(|scene, _| scene.remove_material(id));
        }
    }

    /// Paint the whole object `face` belongs to (the Paint Bucket's click), as one undo step:
    /// inside an open group, the group itself (the part the cut list sees), with its connected
    /// faces' own paint cleared so all of it shows the material; in loose geometry, every face
    /// connected to it.
    pub fn paint_object(&mut self, face: FaceId, material: Option<MaterialId>) {
        let connected: Vec<FaceId> =
            self.model().connected(Entity::Face(face)).into_iter().filter_map(|e| if let Entity::Face(f) = e { Some(f) } else { None }).collect();
        self.edit_scene(|scene, path| {
            let Some((&open, parent)) = path.split_last() else {
                if let Some(container) = scene.container_mut(path) {
                    for &f in &connected {
                        container.model.set_face_material(f, material);
                    }
                }
                return;
            };
            if let Some(container) = scene.container_mut(path) {
                for &f in &connected {
                    container.model.set_face_material(f, None);
                }
            }
            if let Some(instance) = scene.container_mut(parent).and_then(|c| c.instance_mut(open)) {
                instance.material = material;
            }
        });
    }

    /// Paint faces and groups/components of the container being edited (`None` = default).
    /// Edges can't be painted. Returns how many were painted.
    pub fn paint(&mut self, entities: &[Entity], material: Option<MaterialId>) -> usize {
        let paintable: Vec<Entity> = entities.iter().copied().filter(|e| !matches!(e, Entity::Edge(_)) && self.container().contains(*e)).collect();
        if paintable.is_empty() {
            return 0;
        }
        self.edit_container(|container| {
            for &entity in &paintable {
                match entity {
                    Entity::Face(id) => container.model.set_face_material(id, material),
                    Entity::Instance(id) => {
                        if let Some(inst) = container.instance_mut(id) {
                            inst.material = material;
                        }
                    }
                    Entity::Edge(_) | Entity::Guide(_) => {}
                }
            }
        });
        paintable.len()
    }

    /// The material painted directly on a face or group/component of the edited container.
    pub fn material_of(&self, entity: Entity) -> Option<MaterialId> {
        match entity {
            Entity::Face(id) => self.model().face(id)?.material,
            Entity::Instance(id) => self.container().instance(id)?.material,
            Entity::Edge(_) | Entity::Guide(_) => None,
        }
    }

    /// The material shared by every selected face and group: `Some(material)` if they agree
    /// (`Some(None)` for the default), `None` if mixed or nothing paintable is selected.
    pub fn selection_material(&self) -> Option<Option<MaterialId>> {
        let mut materials = self.selection.iter().filter(|e| !matches!(e, Entity::Edge(_))).map(|e| self.material_of(e));
        let first = materials.next()?;
        materials.all(|m| m == first).then_some(first)
    }

    /// Make the selection a group (or component) and select it. `None` if nothing's selected.
    pub fn group_selection(&mut self, kind: DefinitionKind) -> Option<InstanceId> {
        let entities: Vec<Entity> = self.selection.iter().collect();
        if entities.is_empty() {
            return None;
        }
        // One group made a component (or back): convert it rather than wrapping it in another.
        if let [Entity::Instance(only)] = entities[..]
            && self.container().instance(only).and_then(|i| self.scene().definition(i.definition)).is_some_and(|d| d.kind != kind)
        {
            self.edit_scene(|scene, path| scene.convert_instance(path, only, kind));
            return Some(only);
        }
        let instance = self.edit_scene(|scene, path| scene.group(path, &entities, kind))?;
        let selection = self.selection_mut();
        selection.clear();
        selection.extend([Entity::Instance(instance)]);
        Some(instance)
    }

    /// Turn the selected faces over (front to back), as one undo step. `false` if none are selected.
    pub fn reverse_selected_faces(&mut self) -> bool {
        let faces: Vec<FaceId> = self.selection.iter().filter_map(|e| if let Entity::Face(f) = e { Some(f) } else { None }).collect();
        if faces.is_empty() {
            return false;
        }
        self.edit(|model| {
            for &f in &faces {
                model.reverse_face(f);
            }
        });
        true
    }

    /// Mirror the selection in the plane through the middle of its box, square to one of the
    /// axes (SketchUp's Edit > Flip Along): `axis` 0 red, 1 green, 2 blue. The box doesn't move,
    /// so what was flipped stays where it was.
    ///
    /// A single group or component flips along *its own* axes, the way the Scale tool measures
    /// it, so a part turned to a corner flips along itself rather than along the drawing; any
    /// other selection flips along red, green and blue. Groups and components flip by their
    /// placement, which is what makes this cheap and safe: one copy of a shared component
    /// becomes the other hand without the other copies moving, and the joinery, profiles and
    /// grain cut into the definition are untouched (`buildsheet` counts a mirrored placement as
    /// the other hand). Loose geometry is mirrored vertex by vertex and wound back, so its front
    /// faces stay its front faces.
    ///
    /// One undo step. `Ok(false)` if nothing with a size is selected; an error if mirroring part
    /// of a piece would bend a face connected to it, and then nothing changes.
    pub fn flip_selection(&mut self, axis: usize) -> Result<bool, MoveError> {
        let entities: Vec<Entity> = self.selection.iter().collect();
        // Guides come along, but an endless line has no box to measure the middle of.
        let sized: Vec<Entity> = entities.iter().copied().filter(|e| !matches!(e, Entity::Guide(_))).collect();
        if sized.is_empty() {
            return Ok(false);
        }
        // One group or component: its own axes, so its box turns with it (as in `scale`).
        let (origin, axes) = match sized[..] {
            [Entity::Instance(id)] => match self.container().instance(id) {
                Some(inst) => {
                    let t = inst.transform;
                    (t.translation, [t.matrix3.x_axis, t.matrix3.y_axis, t.matrix3.z_axis].map(DVec3::normalize))
                }
                None => return Ok(false),
            },
            _ => (DVec3::ZERO, [DVec3::X, DVec3::Y, DVec3::Z]),
        };
        let model = self.view.model();
        let along = |p: DVec3| DVec3::new((p - origin).dot(axes[0]), (p - origin).dot(axes[1]), (p - origin).dot(axes[2]));
        let points: Vec<DVec3> = self.view.vertices_of(&sized).into_iter().map(|v| along(model.vertex(v))).collect();
        let Some(lo) = points.iter().copied().reduce(DVec3::min) else { return Ok(false) };
        let hi = points.iter().copied().reduce(DVec3::max).expect("the low corner found a point");
        let middle = (0..3).fold(origin, |p, i| p + axes[i] * ((lo[i] + hi[i]) * 0.5));
        self.transform_entities(&entities, &[crate::mirroring(axes, middle, axis)], false).map(|_| true)
    }

    /// Give each selected copy of a shared group or component its own definition, so changing it
    /// leaves the other copies alone. One undo step; `false` if none was shared.
    pub fn make_selection_unique(&mut self) -> bool {
        let instances: Vec<InstanceId> = self.selection.iter().filter_map(|e| if let Entity::Instance(i) = e { Some(i) } else { None }).collect();
        let shared = instances.iter().any(|&i| self.container().instance(i).is_some_and(|inst| self.scene().instance_count(inst.definition) > 1));
        if !shared {
            return false;
        }
        self.edit_scene(|scene, path| {
            for &i in &instances {
                scene.make_unique(path, i);
            }
        });
        true
    }

    /// Add a guide to the container being edited, showing guides if they're hidden (a guide just
    /// made should be seen), as one undo step.
    pub fn add_guide(&mut self, guide: crate::Guide) -> crate::GuideId {
        self.edit_scene(|scene, path| {
            scene.guides_hidden = false;
            scene.container_mut(path).expect("the editing path stays valid").model.add_guide(guide)
        })
    }

    /// Add a dimension or text note to the container being edited, showing its kind if hidden,
    /// as one undo step.
    pub fn add_note(&mut self, note: crate::Guide) -> crate::GuideId {
        self.edit_scene(|scene, path| {
            match note {
                crate::Guide::Dimension { .. } => scene.dimensions_hidden = false,
                crate::Guide::Text { .. } => scene.text_hidden = false,
                _ => scene.guides_hidden = false,
            }
            scene.container_mut(path).expect("the editing path stays valid").model.add_guide(note)
        })
    }

    /// Show or hide every guide (View > Guides); hidden ones aren't drawn, picked or snapped to.
    pub fn set_guides_hidden(&mut self, hidden: bool) {
        if self.scene().guides_hidden != hidden {
            self.edit_scene(|scene, _| scene.guides_hidden = hidden);
        }
    }

    /// Show or hide every dimension (View > Dimensions).
    pub fn set_dimensions_hidden(&mut self, hidden: bool) {
        if self.scene().dimensions_hidden != hidden {
            self.edit_scene(|scene, _| scene.dimensions_hidden = hidden);
        }
    }

    /// Show or hide every text note (View > Text).
    pub fn set_text_hidden(&mut self, hidden: bool) {
        if self.scene().text_hidden != hidden {
            self.edit_scene(|scene, _| scene.text_hidden = hidden);
        }
    }

    /// A new, empty drawing that shows lengths in `units` and carries them (File > New, and the
    /// Start page's New cards). Set straight on the scene, not through [`Self::set_units`]: this
    /// is the drawing's starting state, so it is neither an edit to undo nor a change to save.
    /// Nothing here changes the units in use; whoever puts the drawing on screen does that.
    ///
    /// Not [`Self::from_scene`], which counts the scene it is handed as a change: this drawing
    /// is empty and brand new, so it has nothing unsaved in it and its title carries no `*`.
    pub fn new_in(units: crate::units::Units) -> Self {
        let mut doc = Self::default();
        doc.state.scene.units = Some(units);
        doc
    }

    /// Carry the previous drawing's display units across a rebuild. Like `new_in`, this
    /// sets the starting state without recording an edit or changing the session's units.
    pub fn restore_units(&mut self, units: Option<crate::units::Units>) {
        self.state.scene.units = units;
    }

    /// Show lengths in `units` in this drawing (View > Units), saved with it and undoable. Also
    /// sets the units in use now, since the drawing on screen is this one.
    pub fn set_units(&mut self, units: crate::units::Units) {
        if self.scene().units != Some(units) {
            self.edit_scene(|scene, _| scene.units = Some(units));
        }
        crate::units::set_units(units);
    }

    /// The drawing's own units, or the ones in use for a drawing saved before they were kept.
    pub fn units(&self) -> crate::units::Units {
        self.scene().units.unwrap_or_else(crate::units::units)
    }

    /// Explode the selected groups and components back into loose geometry, selecting it.
    pub fn explode_selection(&mut self) -> bool {
        let instances: Vec<InstanceId> = self.selection.iter().filter_map(|e| if let Entity::Instance(i) = e { Some(i) } else { None }).collect();
        if instances.is_empty() {
            return false;
        }
        let added = self.edit_scene(|scene, path| instances.iter().flat_map(|&i| scene.explode(path, i)).collect::<Vec<_>>());
        let selection = self.selection_mut();
        selection.clear();
        selection.extend(added);
        true
    }

    /// Start editing inside `instance` (a double-click on it). A group shared with copies gets
    /// its own definition first, so only this copy changes.
    pub fn enter(&mut self, instance: InstanceId) -> bool {
        // SketchUp won't open a locked group either: it is the way in to editing its contents,
        // so leaving it open would make the lock worth nothing.
        if self.container().instance(instance).is_some_and(|i| i.locked) {
            return false;
        }
        if self.container().instance(instance).is_none() {
            return false;
        }
        let path = self.state.path.clone();
        self.state.scene.make_unique_if_group(&path, instance);
        self.state.path.push(instance);
        self.selection.clear();
        self.context_changed();
        true
    }

    /// Stop editing the innermost group, selecting it. `false` at the top level.
    pub fn exit(&mut self) -> bool {
        let Some(instance) = self.state.path.pop() else { return false };
        self.selection.clear();
        self.selection.extend([Entity::Instance(instance)]);
        self.context_changed();
        true
    }

    fn context_changed(&mut self) {
        self.version += 1;
        self.view = View::build(&self.state.scene, &self.state.path);
    }

    fn changed(&mut self) {
        self.model_version += 1;
        // Undo can restore a path into groups that no longer exist.
        while self.state.scene.container(&self.state.path).is_none() {
            self.state.path.pop();
        }
        let scene = &self.state.scene;
        let container = scene.container(&self.state.path).expect("the root always exists");
        // What can no longer be seen can't stay selected: a tag turned off, or something hidden
        // on its own once View > Hidden Objects goes off again.
        self.selection.0.retain(|&e| match e {
            Entity::Instance(id) => container.instance(id).is_some_and(|i| scene.is_drawn(i)),
            _ => container.contains(e),
        });
        // Flattening the whole drawing after every part is the other half of the quadratic
        // cost: `start_building` says to do it once, at the end.
        if self.building {
            self.version += 1;
            return;
        }
        self.context_changed();
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use super::*;

    fn add_square(doc: &mut Document) {
        doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z));
    }

    /// Building a drawing used to cost the square of its size: every part copied the whole
    /// scene for undo and flattened the whole scene for the screen. An imported site of 886
    /// parts took 37 minutes; with both put off it takes under a second, and this crate's own
    /// tests went from 43 seconds to under 2.
    #[test]
    fn a_drawing_being_built_keeps_no_undo_steps_and_is_flattened_at_the_end() {
        let square_at = |doc: &mut Document, x: f64| {
            doc.edit(|m| m.add_rectangle(DVec3::new(x, 0.0, 0.0), DVec3::X, DVec3::Y, DVec3::Z));
        };
        let mut doc = Document::default();
        doc.start_building();
        for n in 0..5 {
            square_at(&mut doc, f64::from(n) * 2.0);
        }
        assert!(!doc.undo(), "nothing to undo while a drawing is being built");
        doc.finish_building();
        assert!(!doc.undo(), "and nothing afterwards either: a built drawing starts fresh");
        // The flattening was left until the end, and then caught up with all five.
        assert_eq!(doc.view().model().faces().count(), 5, "every face is in the view");
        // Editing it afterwards is ordinary again: a step to undo, and the view keeps up.
        square_at(&mut doc, 20.0);
        assert_eq!(doc.view().model().faces().count(), 6);
        assert!(doc.undo(), "and that one can be undone");
        assert_eq!(doc.view().model().faces().count(), 5);
    }

    /// The shape of the tag tree, carried by name so it can be kept outside the drawing -- and
    /// still not an edit, which is the whole reason it has to be.
    #[test]
    fn which_folders_are_folded_travels_by_name_and_is_not_an_edit() {
        let mut doc = Document::default();
        let shell = doc.add_tag_folder();
        doc.rename_tag(shell, "Shell");
        let roof = doc.add_tag_folder();
        doc.rename_tag(roof, "Roof");
        doc.move_tag(roof, Some(shell));
        let rafters = doc.add_tag();
        doc.rename_tag(rafters, "Rafters");
        doc.move_tag(rafters, Some(roof));

        let version = doc.model_version();
        doc.fold_folders(&["Shell / Roof".to_owned()]);
        assert_eq!(doc.closed_folders(), ["Shell / Roof"], "the one named, by its place in the tree");
        assert!(!doc.scene().tag(shell).unwrap().closed, "and the folder above it left open");
        assert_eq!(doc.model_version(), version, "folding is not an edit: no undo step and no * in the title");

        // Both at once, then the other way: what is named is folded and the rest opened.
        doc.fold_folders(&["Shell".to_owned(), "Shell / Roof".to_owned()]);
        assert_eq!(doc.closed_folders(), ["Shell", "Shell / Roof"]);
        doc.fold_folders(&["Shell".to_owned()]);
        assert_eq!(doc.closed_folders(), ["Shell"], "Roof opened again");

        // A name nothing carries: the tree has been rearranged since, so there is nothing to fold.
        doc.fold_folders(&["Outside / Decking".to_owned()]);
        assert!(doc.closed_folders().is_empty());
        // A tag is not a folder, so its name never folds anything.
        doc.fold_folders(&["Rafters".to_owned()]);
        assert!(doc.closed_folders().is_empty());
    }

    #[test]
    fn undo_and_redo_restore_models() {
        let mut doc = Document::default();
        add_square(&mut doc);
        assert!(!doc.model().is_empty());
        assert!(doc.undo());
        assert!(doc.model().is_empty());
        assert!(doc.redo());
        assert!(!doc.model().is_empty());
        assert!(!doc.redo());
    }

    #[test]
    fn erasing_drops_erased_entities_from_selection() {
        let mut doc = Document::default();
        add_square(&mut doc);
        doc.select_all();
        assert_eq!(doc.selection().len(), 5);
        assert!(doc.erase_selection());
        assert!(doc.selection().is_empty());
        assert!(doc.model().is_empty());
        // Undo brings the geometry back, but not the selection.
        doc.undo();
        assert!(!doc.model().is_empty());
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut doc = Document::default();
        add_square(&mut doc);
        doc.undo();
        add_square(&mut doc);
        assert!(!doc.redo());
    }

    fn profile(doc: &mut Document) -> crate::FaceId {
        doc.edit(|m| m.add_rectangle(DVec3::new(10.0, 0.0, 0.0), DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap()
    }

    #[test]
    fn push_pull_auto_groups_a_new_board_in_one_undo_step() {
        let mut doc = Document::default();
        let face = profile(&mut doc);
        let group = doc.push_pull(face, 96.0, true).unwrap().expect("a free face becomes a group");
        assert!(doc.model().is_empty());
        assert_eq!(doc.container().instances().count(), 1);
        assert_eq!(doc.instance_name(group), Some("Group#1"));
        assert_eq!(doc.bounds(), Some((DVec3::new(10.0, 0.0, 0.0), DVec3::new(11.5, 3.5, 96.0))));
        assert_eq!(doc.view().model().faces().count(), 6);
        doc.undo();
        assert_eq!(doc.model().faces().count(), 1);
        assert_eq!(doc.container().instances().count(), 0);
    }

    #[test]
    fn push_pull_without_auto_group_leaves_loose_geometry() {
        let mut doc = Document::default();
        let face = profile(&mut doc);
        assert_eq!(doc.push_pull(face, 96.0, false).unwrap(), None);
        assert_eq!(doc.model().faces().count(), 6);
    }

    #[test]
    fn entering_a_group_edits_inside_and_exiting_selects_it() {
        let mut doc = Document::default();
        let face = profile(&mut doc);
        let group = doc.push_pull(face, 96.0, true).unwrap().unwrap();
        assert!(doc.enter(group));
        assert_eq!(doc.path(), &[group]);
        assert_eq!(doc.model().faces().count(), 6);
        assert_eq!(doc.context_transform().translation, DVec3::new(10.0, 0.0, 0.0));
        // Lengthen the board from inside: push its top up 12".
        let top = doc.model().faces().find(|(_, f)| f.normal.z > 0.5).map(|(id, _)| id).unwrap();
        doc.push_pull(top, 12.0, true).unwrap();
        assert_eq!(doc.bounds().unwrap().1.z, 108.0);
        assert!(doc.exit());
        assert!(doc.path().is_empty());
        assert!(doc.selection().contains(Entity::Instance(group)));
        assert!(!doc.exit());
    }

    #[test]
    fn grouping_the_selection_and_exploding_it_back() {
        let mut doc = Document::default();
        let face = profile(&mut doc);
        doc.push_pull(face, 96.0, false).unwrap();
        doc.select_all();
        let component = doc.group_selection(DefinitionKind::Component).unwrap();
        assert_eq!(doc.instance_name(component), Some("Component#1"));
        assert_eq!(doc.selection().len(), 1);
        assert!(doc.explode_selection());
        assert_eq!(doc.model().faces().count(), 6);
        assert_eq!(doc.container().instances().count(), 0);
    }

    #[test]
    fn deleting_a_selected_group() {
        let mut doc = Document::default();
        let face = profile(&mut doc);
        doc.push_pull(face, 96.0, true).unwrap();
        doc.select_all();
        assert!(doc.erase_selection());
        assert_eq!(doc.bounds(), None);
    }

    /// Two boards, each its own group.
    fn two_groups(doc: &mut Document) -> (InstanceId, InstanceId) {
        let a = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let a = doc.push_pull(a, 10.0, true).unwrap().unwrap();
        let b = doc.edit(|m| m.add_rectangle(DVec3::X * 10.0, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let b = doc.push_pull(b, 10.0, true).unwrap().unwrap();
        (a, b)
    }

    #[test]
    fn hiding_a_tag_hides_its_groups_from_view_and_selection() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let legs = doc.add_tag();
        doc.selection_mut().extend([Entity::Instance(a)]);
        assert_eq!(doc.tag_selection(Some(legs)), 1);
        assert_eq!(doc.selection_tag(), Some(Some(legs)));
        assert_eq!(doc.view().model().faces().count(), 12);

        doc.set_tag_visible(legs, false);
        assert_eq!(doc.view().model().faces().count(), 6);
        assert!(doc.selection().is_empty(), "hidden groups drop out of the selection");
        // The other, untagged board is still there.
        assert!(doc.view().resolve(Entity::Face(doc.view().model().faces().next().unwrap().0)) == Some(Entity::Instance(b)));

        doc.undo();
        assert_eq!(doc.view().model().faces().count(), 12);
    }

    #[test]
    fn purge_unused_takes_out_what_nothing_uses_including_what_only_the_purge_orphaned() {
        let mut doc = Document::default();
        let (outer, spare) = two_groups(&mut doc);

        // A group inside a group, so purging the outer one orphans the inner: one pass over the
        // definitions would leave it, which is why the purge goes round until nothing falls out.
        assert!(doc.enter(outer));
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 4.0, DVec3::Y * 4.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 1.0, false).unwrap();
        doc.select_all();
        doc.group_selection(crate::DefinitionKind::Group).expect("a group inside the group");
        doc.exit();

        // A tag in a folder, both on nothing; and a tag that is used, with a folder that is.
        let keep_folder = doc.add_tag_folder();
        let used = doc.add_tag();
        doc.move_tag(used, Some(keep_folder));
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(spare)]);
        assert_eq!(doc.tag_selection(Some(used)), 1);
        let empty_folder = doc.add_tag_folder();
        let unused_tag = doc.add_tag();
        doc.move_tag(unused_tag, Some(empty_folder));

        let definitions_before = doc.scene().definitions().count();
        // Delete the outer group's instance, leaving its definition and the one nested in it.
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(outer)]);
        doc.erase_selection();

        let purged = doc.purge_unused();
        assert_eq!(purged.definitions, 2, "the orphaned group and the one that was nested in it");
        assert_eq!(doc.scene().definitions().count(), definitions_before - 2);
        // The unused tag goes, then the folder it emptied, which needs the second round.
        assert_eq!(purged.tags, 2, "the tag on nothing and the folder it left empty");
        assert!(doc.scene().tag(used).is_some(), "a tag in use stays");
        assert!(doc.scene().tag(keep_folder).is_some(), "and so does the folder holding it");
        assert!(doc.scene().tag(unused_tag).is_none());
        assert!(doc.scene().tag(empty_folder).is_none());

        // Undone as one step, since a drawing can lose hundreds at once.
        assert!(doc.undo());
        assert_eq!(doc.scene().definitions().count(), definitions_before);
        assert!(doc.scene().tag(unused_tag).is_some());

        // Nothing to do says so rather than appearing to work.
        assert!(doc.redo());
        assert!(doc.purge_unused().is_empty());
    }

    #[test]
    fn a_locked_group_can_still_be_snapped_to_but_not_moved_opened_or_deleted() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        doc.selection_mut().extend([Entity::Instance(a)]);
        assert_eq!(doc.lock_selection(), 1);
        assert!(doc.selection_locked(), "so Edit > Lock reads Unlock");

        // Still there to be seen and snapped to, which SketchUp calls the point of locking.
        assert!(doc.scene().is_visible(doc.container().instance(a).unwrap()), "not hidden by locking");
        assert!(!doc.view().vertices_of(&[Entity::Instance(a)]).is_empty(), "still in the view to snap to");

        // Not moved. Refused whole, so the unlocked one beside it doesn't go on its own.
        let shift = DAffine3::from_translation(DVec3::X * 10.0);
        let before = doc.bounds();
        assert_eq!(doc.transform_entities(&[Entity::Instance(a)], &[shift], false), Err(MoveError::Locked));
        assert_eq!(doc.transform_entities(&[Entity::Instance(a), Entity::Instance(b)], &[shift], false), Err(MoveError::Locked));
        assert_eq!(doc.bounds(), before, "nothing moved, not even the unlocked one");

        // A copy is fine: the locked one stays where it is, which is all the lock promises.
        assert!(doc.transform_entities(&[Entity::Instance(a)], &[shift], true).is_ok());

        // Not opened, since that is the way in to editing its contents.
        assert!(!doc.enter(a), "a locked group doesn't open");
        assert!(doc.path().is_empty());

        // Not deleted, and the Eraser dragging over both takes only the unlocked one.
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(a), Entity::Instance(b)]);
        doc.erase_selection();
        assert!(doc.container().instance(a).is_some(), "the locked one is still there");
        assert!(doc.container().instance(b).is_none(), "the unlocked one went");

        // Unlock and it behaves again.
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(a)]);
        assert_eq!(doc.unlock_selection(), 1);
        assert!(doc.transform_entities(&[Entity::Instance(a)], &[shift], false).is_ok());
        assert!(doc.enter(a));
    }

    #[test]
    fn hiding_a_group_takes_it_out_of_everything_the_drawing_is_asked_for() {
        let mut doc = Document::default();
        let (a, _b) = two_groups(&mut doc);
        doc.selection_mut().extend([Entity::Instance(a)]);

        assert_eq!(doc.hide_selection(), 1);
        assert!(doc.selection().is_empty(), "not left selected with nothing on screen to show it");
        let shown = |doc: &Document| doc.scene().root.instances().filter(|(_, i)| doc.scene().is_visible(i)).count();
        assert_eq!(shown(&doc), 1, "one of the two is out of the drawing");
        assert_eq!(crate::cutlist::cut_list(doc.scene()).materials.iter().map(|m| m.part_count()).sum::<usize>(), 1, "and out of the cut list with it");
        assert!(doc.view().vertices_of(&[Entity::Instance(a)]).is_empty(), "nothing of it in the view to pick");

        // View > Hidden Objects puts it back as a ghost, which is how it is got hold of again.
        doc.show_hidden_objects(true);
        assert!(!doc.view().vertices_of(&[Entity::Instance(a)]).is_empty(), "back in the view to be clicked");
        assert_eq!(shown(&doc), 1, "still not really there: not drawn for real, not a cut-list part");
        assert_eq!(crate::cutlist::cut_list(doc.scene()).materials.iter().map(|m| m.part_count()).sum::<usize>(), 1);

        doc.selection_mut().extend([Entity::Instance(a)]);
        assert!(doc.selection_hidden(), "so Edit > Hide reads Unhide");
        assert_eq!(doc.unhide_selection(), 1);
        assert_eq!(shown(&doc), 2, "both back");
        assert!(!doc.selection_hidden());
    }

    #[test]
    fn unhide_all_reaches_only_the_container_being_edited() {
        let mut doc = Document::default();
        let (outer, _) = two_groups(&mut doc);
        // A board inside `outer`, hidden in there.
        assert!(doc.enter(outer));
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 4.0, DVec3::Y * 4.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 1.0, false).unwrap();
        doc.select_all();
        let inner = doc.group_selection(crate::DefinitionKind::Group).expect("a group inside the group");
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(inner)]);
        assert_eq!(doc.hide_selection(), 1);
        doc.exit();

        // Out here, the other group is hidden too.
        doc.selection_mut().extend([Entity::Instance(outer)]);
        assert_eq!(doc.hide_selection(), 1);

        // Unhide All out here takes this container's and leaves the one buried in the group --
        // SketchUp's scope for it too, and the reason it has a reputation for not working.
        assert!(doc.anything_hidden());
        assert_eq!(doc.unhide_all(), 1);
        assert!(!doc.anything_hidden(), "nothing hidden out here now");
        assert!(doc.enter(outer));
        assert!(doc.anything_hidden(), "the one inside is still hidden, until you open the group");
        assert_eq!(doc.unhide_all(), 1);
    }

    #[test]
    fn selecting_by_tag_takes_every_group_carrying_it() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let rafters = doc.add_tag();
        doc.selection_mut().extend([Entity::Instance(a), Entity::Instance(b)]);
        assert_eq!(doc.tag_selection(Some(rafters)), 2);
        let c = doc.edit(|m| m.add_rectangle(DVec3::X * 20.0, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let c = doc.push_pull(c, 10.0, true).unwrap().unwrap();
        doc.selection_mut().clear();

        assert_eq!(doc.select_tagged(&[Some(rafters)], false), 2, "both rafters, and not the third board");
        assert_eq!(doc.selection().iter().collect::<Vec<_>>(), vec![Entity::Instance(a), Entity::Instance(b)]);
        assert!(!doc.tagged_elsewhere(&[Some(rafters)]), "nothing with it is buried in a group");

        // Untagged is a tag to select by: it is how you find what you forgot to tag.
        assert_eq!(doc.select_tagged(&[None], false), 1);
        assert_eq!(doc.selection().iter().collect::<Vec<_>>(), vec![Entity::Instance(c)]);

        // A hidden tag has nothing to select: a hidden group is dropped from the selection at the
        // next edit anyway, so taking it now would be a selection that quietly empties itself.
        doc.set_tag_visible(rafters, false);
        assert_eq!(doc.select_tagged(&[Some(rafters)], false), 0);
    }

    /// Invert Selection (SketchUp's Edit > Invert Selection, Ctrl+Shift+I): the quickest way to
    /// say "everything but this". Hidden objects are left out, since they aren't there to click.
    #[test]
    fn inverting_the_selection_takes_everything_else() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let f = doc.edit(|m| m.add_rectangle(DVec3::X * 40.0, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let c = doc.push_pull(f, 10.0, true).unwrap().unwrap();

        doc.selection_mut().extend([Entity::Instance(a)]);
        doc.invert_selection();
        let held: BTreeSet<Entity> = doc.selection().iter().collect();
        assert!(!held.contains(&Entity::Instance(a)), "what was selected is dropped");
        assert!(held.contains(&Entity::Instance(b)) && held.contains(&Entity::Instance(c)), "the others are taken: {held:?}");

        // Inverting twice is the identity, where nothing is hidden.
        doc.invert_selection();
        assert_eq!(doc.selection().iter().collect::<Vec<_>>(), vec![Entity::Instance(a)]);

        // A hidden object isn't there to click, so inverting doesn't hand it back.
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(b)]);
        doc.hide_selection();
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(a)]);
        doc.invert_selection();
        let held: BTreeSet<Entity> = doc.selection().iter().collect();
        assert!(!held.contains(&Entity::Instance(b)), "the hidden one is left out: {held:?}");
        assert!(held.contains(&Entity::Instance(c)));
    }

    /// SketchUp's Select submenu. All three *add* to the selection rather than replacing it --
    /// they are ways of growing what you have -- and each answers how many it added, so the
    /// window can say nothing happened instead of looking broken.
    #[test]
    fn the_select_submenu_grows_the_selection_the_way_sketchup_does() {
        let mut doc = Document::default();
        // One board on its own, and a second well away from it, both loose.
        let near = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 10.0, DVec3::Y * 10.0, DVec3::Z)).unwrap();
        doc.push_pull(near, 2.0, false).unwrap();
        let far = doc.edit(|m| m.add_rectangle(DVec3::X * 50.0, DVec3::X * 10.0, DVec3::Y * 10.0, DVec3::Z)).unwrap();
        doc.push_pull(far, 2.0, false).unwrap();
        let faces = doc.model().faces().count();
        assert_eq!(faces, 12, "two closed boxes");

        // Bounding Edges: the four edges around one face.
        let top = doc.model().faces().find(|(_, f)| f.normal.z > 0.9).map(|(id, _)| id).unwrap();
        doc.selection_mut().extend([Entity::Face(top)]);
        assert_eq!(doc.select_bounding_edges(), 4, "a rectangle's four edges");
        assert!(doc.selection().contains(Entity::Face(top)), "and the face stays");
        // Again adds nothing, since they are already held.
        assert_eq!(doc.select_bounding_edges(), 0);

        // Connected Faces: from those edges, the faces that use them. Four sides plus the top,
        // which is already in, so four are new.
        assert_eq!(doc.select_connected_faces(), 4, "the four sides around the top");

        // All Connected: the whole box the top belongs to, and nothing of the far one.
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Face(top)]);
        let added = doc.select_connected();
        let held: BTreeSet<Entity> = doc.selection().iter().collect();
        let held_faces = held.iter().filter(|e| matches!(e, Entity::Face(_))).count();
        assert_eq!(held_faces, 6, "one box's six faces, not the other box's: {held_faces}");
        assert_eq!(added, held.len() - 1, "everything but the face we started from");
        // Nothing of the far board came along.
        let far_top = doc.model().faces().find(|(id, f)| f.normal.z > 0.9 && *id != top).map(|(id, _)| id).unwrap();
        assert!(!held.contains(&Entity::Face(far_top)), "the far board is not connected");
    }

    /// Shift gathers several tags into one selection, a tag at a time -- asked for from the app,
    /// and ours rather than SketchUp's, which multi-selects tags in its panel but says nothing
    /// about what Select All Tagged then does.
    #[test]
    fn shift_adds_another_tags_things_to_what_is_already_selected() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let c = doc.edit(|m| m.add_rectangle(DVec3::X * 40.0, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let c = doc.push_pull(c, 10.0, true).unwrap().unwrap();
        let rafters = doc.add_tag();
        let joists = doc.add_tag();
        doc.selection_mut().extend([Entity::Instance(a), Entity::Instance(b)]);
        doc.tag_selection(Some(rafters));
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(c)]);
        doc.tag_selection(Some(joists));
        doc.selection_mut().clear();

        assert_eq!(doc.select_tagged(&[Some(rafters)], false), 2);
        assert_eq!(doc.selection().len(), 2);
        // Shift: the joists join them rather than replacing them.
        assert_eq!(doc.select_tagged(&[Some(joists)], true), 1, "what this tag put in, not the total");
        assert_eq!(doc.selection().len(), 3, "both tags now held at once");

        // Without Shift it replaces, as before.
        assert_eq!(doc.select_tagged(&[Some(joists)], false), 1);
        assert_eq!(doc.selection().len(), 1);

        // Adding the same tag twice doesn't double-count it.
        assert_eq!(doc.select_tagged(&[Some(joists)], true), 1);
        assert_eq!(doc.selection().len(), 1, "already in the selection");
    }

    #[test]
    fn everything_painted_with_one_material_selects_again_and_shift_gathers_two() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let walnut = doc.add_material(MaterialKind::SolidWood);
        let maple = doc.add_material(MaterialKind::SolidWood);
        doc.paint(&[Entity::Instance(a), Entity::Instance(b)], Some(walnut));
        // A loose face painted too, since faces carry their own paint as well as groups do.
        let loose = doc.edit(|m| m.add_rectangle(DVec3::X * 40.0, DVec3::X * 6.0, DVec3::Y * 6.0, DVec3::Z)).unwrap();
        doc.paint(&[Entity::Face(loose)], Some(maple));
        doc.selection_mut().clear();

        assert_eq!(doc.select_painted(walnut, false), 2, "both walnut boards");
        assert_eq!(doc.selection().len(), 2);
        assert!(!doc.painted_elsewhere(walnut), "nothing walnut inside a group");

        // Shift: the maple face joins them rather than replacing them, as a second tag does.
        assert_eq!(doc.select_painted(maple, true), 1, "what this material put in, not the total");
        assert_eq!(doc.selection().len(), 3, "both materials held at once");

        // Without Shift it replaces.
        assert_eq!(doc.select_painted(maple, false), 1);
        assert_eq!(doc.selection(), &{
            let mut only = Selection::default();
            only.extend([Entity::Face(loose)]);
            only
        });

        // Asking twice doesn't double-count.
        assert_eq!(doc.select_painted(maple, true), 1);
        assert_eq!(doc.selection().len(), 1, "already in the selection");
    }

    #[test]
    fn walnut_inside_a_group_is_reported_rather_than_half_selected() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let walnut = doc.add_material(MaterialKind::SolidWood);
        doc.paint(&[Entity::Instance(a)], Some(walnut));
        // The second board painted walnut inside a group of its own, where no one selection
        // reaches both -- SketchUp's own shortfall, which we say instead of coming up short.
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(b)]);
        let outer = doc.group_selection(DefinitionKind::Group).unwrap();
        assert!(doc.enter(outer), "into the group");
        let inner: Vec<InstanceId> = doc.container().instances().map(|(id, _)| id).collect();
        doc.paint(&inner.iter().copied().map(Entity::Instance).collect::<Vec<_>>(), Some(walnut));

        assert_eq!(doc.select_painted(walnut, false), 1, "the one in here");
        assert!(doc.painted_elsewhere(walnut), "the one out at the top level");

        doc.exit();
        assert_eq!(doc.select_painted(walnut, false), 1, "the one out here");
        assert!(doc.painted_elsewhere(walnut), "the one inside the group");
    }

    #[test]
    fn a_tag_used_inside_a_group_is_reported_rather_than_half_selected() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let rafters = doc.add_tag();
        // One tagged board out here, and one tagged board inside a group of its own.
        doc.selection_mut().extend([Entity::Instance(a)]);
        doc.tag_selection(Some(rafters));
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(b)]);
        let outer = doc.group_selection(DefinitionKind::Group).unwrap();
        assert!(doc.enter(outer), "into the group");
        let inner: Vec<InstanceId> = doc.container().instances().map(|(id, _)| id).collect();
        doc.selection_mut().extend(inner.iter().copied().map(Entity::Instance));
        assert_eq!(doc.tag_selection(Some(rafters)), 1);

        assert_eq!(doc.select_tagged(&[Some(rafters)], false), 1, "the one in here");
        assert!(doc.tagged_elsewhere(&[Some(rafters)]), "the one out at the top level");

        doc.exit();
        assert_eq!(doc.select_tagged(&[Some(rafters)], false), 1, "the one out here");
        assert!(doc.tagged_elsewhere(&[Some(rafters)]), "the one inside the group");
    }

    #[test]
    fn a_folder_means_every_tag_under_it() {
        let mut doc = Document::default();
        let roof = doc.add_tag_folder();
        let rafters = doc.add_tag();
        let sheathing = doc.add_tag();
        let walls = doc.add_tag();
        assert!(doc.move_tag(rafters, Some(roof)));
        assert!(doc.move_tag(sheathing, Some(roof)));
        let mut under = doc.scene().tags_under(roof);
        under.sort_by_key(|t| doc.scene().tag_path(*t));
        assert_eq!(under, vec![rafters, sheathing], "the folder itself is not a tag to put on anything");
        assert!(!under.contains(&walls));
        assert_eq!(doc.scene().tags_under(rafters), vec![rafters], "a tag under itself");
    }

    #[test]
    fn deleting_a_tag_untags_and_shows_its_groups() {
        let mut doc = Document::default();
        let (a, _) = two_groups(&mut doc);
        let tag = doc.add_tag();
        doc.selection_mut().extend([Entity::Instance(a)]);
        doc.tag_selection(Some(tag));
        doc.set_tag_visible(tag, false);
        doc.delete_tag(tag);
        assert_eq!(doc.scene().tags().count(), 0);
        assert_eq!(doc.container().instance(a).unwrap().tag, None);
        assert_eq!(doc.view().model().faces().count(), 12);
    }

    #[test]
    fn tag_names_follow_sketchup_defaults_and_rename() {
        let mut doc = Document::default();
        let first = doc.add_tag();
        let second = doc.add_tag();
        assert_eq!(doc.scene().tag(first).unwrap().name, "Tag");
        assert_eq!(doc.scene().tag(second).unwrap().name, "Tag1");
        doc.rename_tag(first, "  Legs ");
        assert_eq!(doc.scene().tag(first).unwrap().name, "Legs");
        doc.rename_tag(first, "   ");
        assert_eq!(doc.scene().tag(first).unwrap().name, "Legs");
    }

    #[test]
    fn mixed_selection_has_no_single_tag() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let tag = doc.add_tag();
        doc.selection_mut().extend([Entity::Instance(a)]);
        doc.tag_selection(Some(tag));
        doc.selection_mut().extend([Entity::Instance(b)]);
        assert_eq!(doc.selection_tag(), None);
    }

    #[test]
    fn painting_a_group_colors_its_faces_through_the_view() {
        let mut doc = Document::default();
        let (a, b) = two_groups(&mut doc);
        let oak = doc.add_material(MaterialKind::SolidWood);
        assert_eq!(doc.scene().material(oak).unwrap().name, "Wood");
        assert_eq!(doc.paint(&[Entity::Instance(a)], Some(oak)), 1);
        let view = doc.view();
        let painted = view.model().faces().filter(|(id, _)| view.face_material(*id) == Some(oak)).count();
        assert_eq!(painted, 6, "only board a's faces show oak");
        assert_eq!(doc.material_of(Entity::Instance(b)), None);
    }

    #[test]
    fn a_face_painted_inside_overrides_the_group() {
        let mut doc = Document::default();
        let (a, _) = two_groups(&mut doc);
        let wood = doc.add_material(MaterialKind::SolidWood);
        let edge_band = doc.add_material(MaterialKind::Other);
        doc.paint(&[Entity::Instance(a)], Some(wood));
        doc.enter(a);
        let top = doc.model().faces().find(|(_, f)| f.normal.z > 0.5).map(|(id, _)| id).unwrap();
        doc.paint(&[Entity::Face(top)], Some(edge_band));
        let view = doc.view();
        // Inside, the group's faces still inherit wood, except the painted top.
        assert_eq!(view.face_material(top), Some(edge_band));
        let wood_faces = view.model().faces().filter(|(id, _)| view.face_material(*id) == Some(wood)).count();
        assert_eq!(wood_faces, 5);
    }

    #[test]
    fn push_pull_keeps_the_painted_face_on_the_moved_end() {
        let mut doc = Document::default();
        let face = profile(&mut doc);
        let ply = doc.add_material(MaterialKind::SheetGood);
        doc.paint(&[Entity::Face(face)], Some(ply));
        doc.push_pull(face, 0.75, false).unwrap();
        let painted: Vec<_> = doc.model().faces().filter(|(_, f)| f.material == Some(ply)).map(|(_, f)| f.normal).collect();
        // The original face (now the bottom) and the new top keep the paint; walls don't.
        assert_eq!(painted.len(), 2);
        assert!(doc.scene().material(ply).unwrap().standard.thicknesses.contains(&0.75));
    }

    #[test]
    fn deleting_a_material_unpaints_everything() {
        let mut doc = Document::default();
        let (a, _) = two_groups(&mut doc);
        let wood = doc.add_material(MaterialKind::SolidWood);
        doc.paint(&[Entity::Instance(a)], Some(wood));
        doc.delete_material(wood);
        assert_eq!(doc.material_of(Entity::Instance(a)), None);
        assert_eq!(doc.scene().materials().count(), 0);
    }

    #[test]
    fn dragging_a_color_is_one_undo_step() {
        let mut doc = Document::default();
        let wood = doc.add_material(MaterialKind::SolidWood);
        for shade in 0..20u8 {
            doc.edit_material(wood, |m| m.color = [shade, shade, shade]);
        }
        assert_eq!(doc.scene().material(wood).unwrap().color, [19, 19, 19]);
        doc.undo();
        assert_ne!(doc.scene().material(wood).unwrap().color, [0, 0, 0], "back to before the drag");
        assert!(doc.scene().material(wood).is_some(), "the material itself wasn't undone");
        doc.undo();
        assert!(doc.scene().material(wood).is_none());
    }

    #[test]
    fn default_names_count_up() {
        let mut doc = Document::default();
        let a = doc.add_material(MaterialKind::SheetGood);
        let b = doc.add_material(MaterialKind::SheetGood);
        assert_eq!(doc.scene().material(a).unwrap().name, "Plywood");
        assert_eq!(doc.scene().material(b).unwrap().name, "Plywood 2");
    }
}

#[cfg(test)]
mod context_tests {
    use glam::DVec3;

    use super::*;
    use crate::{DefinitionKind, Guide};

    /// A 1.5 x 3.5 x 30 board as loose geometry, from the origin.
    fn loose_board(doc: &mut Document, at: DVec3) -> Vec<Entity> {
        let face = doc.edit(|m| m.add_rectangle(at, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z).unwrap());
        doc.push_pull(face, 30.0, false).unwrap();
        doc.model().connected(Entity::Face(face)).into_iter().collect()
    }

    /// The same board, auto-grouped the way Push/Pull leaves one.
    fn grouped_board(doc: &mut Document, at: DVec3) -> InstanceId {
        let face = doc.edit(|m| m.add_rectangle(at, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z).unwrap());
        doc.push_pull(face, 30.0, true).unwrap().expect("Push/Pull groups it")
    }

    /// Where a group's box sits in the drawing, along one axis.
    fn instance_span(doc: &Document, id: InstanceId, axis: usize) -> (f64, f64) {
        let instance = doc.container().instance(id).expect("a live instance");
        let corners = doc.scene().instance_box_corners(instance);
        let along: Vec<f64> = corners.iter().map(|p| p[axis]).collect();
        (along.iter().copied().fold(f64::INFINITY, f64::min), along.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    }

    /// Every face of a closed solid points away from the middle of it, so this catches geometry
    /// turned inside out however it got that way.
    fn faces_point_outward(model: &Model) -> bool {
        let Some((lo, hi)) = model.bounds() else { return false };
        let middle = (lo + hi) * 0.5;
        model.faces().all(|(_, face)| {
            let points = model.loop_points(&face.outer);
            let centroid = points.iter().fold(DVec3::ZERO, |a, &p| a + p) / points.len() as f64;
            (centroid - middle).dot(face.normal) > 0.0
        })
    }

    /// Winding and normal agree, which is what `Face::outer` promises and what a mirror breaks.
    fn winding_matches_normals(model: &Model) -> bool {
        model.faces().all(|(_, face)| {
            let normal = crate::model::newell_normal(&model.loop_points(&face.outer));
            normal.length() > crate::EPS && normal.normalize().dot(face.normal) > 0.99
        })
    }

    /// A model's shape, to compare two of them by (`Model` has no `PartialEq`).
    fn shape(model: &Model) -> Vec<(DVec3, Vec<DVec3>)> {
        model.faces().map(|(_, f)| (f.normal, model.loop_points(&f.outer))).collect()
    }

    #[test]
    fn flipping_loose_geometry_mirrors_it_in_place_without_turning_it_inside_out() {
        let mut doc = Document::default();
        let board = loose_board(&mut doc, DVec3::ZERO);
        doc.selection_mut().extend(board);
        let before = doc.model().bounds().unwrap();
        assert!(faces_point_outward(doc.model()), "the solid starts out right side out");
        assert!(doc.flip_selection(0).unwrap());
        let after = doc.model().bounds().unwrap();
        assert!(after.0.abs_diff_eq(before.0, 1e-9) && after.1.abs_diff_eq(before.1, 1e-9), "the box doesn't move");
        assert!(faces_point_outward(doc.model()), "the front faces are still the front faces");
        assert!(winding_matches_normals(doc.model()), "each face is still wound around its normal");
    }

    #[test]
    fn flipping_twice_along_the_same_axis_puts_loose_geometry_back() {
        let mut doc = Document::default();
        let board = loose_board(&mut doc, DVec3::new(2.0, -1.0, 0.5));
        doc.selection_mut().extend(board);
        let before = shape(doc.model());
        for axis in 0..3 {
            assert!(doc.flip_selection(axis).unwrap());
            assert!(doc.flip_selection(axis).unwrap());
        }
        let after = shape(doc.model());
        assert_eq!(before.len(), after.len(), "the same faces");
        for ((n0, l0), (n1, l1)) in before.into_iter().zip(after) {
            assert!(n0.abs_diff_eq(n1, 1e-9), "normal {n0} became {n1}");
            assert_eq!(l0.len(), l1.len());
            assert!(l0.iter().zip(&l1).all(|(a, b)| a.abs_diff_eq(*b, 1e-9)), "{l0:?} became {l1:?}");
        }
    }

    #[test]
    fn a_flipped_group_reverses_its_own_axis_and_leaves_its_definition_alone() {
        let mut doc = Document::default();
        let board = grouped_board(&mut doc, DVec3::ZERO);
        // Turned to a corner, so flipping along the drawing's red would be the wrong plane.
        let quarter = DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_4);
        doc.transform_entities(&[Entity::Instance(board)], &[quarter], false).unwrap();
        let before = doc.container().instance(board).unwrap().transform;
        let definition = doc.container().instance(board).unwrap().definition;
        let geometry = shape(&doc.scene().definition(definition).unwrap().container.model);
        doc.selection_mut().extend([Entity::Instance(board)]);
        assert!(doc.flip_selection(0).unwrap());
        let after = doc.container().instance(board).unwrap().transform;
        assert!(after.matrix3.x_axis.abs_diff_eq(-before.matrix3.x_axis, 1e-9), "its own red is reversed");
        assert!(after.matrix3.y_axis.abs_diff_eq(before.matrix3.y_axis, 1e-9), "green is left alone");
        assert!(after.matrix3.z_axis.abs_diff_eq(before.matrix3.z_axis, 1e-9), "blue is left alone");
        assert!(after.matrix3.determinant() < 0.0, "it is the other hand now");
        let later = shape(&doc.scene().definition(definition).unwrap().container.model);
        assert_eq!(geometry.len(), later.len(), "the flip is in the placement, not the part");
        for ((n0, l0), (n1, l1)) in geometry.into_iter().zip(later) {
            assert!(n0.abs_diff_eq(n1, 1e-12) && l0.len() == l1.len(), "the part itself is untouched");
            assert!(l0.iter().zip(&l1).all(|(a, b)| a.abs_diff_eq(*b, 1e-12)), "the part itself is untouched");
        }
        assert!(faces_point_outward(doc.view().model()), "what gets drawn and picked isn't inside out");
        assert!(winding_matches_normals(doc.view().model()), "and it is wound around its normals");
    }

    #[test]
    fn flipping_one_copy_of_a_component_leaves_the_other_where_it_was() {
        let mut doc = Document::default();
        let board = grouped_board(&mut doc, DVec3::ZERO);
        doc.selection_mut().extend([Entity::Instance(board)]);
        let part = doc.group_selection(DefinitionKind::Component).unwrap();
        let Entity::Instance(copy) = doc.transform_entities(&[Entity::Instance(part)], &[DAffine3::from_translation(DVec3::X * 12.0)], true).unwrap()[0] else {
            panic!("the copy is an instance")
        };
        let definition = doc.container().instance(part).unwrap().definition;
        assert_eq!(doc.scene().instance_count(definition), 2, "one component, placed twice");
        let other = doc.container().instance(copy).unwrap().transform;
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(part)]);
        assert!(doc.flip_selection(1).unwrap());
        assert_eq!(doc.container().instance(copy).unwrap().transform, other, "the other copy doesn't move");
        assert_eq!(doc.scene().instance_count(definition), 2, "and it stays one shared component");
    }

    #[test]
    fn the_build_sheet_asks_for_one_of_each_hand() {
        let mut doc = Document::default();
        let board = grouped_board(&mut doc, DVec3::ZERO);
        doc.selection_mut().extend([Entity::Instance(board)]);
        let part = doc.group_selection(DefinitionKind::Component).unwrap();
        doc.transform_entities(&[Entity::Instance(part)], &[DAffine3::from_translation(DVec3::X * 12.0)], true).unwrap();
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(part)]);
        assert!(doc.flip_selection(2).unwrap());
        let list = crate::cutlist::cut_list(doc.scene());
        let sheets = crate::buildsheet::sheets(doc.scene(), &list);
        let (_, sheet, _) = sheets.first().expect("the part has a build sheet");
        assert_eq!((sheet.count, sheet.mirrored), (2, 1), "two to make, one of them the other hand");
    }

    #[test]
    fn a_flipped_part_is_the_same_part_in_the_cut_list() {
        let mut doc = Document::default();
        let board = grouped_board(&mut doc, DVec3::ZERO);
        let before = crate::cutlist::cut_list(doc.scene());
        doc.selection_mut().extend([Entity::Instance(board)]);
        assert!(doc.flip_selection(2).unwrap());
        let after = crate::cutlist::cut_list(doc.scene());
        let size = |list: &crate::cutlist::CutList| {
            let part = &list.materials[0].parts[0];
            (part.length, part.width, part.thickness)
        };
        assert_eq!(size(&before), size(&after), "mirroring a board doesn't change what you cut");
    }

    #[test]
    fn flipping_several_groups_swaps_their_ends_about_the_middle_of_the_lot() {
        let mut doc = Document::default();
        let left = grouped_board(&mut doc, DVec3::ZERO);
        let right = grouped_board(&mut doc, DVec3::new(20.0, 0.0, 0.0));
        doc.selection_mut().extend([Entity::Instance(left), Entity::Instance(right)]);
        let before = doc.bounds().unwrap();
        let was_left = instance_span(&doc, left, 0);
        assert!(doc.flip_selection(0).unwrap());
        let after = doc.bounds().unwrap();
        assert!(after.0.abs_diff_eq(before.0, 1e-9) && after.1.abs_diff_eq(before.1, 1e-9), "same box, both of them");
        let now = instance_span(&doc, left, 0);
        assert!(now.0 > was_left.1, "the left board is on the right now: {was_left:?} -> {now:?}");
    }

    #[test]
    fn flipping_is_one_undo_step_and_needs_a_selection() {
        let mut doc = Document::default();
        let board = loose_board(&mut doc, DVec3::ZERO);
        let before: Vec<DVec3> = doc.model().vertices().map(|(_, p)| p).collect();
        assert!(!doc.flip_selection(0).unwrap(), "nothing selected, nothing flipped");
        doc.selection_mut().extend(board);
        assert!(doc.flip_selection(0).unwrap());
        assert_ne!(doc.model().vertices().map(|(_, p)| p).collect::<Vec<_>>(), before, "it moved");
        assert!(doc.undo());
        assert_eq!(doc.model().vertices().map(|(_, p)| p).collect::<Vec<_>>(), before, "one undo puts it back");
    }

    #[test]
    fn flipping_part_of_a_piece_is_refused_rather_than_mangling_it() {
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z).unwrap());
        doc.push_pull(face, 30.0, false).unwrap();
        // One face of the solid, not the whole of it: the sides hanging off it would fold over
        // into bow ties, so it is refused (which of the two ways it is refused depends on the
        // shape, and either way the drawing is left as it was).
        doc.selection_mut().extend([Entity::Face(face)]);
        let before: Vec<DVec3> = doc.model().vertices().map(|(_, p)| p).collect();
        assert!(doc.flip_selection(0).is_err());
        assert_eq!(doc.model().vertices().map(|(_, p)| p).collect::<Vec<_>>(), before, "nothing changed");
    }

    #[test]
    fn a_guide_flips_with_what_it_was_measured_from() {
        let mut doc = Document::default();
        let board = loose_board(&mut doc, DVec3::ZERO);
        let guide = doc.edit(|m| m.add_guide(Guide::Point(DVec3::new(0.25, 1.0, 0.0))));
        doc.selection_mut().extend(board);
        doc.selection_mut().extend([Entity::Guide(guide)]);
        assert!(doc.flip_selection(0).unwrap());
        // The board spans x 0..1.5, so the middle is 0.75 and the point mirrors to 1.25.
        assert_eq!(doc.model().guide(guide), Some(&Guide::Point(DVec3::new(1.25, 1.0, 0.0))));
    }

    #[test]
    fn reverse_faces_turns_the_selected_ones_over() {
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z).unwrap());
        doc.selection_mut().extend([Entity::Face(face)]);
        assert!(doc.reverse_selected_faces());
        assert!(doc.model().face(face).unwrap().normal.z < -0.99);
        assert!(doc.undo());
        assert!(doc.model().face(face).unwrap().normal.z > 0.99, "one undo step");
    }

    #[test]
    fn make_unique_splits_one_copy_off() {
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z).unwrap());
        doc.selection_mut().extend([Entity::Face(face)]);
        let part = doc.group_selection(DefinitionKind::Component).unwrap();
        let copy = doc.transform_entities(&[Entity::Instance(part)], &[DAffine3::from_translation(DVec3::X * 5.0)], true).unwrap()[0];
        doc.selection_mut().clear();
        doc.selection_mut().extend([copy]);
        assert!(doc.make_selection_unique());
        let Entity::Instance(copy) = copy else { panic!() };
        let def = |doc: &Document, i: InstanceId| doc.container().instance(i).unwrap().definition;
        assert_ne!(def(&doc, part), def(&doc, copy));
        assert!(!doc.make_selection_unique(), "already its own");
    }

    #[test]
    fn hidden_guides_arent_in_the_view() {
        let mut doc = Document::default();
        doc.edit(|m| m.add_guide(Guide::Point(DVec3::ONE)));
        assert_eq!(doc.view().model().guides().count(), 1);
        doc.set_guides_hidden(true);
        assert_eq!(doc.view().model().guides().count(), 0);
        assert_eq!(doc.model().guides().count(), 1, "still in the drawing");
    }

    #[test]
    fn dimensions_and_text_hide_on_their_own() {
        let mut doc = Document::default();
        doc.add_guide(Guide::Point(DVec3::ONE));
        doc.add_note(Guide::Dimension { a: DVec3::ZERO, b: DVec3::X, offset: DVec3::Y });
        doc.add_note(Guide::Text { at: DVec3::ZERO, offset: DVec3::ZERO, text: "Top".into() });
        let shown = |doc: &Document| doc.view().model().guides().count();
        doc.set_guides_hidden(true);
        assert_eq!(shown(&doc), 2, "notes stay when guides are hidden");
        doc.set_dimensions_hidden(true);
        assert_eq!(shown(&doc), 1);
        doc.set_text_hidden(true);
        assert_eq!(shown(&doc), 0);
        doc.add_note(Guide::Text { at: DVec3::ONE, offset: DVec3::ZERO, text: "Back".into() });
        assert_eq!(shown(&doc), 2, "a new note shows its kind again");
        assert!(doc.scene().dimensions_hidden);
    }
}
