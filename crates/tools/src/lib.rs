//! Tools and their state machines, independent of the UI toolkit. The UI translates pointer and
//! keyboard input into calls on [`Tools`], and draws what [`Tools::overlay`] returns.

mod arc;
mod arcs;
mod axes_tool;
mod board;
pub mod camera;
mod carry;
mod circle;
mod eraser;
pub mod infer;
mod line;
mod move_tool;
mod notes;
mod offset;
mod paint;
pub mod pick;
mod push_pull;
mod rectangle;
mod rotate;
mod rotated;
mod scale;
mod select;
mod tape;

use glam::{DAffine3, DVec3, Vec2};
use woodsketch_doc::{Document, units};
use woodsketch_i18n::t;
use woodsketch_view::OrbitCamera;

use arc::ArcTool;
use board::BoardTool;
pub use board::Picked;
use carry::Carry;
use circle::CircleTool;
use eraser::EraserTool;
use line::LineTool;
use move_tool::MoveTool;
use offset::OffsetTool;
use paint::PaintTool;
use pick::Screen;
pub use pick::{Snap, SnapKind};
use push_pull::PushPullTool;
use rectangle::RectangleTool;
use rotate::RotateTool;
use scale::ScaleTool;
use select::SelectTool;
use tape::TapeTool;

/// Every tool on the toolbar, with SketchUp's default shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolId {
    Select,
    Eraser,
    PaintBucket,
    Line,
    Arc,
    Rectangle,
    Circle,
    Polygon,
    CenterArc,
    ThreePointArc,
    Pie,
    RotatedRectangle,
    Board,
    PushPull,
    Move,
    Rotate,
    Scale,
    Offset,
    TapeMeasure,
    Protractor,
    Dimension,
    Text,
    /// Move and turn the drawing's own red, green and blue axes.
    Axes,
    Orbit,
    Pan,
    Zoom,
    /// Drag a box and what was inside it fills the viewport.
    ZoomWindow,
    /// How wide the view is: drag, or type an angle (or a focal length, `35mm`).
    FieldOfView,
    /// Stand the eye somewhere: click a spot (or drag from it to what to look at).
    PositionCamera,
    /// Turn in place from where the eye stands, as a tripod does.
    LookAround,
    /// Walk through the drawing like a game: the mouse looks, W A S D or the arrows walk (the
    /// viewport runs it; tools see no clicks).
    Walk,
}

impl ToolId {
    pub const ALL: [Self; 31] = [
        Self::Select,
        Self::Eraser,
        Self::PaintBucket,
        Self::Line,
        Self::Arc,
        Self::Rectangle,
        Self::Circle,
        Self::Polygon,
        Self::CenterArc,
        Self::ThreePointArc,
        Self::Pie,
        Self::RotatedRectangle,
        Self::Board,
        Self::PushPull,
        Self::Move,
        Self::Rotate,
        Self::Scale,
        Self::Offset,
        Self::TapeMeasure,
        Self::Protractor,
        Self::Dimension,
        Self::Text,
        Self::Axes,
        Self::Orbit,
        Self::Pan,
        Self::Zoom,
        Self::ZoomWindow,
        Self::FieldOfView,
        Self::PositionCamera,
        Self::LookAround,
        Self::Walk,
    ];

    /// What the tool is called, in the language in use. A `String` rather than a
    /// `&'static str` because a translation can't be a literal in the binary.
    pub fn name(self) -> String {
        match self {
            Self::Select => t!("tool-name-select"),
            Self::Eraser => t!("tool-name-eraser"),
            Self::PaintBucket => t!("tool-name-paint-bucket"),
            Self::Line => t!("tool-name-line"),
            Self::Arc => t!("tool-name-arc"),
            Self::Rectangle => t!("tool-name-rectangle"),
            Self::Circle => t!("tool-name-circle"),
            Self::Polygon => t!("tool-name-polygon"),
            Self::CenterArc => t!("tool-name-center-arc"),
            Self::ThreePointArc => t!("tool-name-three-point-arc"),
            Self::Pie => t!("tool-name-pie"),
            Self::RotatedRectangle => t!("tool-name-rotated-rectangle"),
            Self::Board => t!("tool-name-board"),
            Self::PushPull => t!("tool-name-push-pull"),
            Self::Move => t!("tool-name-move"),
            Self::Rotate => t!("tool-name-rotate"),
            Self::Scale => t!("tool-name-scale"),
            Self::Offset => t!("tool-name-offset"),
            Self::TapeMeasure => t!("tool-name-tape-measure"),
            Self::Protractor => t!("tool-name-protractor"),
            Self::Dimension => t!("tool-name-dimension"),
            Self::Text => t!("tool-name-text"),
            Self::Axes => t!("tool-name-axes"),
            Self::Orbit => t!("tool-name-orbit"),
            Self::Pan => t!("tool-name-pan"),
            Self::Zoom => t!("tool-name-zoom"),
            Self::ZoomWindow => t!("tool-name-zoom-window"),
            Self::FieldOfView => t!("tool-name-field-of-view"),
            Self::PositionCamera => t!("tool-name-position-camera"),
            Self::LookAround => t!("tool-name-look-around"),
            Self::Walk => t!("tool-name-walk"),
        }
    }

    /// The key that activates the tool (SketchUp defaults).
    pub fn shortcut(self) -> char {
        match self {
            Self::Select => ' ',
            Self::Eraser => 'e',
            Self::PaintBucket => 'b',
            Self::Line => 'l',
            Self::Arc => 'a',
            Self::Rectangle => 'r',
            Self::Circle => 'c',
            // No key (as in SketchUp).
            Self::Polygon => '\0',
            Self::CenterArc => '\0',
            Self::ThreePointArc => '\0',
            Self::Pie => '\0',
            Self::RotatedRectangle => '\0',
            Self::Protractor => '\0',
            Self::Walk => '\0',
            Self::ZoomWindow => '\0',
            Self::FieldOfView => '\0',
            Self::PositionCamera => '\0',
            Self::LookAround => '\0',
            Self::Dimension => '\0',
            Self::Axes => '\0',
            Self::Text => '\0',
            Self::Board => 'w',
            Self::PushPull => 'p',
            Self::Move => 'm',
            Self::Rotate => 'q',
            Self::Scale => 's',
            Self::Offset => 'f',
            Self::TapeMeasure => 't',
            Self::Orbit => 'o',
            Self::Pan => 'h',
            Self::Zoom => 'z',
        }
    }

    pub fn shortcut_label(self) -> String {
        match self.shortcut() {
            ' ' => "Space".to_owned(),
            '\0' => String::new(),
            c => c.to_ascii_uppercase().to_string(),
        }
    }

    /// The tool a typed character activates. Uppercase letters are Shift combinations, which
    /// are not tool shortcuts.
    pub fn from_shortcut(c: char) -> Option<Self> {
        // Tools without a key (Polygon, Protractor) aren't found by one.
        Self::ALL.into_iter().find(|tool| c != '\0' && tool.shortcut() == c)
    }

    pub fn is_available(self) -> bool {
        // Every toolbar tool works now; new ones can start out unavailable ("coming soon").
        true
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// Left-button pointer input in viewport coordinates (points, origin top-left).
#[derive(Clone, Copy, Debug)]
pub enum PointerEvent {
    Move(Vec2),
    /// Press and release without dragging; `count` is 2 or 3 for double and triple clicks.
    Click {
        pos: Vec2,
        count: u8,
        mods: Modifiers,
    },
    DragStart {
        origin: Vec2,
    },
    Drag {
        pos: Vec2,
        delta: Vec2,
    },
    DragEnd {
        pos: Vec2,
        mods: Modifiers,
    },
}

/// What tools want drawn on top of the viewport.
#[derive(Default)]
pub struct Overlay {
    /// Preview geometry, e.g. the rectangle being sized.
    pub lines: Vec<[DVec3; 2]>,
    /// Highlighted model edges, e.g. the face Push/Pull would act on.
    pub highlight: Vec<[DVec3; 2]>,
    /// A rubber band from a base point, colored by the axis it follows.
    pub guide: Option<Guide>,
    pub protractor: Option<Protractor>,
    /// Rotation grips, and whether each is under the cursor.
    pub grips: Vec<(DVec3, bool)>,
    /// The inference point under the cursor.
    pub snap: Option<Snap>,
    /// A short note shown beside the mouse pointer, like SketchUp's "+" on the Tape Measure.
    /// Owned, because what it says comes from the catalog rather than from a literal.
    pub cursor_note: Option<String>,
    /// "From Point": a dotted line from the remembered point to where the cursor lines up with
    /// it, in the axis color.
    pub alignment: Option<(DVec3, DVec3, Axis)>,
    /// Axis guide lines (Rotate's protractor): faint lines in the axis colors.
    pub axis_lines: Vec<(DVec3, DVec3, Axis)>,
    /// The selected part's grain direction: a line through it along the grain.
    pub grain: Option<[DVec3; 2]>,
    /// The selected part's reference face (an outline just inside it) and edge (a line along it).
    pub reference_face: Option<[DVec3; 4]>,
    pub reference_edge: Option<[DVec3; 2]>,
    /// The face mark, edge mark and end line on it.
    pub reference_symbols: Vec<Vec<DVec3>>,
    /// Dashed lines: the box around the group being edited, a circle's line to the point it goes through.
    pub dashed: Vec<[DVec3; 2]>,
    /// Guides to preview or highlight (the drawing's own guides are drawn by the renderer), and
    /// whether each is highlighted.
    pub guides: Vec<(woodsketch_doc::Guide, bool)>,
    pub window: Option<SelectionWindow>,
}

/// The model axes, in SketchUp's colors: red X, green Y, blue Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    /// Which way it points **in the drawing's own axes** (the Axes tool), which are the world's
    /// until somebody moves them. Every inference, lock and typed direction comes through here,
    /// which is why moving the axes needs no changes anywhere else.
    pub fn dir(self) -> DVec3 {
        let axes = woodsketch_doc::axes::current();
        match self {
            Self::X => axes.red,
            Self::Y => axes.green,
            Self::Z => axes.blue(),
        }
    }

    /// SketchUp-style inference tooltip.
    pub fn label(self) -> String {
        match self {
            Self::X => t!("infer-on-red"),
            Self::Y => t!("infer-on-green"),
            Self::Z => t!("infer-on-blue"),
        }
    }
}

/// SketchUp's protractor: a circle in the plane through `center` with `normal`, with rays to
/// the starting direction and the current one.
#[derive(Clone, Copy, Debug)]
pub struct Protractor {
    pub center: DVec3,
    pub normal: DVec3,
    pub from: Option<DVec3>,
    pub to: Option<DVec3>,
}

/// How copies are laid out: `count` copies at multiples of the move or turn, or (divided)
/// spread evenly up to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Array {
    pub count: u32,
    pub divide: bool,
}

/// `3x`, `x3`, `*3` → 3 copies; `/3` → divide into 3.
pub(crate) fn parse_array(typed: &str) -> Option<Array> {
    let t = typed.trim().to_ascii_lowercase();
    let (number, divide) = match t.strip_prefix('/') {
        Some(n) => (n, true),
        None => (t.strip_prefix('*').or_else(|| t.strip_prefix('x')).or_else(|| t.strip_suffix('x'))?, false),
    };
    let count: u32 = number.trim().parse().ok()?;
    (count >= 1).then_some(Array { count, divide })
}

/// What's under the cursor, as an entity of the container being edited: an edge or face of
/// its own, or the group or component the picked geometry belongs to. `None` for nothing, or
/// for geometry outside the group being edited.
pub(crate) fn pick_resolved(doc: &Document, screen: pick::Screen<'_>, cursor: Vec2) -> Option<woodsketch_doc::Entity> {
    let view = doc.view();
    pick::pick_entity(view.model(), screen, cursor).and_then(|e| view.resolve(e))
}

/// Outline an entity of the container being edited, e.g. what a tool would pick up. Groups and
/// components get all their edges outlined.
pub(crate) fn highlight_entity(view: &woodsketch_doc::View, entity: woodsketch_doc::Entity, overlay: &mut Overlay) {
    use woodsketch_doc::{Entity, Owner};
    let model = view.model();
    match entity {
        Entity::Edge(id) => {
            if let Some(edge) = model.edge(id) {
                overlay.highlight.push(model.edge_points(edge));
            }
        }
        Entity::Face(id) => {
            for edge in model.face_edges(id).into_iter().filter_map(|e| model.edge(e)) {
                overlay.highlight.push(model.edge_points(edge));
            }
        }
        Entity::Instance(instance) => {
            for (id, edge) in model.edges() {
                if view.owner(Entity::Edge(id)) == Owner::Instance(instance) {
                    overlay.highlight.push(model.edge_points(edge));
                }
            }
        }
        // Guides are drawn with the rest of the guides (`Overlay::guides`), highlighted when selected.
        Entity::Guide(_) => {}
    }
}

impl Overlay {
    /// Map every point from the edited container's coordinates to the world.
    fn into_world(mut self, t: &DAffine3) -> Self {
        let p = |v: DVec3| t.transform_point3(v);
        let n = |v: DVec3| t.transform_vector3(v).normalize();
        for segment in self.lines.iter_mut().chain(self.highlight.iter_mut()).chain(self.dashed.iter_mut()).chain(self.grain.iter_mut()) {
            *segment = segment.map(p);
        }
        if let Some(snap) = &mut self.snap {
            snap.point = p(snap.point);
            snap.normal = n(snap.normal);
        }
        if let Some(guide) = &mut self.guide {
            guide.from = p(guide.from);
            guide.to = p(guide.to);
        }
        for (from, to, _) in &mut self.axis_lines {
            *from = p(*from);
            *to = p(*to);
        }
        if let Some((from, to, _)) = &mut self.alignment {
            *from = p(*from);
            *to = p(*to);
        }
        if let Some(protractor) = &mut self.protractor {
            protractor.center = p(protractor.center);
            protractor.normal = n(protractor.normal);
            protractor.from = protractor.from.map(p);
            protractor.to = protractor.to.map(p);
        }
        for (grip, _) in &mut self.grips {
            *grip = p(*grip);
        }
        for (guide, _) in &mut self.guides {
            *guide = match guide.clone() {
                woodsketch_doc::Guide::Line { point, dir } => woodsketch_doc::Guide::Line { point: p(point), dir: n(dir) },
                woodsketch_doc::Guide::Point(point) => woodsketch_doc::Guide::Point(p(point)),
                woodsketch_doc::Guide::Segment { a, b } => woodsketch_doc::Guide::Segment { a: p(a), b: p(b) },
                woodsketch_doc::Guide::Dimension { a, b, offset } => woodsketch_doc::Guide::Dimension { a: p(a), b: p(b), offset: n(offset) * offset.length() },
                woodsketch_doc::Guide::Text { at, offset, text } => woodsketch_doc::Guide::Text { at: p(at), offset: n(offset) * offset.length(), text },
            };
        }
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Guide {
    pub from: DVec3,
    pub to: DVec3,
    /// What it follows: an axis (in its color), or parallel/perpendicular to an edge (magenta).
    pub along: Option<infer::Along>,
}

#[derive(Clone, Copy, Debug)]
pub struct SelectionWindow {
    pub start: Vec2,
    pub end: Vec2,
    /// Dragged right-to-left: selects anything touched, drawn dashed.
    pub crossing: bool,
}

/// What the Measurements box is showing. Its *shape* matters and not only its text: one length can
/// be said again another way beside it, where a pair, an angle, a scale factor or a count cannot --
/// `10' 3" (123")` reads, and `10' 3" (123") x 8' (96")` does not. Scale is the reason this is a
/// type rather than a look at the text: it shows a bare `1.50`, which reads perfectly well as a
/// length and isn't one, so a box that guessed from the string would call a 20x scale `1' 8"`.
///
/// Each tool answers with one of these and its `measurement()` is written from it, so what is shown
/// and what it is can't drift apart.
#[derive(Clone, Debug, PartialEq)]
pub enum Measurement {
    /// One length, in inches. The only shape that can be said twice.
    Length(f64),
    /// Already written out, because it is not one length: a pair, an angle, a factor, a count.
    Other(String),
    /// Nothing to show.
    Nothing,
}

impl Measurement {
    /// The one length being shown, if that is what is being shown.
    pub fn length(&self) -> Option<f64> {
        match self {
            Self::Length(inches) => Some(*inches),
            _ => None,
        }
    }
}

impl std::fmt::Display for Measurement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Length(inches) => f.write_str(&units::format_length(*inches)),
            Self::Other(text) => f.write_str(text),
            Self::Nothing => Ok(()),
        }
    }
}

/// Points of vertical drag per zoom step with the Zoom tool.
const ZOOM_DRAG_POINTS_PER_STEP: f32 = 25.0;
/// What a point of vertical drag does to the field of view: about a doubling over a 120-point
/// drag, which covers 1° to 120° in a gesture or two without being twitchy at the narrow end.
const FOV_FACTOR_PER_POINT: f32 = 1.006;

pub struct Tools {
    active: ToolId,
    select: SelectTool,
    line: LineTool,
    tape: TapeTool,
    offset: OffsetTool,
    arc: ArcTool,
    circle: CircleTool,
    polygon: CircleTool,
    center_arc: arcs::CenterArcTool,
    three_point_arc: arcs::ThreePointArcTool,
    pie: arcs::CenterArcTool,
    rotated_rectangle: rotated::RotatedRectangleTool,
    board: BoardTool,
    scale: ScaleTool,
    eraser: EraserTool,
    rectangle: RectangleTool,
    push_pull: PushPullTool,
    move_tool: MoveTool,
    rotate: RotateTool,
    protractor: RotateTool,
    dimension: notes::DimensionTool,
    text: notes::TextTool,
    axes: axes_tool::AxesTool,
    paint: PaintTool,
    /// The material the Paint Bucket applies; `None` is the default material.
    pub active_material: Option<woodsketch_doc::MaterialId>,
    /// A grip rotation started by press-and-drag; finishes on release.
    grip_dragging: bool,
    /// Move just rotated with a grip, so typed angles and arrays go to that rotation.
    grip_rotated: bool,
    /// Measurements box text being typed.
    typed: String,
    /// One-off feedback (errors, "coming soon"), shown until the next action.
    message: Option<String>,
    /// What Copy or Cut took, for Paste.
    clip: Option<woodsketch_doc::clipboard::Clip>,
    /// Entity Info's "Pick": the part whose reference face or edge the next click sets.
    picking_reference: Option<woodsketch_doc::InstanceId>,
    /// Walking: the eye's height (the viewport keeps it up to date), and a typed one to go to.
    walk_eye: f64,
    walk_eye_typed: Option<f64>,
    /// Zoom Window: the box being dragged, in viewport points.
    window: Option<(Vec2, Vec2)>,
    /// Position Camera dragged rather than clicked: the point it started on, to stand at.
    eye_from: Option<DVec3>,
    /// The field of view to show in the Measurements box: the window keeps the camera, so it
    /// says what it is each frame, as it does Walk's eye height. A typed one goes back the same
    /// way, the Measurements box having no camera to apply it to.
    fov_shown: f32,
    fov_typed: Option<f32>,
    eye_typed: Option<f64>,
    /// How high Position Camera stands the eye, and what Look Around's typed height last set:
    /// SketchUp likewise keeps the last eye height you asked for and starts from a standing
    /// pair of eyes.
    eye_wanted: f64,
    /// How many levels [`Self::open_group_to_draw_on`] opened for the gesture in progress, so
    /// Esc can step back out of exactly those. It belongs to that one gesture: [`Self::cancel`]
    /// and the end of [`Self::pointer`] put it back to zero as soon as no drawing is in
    /// progress, because a drawing that finished left its geometry in the group and the group is
    /// then open for good, like one entered by hand.
    opened_to_draw: usize,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            active: ToolId::Select,
            select: SelectTool::default(),
            line: LineTool::default(),
            tape: TapeTool::default(),
            offset: OffsetTool::default(),
            arc: ArcTool::default(),
            circle: CircleTool::default(),
            polygon: CircleTool::polygon(),
            center_arc: arcs::CenterArcTool::new(false),
            three_point_arc: arcs::ThreePointArcTool::default(),
            pie: arcs::CenterArcTool::new(true),
            rotated_rectangle: rotated::RotatedRectangleTool::default(),
            board: BoardTool::default(),
            scale: ScaleTool::default(),
            eraser: EraserTool::default(),
            rectangle: RectangleTool::default(),
            push_pull: PushPullTool::default(),
            move_tool: MoveTool::default(),
            rotate: RotateTool::default(),
            protractor: RotateTool::protractor(),
            dimension: notes::DimensionTool::default(),
            text: notes::TextTool::default(),
            axes: axes_tool::AxesTool::default(),
            paint: PaintTool::default(),
            active_material: None,
            grip_dragging: false,
            grip_rotated: false,
            typed: String::new(),
            message: None,
            clip: None,
            picking_reference: None,
            walk_eye: 0.0,
            walk_eye_typed: None,
            window: None,
            eye_from: None,
            fov_shown: 0.0,
            fov_typed: None,
            eye_typed: None,
            eye_wanted: camera::EYE_HEIGHT,
            opened_to_draw: 0,
        }
    }
}

/// The reference face or edge of `part` from a click on it: the side of it under the cursor.
fn pick_reference(doc: &mut Document, screen: Screen<'_>, part: woodsketch_doc::InstanceId, pos: Vec2) -> Result<String, String> {
    let instance = *doc.container().instance(part).ok_or_else(|| t!("tools-part-gone"))?;
    let model = &doc.scene().definition(instance.definition).ok_or_else(|| t!("tools-part-gone"))?.container.model;
    // The click as a ray in the part's own coordinates.
    let ray = screen.ray(pos);
    let to_part = instance.transform.inverse();
    let local = pick::Ray { origin: to_part.transform_point3(ray.origin), dir: to_part.transform_vector3(ray.dir).normalize() };
    let (face, _) = pick::hit_face(model, &local).ok_or_else(|| t!("tools-click-part-reference"))?;
    let normal = model.face(face).ok_or_else(|| t!("tools-click-part"))?.normal;
    doc.set_reference(part, normal).map(str::to_owned).map_err(str::to_owned)
}

impl Tools {
    /// Entity Info's "Pick": the next click on `part` sets its reference face or edge.
    pub fn pick_reference_on(&mut self, part: woodsketch_doc::InstanceId) {
        self.cancel();
        self.active = ToolId::Select;
        self.picking_reference = Some(part);
    }

    /// Whether a click will pick a reference face or edge.
    pub fn picking_reference(&self) -> bool {
        self.picking_reference.is_some()
    }

    /// The Board tool: the stock it draws with, and whether lumber stands on edge.
    pub fn board(&self) -> &BoardTool {
        &self.board
    }

    pub fn board_mut(&mut self) -> &mut BoardTool {
        &mut self.board
    }

    pub fn active(&self) -> ToolId {
        self.active
    }

    pub fn activate(&mut self, tool: ToolId) {
        if !tool.is_available() {
            self.message = Some(t!("tool-coming-soon", "tool" => tool.name(), "key" => tool.shortcut_label()));
            return;
        }
        self.cancel();
        self.active = tool;
    }

    /// Move's rotation grips: a click or press on a grip rotates instead of moving, using the
    /// Rotate tool's logic. Returns `None` when the event is ordinary Move input.
    fn grip_pointer(&mut self, event: PointerEvent, doc: &mut Document, screen: Screen<'_>) -> Option<Result<(), String>> {
        if self.rotate.is_busy() {
            return Some(match event {
                PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. } => {
                    self.rotate.hover(doc, screen, pos);
                    Ok(())
                }
                PointerEvent::Click { pos, .. } => self.rotate.click(doc, screen, pos),
                // Press on a grip, drag to turn, release to finish.
                PointerEvent::DragEnd { pos, .. } if self.grip_dragging => {
                    self.grip_dragging = false;
                    self.rotate.click(doc, screen, pos)
                }
                _ => Ok(()),
            });
        }
        let pos = match event {
            PointerEvent::Click { pos, .. } => pos,
            PointerEvent::DragStart { origin } => origin,
            _ => return None,
        };
        // A new click or press ends the previous grip rotation's chance to be retyped.
        self.grip_rotated = false;
        let grip = self.move_tool.grip_under(doc, screen, pos)?;
        self.typed.clear();
        self.rotate.begin(grip.entities, grip.vertices, grip.center, grip.normal, grip.from);
        self.grip_dragging = matches!(event, PointerEvent::DragStart { .. });
        self.grip_rotated = true;
        Some(Ok(()))
    }

    /// Whether Move is turning with a grip, or just did (so typing changes that rotation).
    fn grip_active(&self) -> bool {
        self.active == ToolId::Move && (self.rotate.is_busy() || self.grip_rotated)
    }

    /// Abandon whatever the active tool is in the middle of.
    pub fn cancel(&mut self) {
        // No gesture, nothing for Esc to walk back out of: the group it opened stays open, as a
        // group entered by hand would.
        self.opened_to_draw = 0;
        self.picking_reference = None;
        self.grip_dragging = false;
        self.grip_rotated = false;
        self.typed.clear();
        self.message = None;
        self.select.cancel();
        self.line.cancel();
        self.tape.cancel();
        self.offset.cancel();
        self.arc.cancel();
        self.circle.cancel();
        self.polygon.cancel();
        self.center_arc.cancel();
        self.three_point_arc.cancel();
        self.pie.cancel();
        self.rotated_rectangle.cancel();
        self.board.cancel();
        self.scale.cancel();
        self.eraser.cancel();
        self.rectangle.cancel();
        self.push_pull.cancel();
        self.move_tool.cancel();
        self.axes.cancel();
        self.rotate.cancel();
        self.protractor.cancel();
        self.dimension.cancel();
        self.text.cancel();
        self.window = None;
        self.eye_from = None;
    }

    /// The camera tools that take pointer input of their own: a box to zoom into, a drag that
    /// opens the field of view, and the eye put down somewhere and aimed. They move the camera
    /// and never the drawing, so they go nowhere near the tools' own machinery.
    fn camera_pointer(&mut self, event: PointerEvent, doc: &Document, camera: &mut OrbitCamera, size: Vec2) {
        let aimed_at = |cursor: Vec2| pick::point_under(doc, camera, size, cursor);
        match (self.active, event) {
            (ToolId::ZoomWindow, PointerEvent::DragStart { origin }) => self.window = Some((origin, origin)),
            (ToolId::ZoomWindow, PointerEvent::Drag { pos, .. }) => {
                if let Some((_, to)) = &mut self.window {
                    *to = pos;
                }
            }
            (ToolId::ZoomWindow, PointerEvent::DragEnd { pos, .. }) => {
                if let Some((from, _)) = self.window.take() {
                    camera.zoom_window(from, pos, size);
                }
            }
            // SketchUp's Zoom with Shift held, as its own tool: dragging up narrows the view,
            // the way dragging up with the Zoom tool closes in on the drawing.
            (ToolId::FieldOfView, PointerEvent::Drag { delta, .. }) => camera.set_fov(camera.fov_y * FOV_FACTOR_PER_POINT.powf(delta.y)),
            // Clicked: stand there, level, facing the way the view already faces. Dragged:
            // stand where the drag started and look at where it ended, which is how you aim a
            // camera at the piece rather than at the room.
            (ToolId::PositionCamera, PointerEvent::Click { pos, .. }) => {
                if let Some(on) = aimed_at(pos) {
                    camera::stand_on(camera, on, self.eye_wanted, None);
                    self.stand_and_look_around();
                }
            }
            (ToolId::PositionCamera, PointerEvent::DragStart { origin }) => self.eye_from = aimed_at(origin),
            (ToolId::PositionCamera, PointerEvent::DragEnd { pos, .. }) => {
                if let (Some(on), Some(at)) = (self.eye_from.take(), aimed_at(pos)) {
                    camera::stand_on(camera, on, self.eye_wanted, Some(at));
                    self.stand_and_look_around();
                }
            }
            (ToolId::LookAround, PointerEvent::Drag { delta, .. }) => camera.look(delta),
            _ => {}
        }
    }

    /// SketchUp hands over to Look Around as soon as the camera has been placed, since what you
    /// do from a new spot is look about you; it also means the next drag doesn't move the eye
    /// you have just put down.
    fn stand_and_look_around(&mut self) {
        self.active = ToolId::LookAround;
        self.message = Some(t!("tools-camera-placed"));
    }

    /// The field of view to show in the Measurements box, from the window, which is where the
    /// camera lives.
    pub fn set_field_of_view_shown(&mut self, fov_y: f32) {
        self.fov_shown = fov_y;
    }

    /// A typed field of view, for the window to apply to its camera.
    pub fn take_field_of_view(&mut self) -> Option<f32> {
        self.fov_typed.take()
    }

    /// A typed eye height, likewise.
    pub fn take_camera_eye(&mut self) -> Option<f64> {
        self.eye_typed.take()
    }

    pub fn pointer(&mut self, event: PointerEvent, doc: &mut Document, camera: &mut OrbitCamera, size: Vec2) {
        if matches!(event, PointerEvent::Click { .. } | PointerEvent::DragStart { .. }) {
            self.message = None;
        }
        match self.active {
            // Walking is the viewport's (the mouse looks without clicking).
            ToolId::Walk => return,
            ToolId::Orbit | ToolId::Pan | ToolId::Zoom => {
                if let PointerEvent::Drag { delta, .. } = event {
                    match self.active {
                        ToolId::Orbit => camera.orbit(delta),
                        ToolId::Pan => camera.pan(delta, size),
                        _ => camera.zoom_at(-delta.y / ZOOM_DRAG_POINTS_PER_STEP, size * 0.5, size),
                    }
                }
                return;
            }
            ToolId::ZoomWindow | ToolId::FieldOfView | ToolId::PositionCamera | ToolId::LookAround => {
                self.camera_pointer(event, doc, camera, size);
                return;
            }
            _ => {}
        }

        // Picking a part's reference face or edge: the click goes to that.
        if let Some(part) = self.picking_reference
            && let PointerEvent::Click { pos, .. } = event
        {
            self.picking_reference = None;
            let said = pick_reference(doc, Screen::in_context(camera, size, doc.context_transform()), part, pos);
            self.message = Some(said.unwrap_or_else(|e| e));
            return;
        }
        if let PointerEvent::Click { pos, .. } | PointerEvent::DragStart { origin: pos } = event {
            self.open_group_to_draw_on(doc, camera, size, pos);
        }
        let screen = Screen::in_context(camera, size, doc.context_transform());
        if self.active == ToolId::Move
            && let Some(result) = self.grip_pointer(event, doc, screen)
        {
            if let Err(message) = result {
                self.message = Some(message);
            }
            return;
        }
        let result = match (self.active, event) {
            (ToolId::Select, PointerEvent::Click { pos, count, mods }) => {
                self.select.click(doc, screen, pos, count, mods);
                Ok(())
            }
            (ToolId::Select, PointerEvent::DragStart { origin }) => {
                self.select.drag_start(origin);
                Ok(())
            }
            (ToolId::Select, PointerEvent::Drag { pos, .. }) => {
                self.select.drag(pos);
                Ok(())
            }
            (ToolId::Select, PointerEvent::DragEnd { pos, mods }) => {
                self.select.drag_end(doc, screen, pos, mods);
                Ok(())
            }
            (ToolId::Line, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.line.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Line, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.line.click(doc, screen, pos)
            }
            (ToolId::Line, PointerEvent::DragStart { origin }) => {
                self.line.drag_start(doc, screen, origin);
                Ok(())
            }
            (ToolId::Line, PointerEvent::DragEnd { pos, .. }) => self.line.drag_end(doc, screen, pos),
            (ToolId::Eraser, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.eraser.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Eraser, PointerEvent::Click { pos, .. }) => self.eraser.click(doc, screen, pos),
            (ToolId::Eraser, PointerEvent::DragStart { origin }) => {
                self.eraser.drag_start(doc, screen, origin);
                Ok(())
            }
            (ToolId::Eraser, PointerEvent::DragEnd { pos, .. }) => {
                self.eraser.drag_end(doc, screen, pos);
                Ok(())
            }
            (ToolId::Scale, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.scale.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Scale, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.scale.click(doc, screen, pos)
            }
            (ToolId::Scale, PointerEvent::DragStart { origin }) => self.scale.drag_start(doc, screen, origin),
            (ToolId::Scale, PointerEvent::DragEnd { pos, .. }) => self.scale.drag_end(doc, screen, pos),
            (ToolId::Arc, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.arc.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Arc, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.arc.click(doc, screen, pos)
            }
            (ToolId::Circle, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.circle.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Circle, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.circle.click(doc, screen, pos)
            }
            (ToolId::CenterArc, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.center_arc.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::CenterArc, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.center_arc.click(doc, screen, pos)
            }
            (ToolId::RotatedRectangle, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.rotated_rectangle.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::RotatedRectangle, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.rotated_rectangle.click(doc, screen, pos)
            }
            (ToolId::Pie, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.pie.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Pie, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.pie.click(doc, screen, pos)
            }
            (ToolId::ThreePointArc, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.three_point_arc.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::ThreePointArc, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.three_point_arc.click(doc, screen, pos)
            }
            (ToolId::Polygon, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.polygon.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Polygon, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.polygon.click(doc, screen, pos)
            }
            (ToolId::Board, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.board.ensure_stock(doc);
                self.board.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Board, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.board.click(doc, screen, pos)
            }
            (ToolId::Offset, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.offset.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Offset, PointerEvent::Click { pos, count, .. }) => {
                self.typed.clear();
                self.offset.click(doc, screen, pos, count)
            }
            (ToolId::TapeMeasure, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.tape.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::TapeMeasure, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.tape.click(doc, screen, pos)
            }
            (ToolId::Rectangle, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.rectangle.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Rectangle, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.rectangle.click(doc, screen, pos)
            }
            (ToolId::Rectangle, PointerEvent::DragStart { origin }) => {
                self.rectangle.drag_start(doc, screen, origin);
                Ok(())
            }
            (ToolId::Rectangle, PointerEvent::DragEnd { pos, .. }) => self.rectangle.drag_end(doc, screen, pos),
            (ToolId::PushPull, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.push_pull.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::PushPull, PointerEvent::Click { pos, count, .. }) => {
                self.typed.clear();
                self.push_pull.click(doc, screen, pos, count)
            }
            (ToolId::PushPull, PointerEvent::DragStart { origin }) => self.push_pull.drag_start(doc, screen, origin),
            (ToolId::PushPull, PointerEvent::DragEnd { pos, .. }) => self.push_pull.drag_end(doc, screen, pos),
            (ToolId::Move, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.move_tool.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Move, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.move_tool.click(doc, screen, pos)
            }
            (ToolId::Move, PointerEvent::DragStart { origin }) => self.move_tool.drag_start(doc, screen, origin),
            (ToolId::Move, PointerEvent::DragEnd { pos, .. }) => self.move_tool.drag_end(doc, screen, pos),
            (ToolId::Rotate, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.rotate.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Rotate, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.rotate.click(doc, screen, pos)
            }
            (ToolId::Rotate, PointerEvent::DragStart { origin }) => self.rotate.drag_start(doc, screen, origin),
            (ToolId::Rotate, PointerEvent::DragEnd { pos, .. }) => self.rotate.drag_end(doc, screen, pos),
            (ToolId::Protractor, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.protractor.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Protractor, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.protractor.click(doc, screen, pos)
            }
            (ToolId::Protractor, PointerEvent::DragStart { origin }) => self.protractor.drag_start(doc, screen, origin),
            (ToolId::Protractor, PointerEvent::DragEnd { pos, .. }) => self.protractor.drag_end(doc, screen, pos),
            (ToolId::Dimension, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.dimension.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Dimension, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.dimension.click(doc, screen, pos)
            }
            (ToolId::Text, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.text.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Text, PointerEvent::Click { pos, .. }) => {
                self.typed.clear();
                self.text.click(doc, screen, pos)
            }
            (ToolId::Axes, PointerEvent::Move(pos) | PointerEvent::Drag { pos, .. }) => {
                self.axes.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::Axes, PointerEvent::Click { pos, count, .. }) => {
                self.typed.clear();
                self.axes.click(doc, screen, pos, count)
            }
            (ToolId::PaintBucket, PointerEvent::Move(pos)) => {
                self.paint.hover(doc, screen, pos);
                Ok(())
            }
            (ToolId::PaintBucket, PointerEvent::Click { pos, mods, .. }) => self.paint.click(doc, screen, pos, mods, &mut self.active_material),
            _ => Ok(()),
        };
        if let Err(message) = result {
            self.message = Some(message);
        }
        // The drawing this click finished (or never started) left its geometry in the group, so
        // the group is open for good now and Esc has nothing of its own to take back.
        if !self.drawing_in_progress() {
            self.opened_to_draw = 0;
        }
    }

    /// Starting a drawing tool, Push/Pull or Offset on a face of a closed group or component
    /// opens it (as a
    /// double-click would), so what's drawn becomes part of that board: a circle on a board's
    /// top then pushes through as a hole. SketchUp instead draws loose geometry on top of the
    /// group, which surprises people; the faded surroundings show the group is open.
    fn open_group_to_draw_on(&mut self, doc: &mut Document, camera: &OrbitCamera, size: Vec2, cursor: Vec2) {
        // Offset works on a selected face where one is selected.
        let offsetting_selection =
            self.active == ToolId::Offset && doc.selection().len() == 1 && doc.selection().iter().all(|e| matches!(e, woodsketch_doc::Entity::Face(_)));
        let drawing = matches!(
            self.active,
            ToolId::Line
                | ToolId::Rectangle
                | ToolId::Circle
                | ToolId::Polygon
                | ToolId::Arc
                | ToolId::CenterArc
                | ToolId::ThreePointArc
                | ToolId::Pie
                | ToolId::RotatedRectangle
                | ToolId::PushPull
                | ToolId::Offset
        ) && !offsetting_selection;
        if !drawing || self.drawing_in_progress() {
            return;
        }
        // Nested groups open one level at a time, down to the face's own group. Esc undoes the
        // whole open, so count how far it went.
        let mut opened = 0;
        for _ in 0..16 {
            let screen = Screen::in_context(camera, size, doc.context_transform());
            let view = doc.view();
            let Some((face, _)) = pick::hit_face(view.model(), &screen.ray(cursor)) else { break };
            let woodsketch_doc::Owner::Instance(instance) = view.owner(woodsketch_doc::Entity::Face(face)) else { break };
            let name = doc.instance_name(instance).unwrap_or("the group").to_owned();
            if !doc.enter(instance) {
                break;
            }
            opened += 1;
            self.message = Some(t!("tools-opened-group", "name" => name.as_str()));
        }
        self.opened_to_draw = opened;
    }

    /// Whether a gesture that [`Self::open_group_to_draw_on`] opens a group for is part way
    /// through.
    fn drawing_in_progress(&self) -> bool {
        self.line.is_busy()
            || self.rectangle.is_busy()
            || self.circle.is_busy()
            || self.polygon.is_busy()
            || self.arc.is_busy()
            || self.center_arc.is_busy()
            || self.three_point_arc.is_busy()
            || self.pie.is_busy()
            || self.rotated_rectangle.is_busy()
            || self.push_pull.is_busy()
            || self.offset.is_busy()
    }

    /// Hand the drawing in progress over to the container outside the group being closed, and
    /// say whether it went. The one list of the tools this works for: a drawing is anchors and a
    /// plane, which [`Carry`] can say again out here, while Push/Pull and Offset hold a face of
    /// the group itself, which has no name outside it -- those answer `false` and the caller
    /// cancels them instead.
    fn carry_drawing(&mut self, carry: &Carry) -> bool {
        match self.active {
            ToolId::Line => self.line.migrate_context(carry),
            ToolId::Rectangle => self.rectangle.migrate_context(carry),
            ToolId::Circle => self.circle.migrate_context(carry),
            ToolId::Polygon => self.polygon.migrate_context(carry),
            ToolId::RotatedRectangle => self.rotated_rectangle.migrate_context(carry),
            ToolId::Arc => self.arc.migrate_context(carry),
            ToolId::CenterArc => self.center_arc.migrate_context(carry),
            ToolId::ThreePointArc => self.three_point_arc.migrate_context(carry),
            ToolId::Pie => self.pie.migrate_context(carry),
            _ => return false,
        }
        true
    }

    /// Whether Shift is held: drawing tools lock the direction showing while it is.
    pub fn set_shift(&mut self, shift: bool) {
        self.line.set_shift(shift);
        self.rectangle.set_shift(shift);
        self.move_tool.set_shift(shift);
        self.tape.set_shift(shift);
        self.board.set_shift(shift);
        self.scale.set_shift(shift);
    }

    /// A tap of Ctrl on its own: toggles copying in Move.
    pub fn ctrl_tap(&mut self) {
        match self.active {
            ToolId::Move if self.rotate.is_busy() => self.rotate.toggle_copy(),
            ToolId::Move => self.move_tool.toggle_copy(),
            ToolId::Rotate => self.rotate.toggle_copy(),
            ToolId::TapeMeasure => self.tape.cycle_mode(),
            ToolId::Board => self.board.toggle_on_edge(),
            ToolId::Scale => self.scale.toggle_center(),
            ToolId::PushPull => self.push_pull.toggle_copy(),
            ToolId::Polygon => self.polygon.toggle_circumscribed(),
            _ => {}
        }
    }

    /// Arrow keys lock drawing and moving to an axis (pressing again unlocks).
    pub fn lock_axis(&mut self, axis: Axis) {
        match self.active {
            ToolId::Line => self.line.lock_axis(axis),
            ToolId::TapeMeasure => self.tape.lock_axis(axis),
            ToolId::Board => self.board.lock_axis(axis),
            ToolId::Move => self.move_tool.lock_axis(axis),
            ToolId::Rotate => self.rotate.lock_axis(axis),
            ToolId::Circle => self.circle.lock_axis(axis),
            ToolId::Polygon => self.polygon.lock_axis(axis),
            ToolId::CenterArc => self.center_arc.lock_axis(axis),
            ToolId::Pie => self.pie.lock_axis(axis),
            ToolId::Protractor => self.protractor.lock_axis(axis),
            _ => {}
        }
    }

    /// Whether the user is typing into the Measurements box. While typing, letters go to the
    /// box instead of switching tools (so `38mm` doesn't activate Move).
    pub fn is_typing(&self) -> bool {
        !self.typed.is_empty()
    }

    /// Show `message` in the status bar until the next action.
    pub fn set_message(&mut self, message: String) {
        self.message = Some(message);
    }

    /// Walking: the eye's height now, shown in the Measurements box.
    pub fn set_walk_eye(&mut self, height: f64) {
        self.walk_eye = height;
    }

    /// Walking: an eye height typed in the Measurements box, for the viewport to go to.
    pub fn take_walk_eye(&mut self) -> Option<f64> {
        self.walk_eye_typed.take()
    }

    /// A text note the Select tool just double-clicked, whose words the UI should open for editing.
    pub fn take_edit_note(&mut self) -> Option<woodsketch_doc::GuideId> {
        self.select.edit_note.take()
    }

    /// Whether letters (and spaces) typed now are a text note's words rather than shortcuts:
    /// right after the Text tool places one.
    pub fn takes_text(&self, doc: &Document) -> bool {
        self.active == ToolId::Text && self.text.takes_words(doc)
    }

    /// Whether `c` starts a Measurements entry rather than a tool shortcut.
    pub fn starts_value(c: char) -> bool {
        // `[x,y,z]` and `<x,y,z>` start typed points and vectors too.
        c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | ',' | ';' | '\'' | '"' | '/' | '[' | '<')
    }

    pub fn type_char(&mut self, c: char) {
        self.message = None;
        self.typed.push(c);
    }

    pub fn backspace(&mut self) {
        self.typed.pop();
    }

    /// Submit the Measurements box.
    pub fn enter(&mut self, doc: &mut Document) {
        let typed = std::mem::take(&mut self.typed);
        if typed.trim().is_empty() {
            return;
        }
        let result = match self.active {
            ToolId::Line => self.line.enter(doc, &typed),
            ToolId::TapeMeasure => self.tape.enter(doc, &typed),
            ToolId::Offset => self.offset.enter(doc, &typed),
            ToolId::Arc => self.arc.enter(doc, &typed),
            ToolId::Circle => self.circle.enter(doc, &typed),
            ToolId::Polygon => self.polygon.enter(doc, &typed),
            ToolId::CenterArc => self.center_arc.enter(doc, &typed),
            ToolId::ThreePointArc => self.three_point_arc.enter(doc, &typed),
            ToolId::Pie => self.pie.enter(doc, &typed),
            ToolId::RotatedRectangle => self.rotated_rectangle.enter(doc, &typed),
            ToolId::Board => self.board.enter(doc, &typed),
            ToolId::Scale => self.scale.enter(doc, &typed),
            ToolId::Rectangle => self.rectangle.enter(doc, &typed),
            ToolId::PushPull => self.push_pull.enter(doc, &typed),
            ToolId::Move if self.grip_active() => self.rotate.enter(doc, &typed),
            ToolId::Move => self.move_tool.enter(doc, &typed),
            ToolId::Rotate => self.rotate.enter(doc, &typed),
            ToolId::Protractor => self.protractor.enter(doc, &typed),
            ToolId::Dimension => self.dimension.enter(doc, &typed),
            ToolId::Walk => units::parse_length(&typed).map_err(|e| e.to_string()).map(|h| self.walk_eye_typed = Some(h)),
            ToolId::FieldOfView => camera::parse_fov(&typed).map(|fov| self.fov_typed = Some(fov)),
            ToolId::PositionCamera | ToolId::LookAround => units::parse_length(&typed).map_err(|e| e.to_string()).map(|h| {
                self.eye_typed = Some(h);
                self.eye_wanted = h;
            }),
            ToolId::Text => self.text.enter(doc, &typed),
            _ => Err(t!("tool-takes-no-typed-values", "tool" => self.active.name())),
        };
        if let Err(message) = result {
            self.message = Some(message);
        }
    }

    /// Esc: clear typing, else cancel the operation in progress, else drop the selection, else
    /// close the group being edited.
    pub fn escape(&mut self, doc: &mut Document) {
        if self.picking_reference.take().is_some() {
            return;
        }
        let busy = self.select.is_busy()
            || self.line.is_busy()
            || self.tape.is_busy()
            || self.offset.is_busy()
            || self.arc.is_busy()
            || self.circle.is_busy()
            || self.polygon.is_busy()
            || self.center_arc.is_busy()
            || self.three_point_arc.is_busy()
            || self.pie.is_busy()
            || self.rotated_rectangle.is_busy()
            || self.board.is_busy()
            || self.scale.is_busy()
            || self.eraser.is_busy()
            || self.rectangle.is_busy()
            || self.push_pull.is_busy()
            || self.move_tool.is_busy()
            || self.rotate.is_busy()
            || self.protractor.is_busy()
            || self.dimension.is_busy()
            || self.text.is_busy()
            || self.axes.is_busy();
        if self.is_typing() {
            self.typed.clear();
        } else if busy {
            if self.move_tool.is_pasting() {
                // Esc while carrying a paste takes it out again.
                doc.undo();
            }
            // Esc takes back what the app did on its own, not what you did:
            // `open_group_to_draw_on` entered the face's group for this gesture, so Esc steps
            // back out of it and says the drawing's anchors again out there. Where the drawing
            // can't be carried -- Push/Pull and Offset hold a face of the group, or the group's
            // own transform is uneven (see [`Carry::out_of`]) -- it cancels and still closes the
            // group, so one press is still one press and you're back where you were.
            let opened = self.opened_to_draw;
            if opened > 0 {
                let inside = doc.context_transform();
                for _ in 0..opened {
                    if !doc.exit() {
                        break;
                    }
                }
                doc.selection_mut().clear();
                let hop = doc.context_transform().inverse() * inside;
                let carried = Carry::out_of(hop).is_some_and(|carry| self.carry_drawing(&carry));
                if !carried {
                    self.cancel();
                }
            } else {
                self.cancel();
            }
            self.opened_to_draw = 0;
        } else if self.active == ToolId::Select && !doc.selection().is_empty() {
            doc.selection_mut().clear();
        } else if doc.exit() {
            self.cancel();
        }
    }

    /// Whether Push/Pull makes each new board (a solid pulled from a free-standing face) a group.
    pub fn auto_group(&self) -> bool {
        self.push_pull.auto_group
    }

    pub fn set_auto_group(&mut self, on: bool) {
        self.push_pull.auto_group = on;
    }

    /// Make the selection a group or component (Ctrl+G / G).
    pub fn make_group(&mut self, doc: &mut Document, kind: woodsketch_doc::DefinitionKind) {
        self.cancel();
        let noun = match kind {
            woodsketch_doc::DefinitionKind::Group => t!("tools-noun-group"),
            woodsketch_doc::DefinitionKind::Component => t!("tools-noun-component"),
        };
        if doc.group_selection(kind).is_none() {
            self.message = Some(t!("tools-select-to-group", "noun" => noun));
        }
    }

    /// Erase every guide in the group being edited (SketchUp's Edit > Delete Guides).
    pub fn delete_guides(&mut self, doc: &mut Document) {
        self.cancel();
        if doc.model().guides().next().is_none() {
            self.message = Some(t!("tools-no-guides"));
            return;
        }
        doc.edit(|m| m.delete_guides());
    }

    /// Mirror the selection along one of the axes (SketchUp's Edit > Flip Along): `axis` 0 red,
    /// 1 green, 2 blue. A single group or component flips along its own axes.
    pub fn flip(&mut self, doc: &mut Document, axis: usize) {
        self.cancel();
        match doc.flip_selection(axis) {
            Ok(true) => {}
            Ok(false) => self.message = Some(t!("tools-select-to-flip")),
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    /// Select everything in the container being edited carrying one of `tags` (`None` in the list
    /// is Untagged): SketchUp's Select All with Same Tag, and Select All Tagged in its Tags panel.
    /// `name` is what to call them in the status bar -- a tag's path, a folder's, or Untagged.
    /// A refused move, in the language the app is speaking. `MoveError`'s own `Display` is
    /// English, for `doc`'s tests and the CLI; this is what the window says, and it is one place
    /// so the three tools that can refuse a move can't word it three ways.
    pub fn refusal(error: woodsketch_doc::MoveError) -> String {
        match error {
            woodsketch_doc::MoveError::WouldBendFace => t!("move-would-bend-face"),
            woodsketch_doc::MoveError::WouldCollapse => t!("move-would-collapse"),
            woodsketch_doc::MoveError::Locked => t!("tools-move-locked"),
        }
    }

    /// A refused push/pull, in the language the app is speaking, for the same reason as
    /// [`Tools::refusal`]: `PushPullError`'s own `Display` is English, for `doc`'s tests and the
    /// CLI. "Past the opposite side" also says what to do instead, because the usual cause is
    /// aiming at a point below the foot of the piece, where what was wanted was to move it.
    pub fn push_pull_refusal(error: woodsketch_doc::PushPullError) -> String {
        match error {
            woodsketch_doc::PushPullError::ZeroDistance => t!("pushpull-zero-distance"),
            woodsketch_doc::PushPullError::MissingFace => t!("pushpull-missing-face"),
            woodsketch_doc::PushPullError::ThroughGeometry => t!("pushpull-through-geometry"),
        }
    }

    /// Model Info > Purge Unused: everything nothing uses, taken out as one undo step.
    pub fn purge_unused(&mut self, doc: &mut Document) -> woodsketch_doc::Purged {
        self.cancel();
        let purged = doc.purge_unused();
        self.message = Some(if purged.is_empty() { t!("tools-purged-nothing") } else { t!("tools-purged", "count" => purged.total()) });
        purged
    }

    /// Edit > Lock: the selection stays where it is until unlocked. It can still be seen and
    /// snapped to, which is what it is for.
    pub fn lock_selection(&mut self, doc: &mut Document) {
        self.cancel();
        let locked = doc.lock_selection();
        self.message = Some(if locked == 0 { t!("tools-lock-nothing") } else { t!("tools-locked", "count" => locked) });
    }

    /// Edit > Unlock.
    pub fn unlock_selection(&mut self, doc: &mut Document) {
        self.cancel();
        let unlocked = doc.unlock_selection();
        self.message = Some(if unlocked == 0 { t!("tools-lock-nothing") } else { t!("tools-unlocked", "count" => unlocked) });
    }

    /// Edit > Hide: put the selected groups out of the way, and out of the cut list, the export
    /// and the build sheets with them.
    pub fn hide_selection(&mut self, doc: &mut Document) {
        self.cancel();
        let hidden = doc.hide_selection();
        self.message = Some(if hidden == 0 {
            t!("tools-hide-nothing")
        } else if doc.hidden_objects_shown() {
            t!("tools-hidden", "count" => hidden)
        } else {
            // Worth saying once: with Hidden Objects off there is nothing on screen to click, so
            // somebody who hides the wrong thing needs to be told where it went.
            t!("tools-hidden-and-where-to-find-it", "count" => hidden)
        });
    }

    /// Edit > Unhide > Selected, reachable only with View > Hidden Objects on.
    pub fn unhide_selection(&mut self, doc: &mut Document) {
        self.cancel();
        let shown = doc.unhide_selection();
        self.message = Some(if shown == 0 { t!("tools-unhide-nothing") } else { t!("tools-unhidden", "count" => shown) });
    }

    /// Edit > Unhide > All, which in SketchUp reaches only the container being edited, and here
    /// too -- so it says when it has left something hidden inside a group rather than implying
    /// that "all" meant all.
    pub fn unhide_all(&mut self, doc: &mut Document) {
        self.cancel();
        let shown = doc.unhide_all();
        self.message = Some(if shown == 0 { t!("tools-unhide-nothing") } else { t!("tools-unhidden", "count" => shown) });
    }

    /// Edit > Invert Selection (SketchUp's, Ctrl+Shift+I).
    pub fn invert_selection(&mut self, doc: &mut Document) {
        self.cancel();
        doc.invert_selection();
        let held = doc.selection().len();
        self.message = Some(if held == 0 { t!("tools-inverted-nothing") } else { t!("tools-inverted", "count" => held) });
    }

    /// SketchUp's Select submenu: each grows the selection, and says so, because a menu item
    /// that adds nothing visible would otherwise read as broken.
    pub fn select_bounding_edges(&mut self, doc: &mut Document) {
        self.cancel();
        let added = doc.select_bounding_edges();
        self.said_grown(added);
    }

    pub fn select_connected_faces(&mut self, doc: &mut Document) {
        self.cancel();
        let added = doc.select_connected_faces();
        self.said_grown(added);
    }

    pub fn select_connected(&mut self, doc: &mut Document) {
        self.cancel();
        let added = doc.select_connected();
        self.said_grown(added);
    }

    fn said_grown(&mut self, added: usize) {
        self.message = Some(if added == 0 { t!("tools-select-grew-nothing") } else { t!("tools-select-grew", "count" => added) });
    }

    pub fn select_tagged(&mut self, doc: &mut Document, tags: &[Option<woodsketch_doc::TagId>], name: &str, adding: bool) {
        self.cancel();
        // A hidden tag has nothing to take, and "nothing has that tag" would be the wrong reason.
        if !tags.is_empty() && tags.iter().all(|t| matches!(t, Some(id) if !doc.scene().tag_shown(*id))) {
            self.message = Some(t!("tools-tagged-hidden", "tag" => name.to_owned()));
            return;
        }
        let found = doc.select_tagged(tags, adding);
        let total = doc.selection().len();
        self.message = Some(match (found, doc.tagged_elsewhere(tags)) {
            (0, false) => t!("tools-tagged-none", "tag" => name.to_owned()),
            (0, true) => t!("tools-tagged-only-elsewhere", "tag" => name.to_owned()),
            // Adding says the running total as well, since the point of it is the gathering.
            (count, false) if adding => t!("tools-tagged-added", "count" => count, "tag" => name.to_owned(), "total" => total),
            (count, true) if adding => t!("tools-tagged-added-and-more", "count" => count, "tag" => name.to_owned(), "total" => total),
            (count, false) => t!("tools-tagged-selected", "count" => count, "tag" => name.to_owned()),
            (count, true) => t!("tools-tagged-selected-and-more", "count" => count, "tag" => name.to_owned()),
        });
    }

    /// SketchUp's Select > All with same Material, and the Select on a row of the Materials
    /// panel. `select_tagged`'s twin, down to Shift gathering instead of replacing, because
    /// "select all the walnut" is the same question as "select all the rafters".
    pub fn select_painted(&mut self, doc: &mut Document, material: woodsketch_doc::MaterialId, adding: bool) {
        self.cancel();
        let name = doc.scene().material(material).map(|m| m.name.clone()).unwrap_or_default();
        let found = doc.select_painted(material, adding);
        let total = doc.selection().len();
        self.message = Some(match (found, doc.painted_elsewhere(material)) {
            (0, false) => t!("tools-painted-none", "material" => name),
            (0, true) => t!("tools-painted-only-elsewhere", "material" => name),
            (count, false) if adding => t!("tools-painted-added", "count" => count, "material" => name, "total" => total),
            (count, true) if adding => t!("tools-painted-added-and-more", "count" => count, "material" => name, "total" => total),
            (count, false) => t!("tools-painted-selected", "count" => count, "material" => name),
            (count, true) => t!("tools-painted-selected-and-more", "count" => count, "material" => name),
        });
    }

    /// Explode the selected groups and components back into loose geometry.
    pub fn explode(&mut self, doc: &mut Document) {
        self.cancel();
        if !doc.explode_selection() {
            self.message = Some(t!("tools-select-to-explode"));
        }
    }

    pub fn status(&self) -> String {
        if self.picking_reference.is_some() && self.message.is_none() {
            return t!("status-pick-reference");
        }
        if let Some(message) = &self.message {
            return message.clone();
        }
        match self.active {
            ToolId::Select => t!("status-select"),
            ToolId::Line => self.line.status(),
            ToolId::TapeMeasure => self.tape.status(),
            ToolId::Offset => self.offset.status(),
            ToolId::Arc => self.arc.status(),
            ToolId::Circle => self.circle.status(),
            ToolId::Polygon => self.polygon.status(),
            ToolId::CenterArc => self.center_arc.status(),
            ToolId::ThreePointArc => self.three_point_arc.status(),
            ToolId::Pie => self.pie.status(),
            ToolId::RotatedRectangle => self.rotated_rectangle.status(),
            ToolId::Board => self.board.status(),
            ToolId::Scale => self.scale.status(),
            ToolId::Eraser => self.eraser.status(),
            ToolId::Rectangle => self.rectangle.status(),
            ToolId::PushPull => self.push_pull.status(),
            ToolId::Move if self.rotate.is_busy() => self.rotate.status(),
            ToolId::Move => self.move_tool.status(),
            ToolId::Rotate => self.rotate.status(),
            ToolId::Protractor => self.protractor.status(),
            ToolId::Dimension => self.dimension.status(),
            ToolId::Text => self.text.status(),
            ToolId::Axes => self.axes.status(),
            ToolId::PaintBucket => self.paint.status(),
            ToolId::Orbit => t!("status-orbit"),
            ToolId::Pan => t!("status-pan"),
            ToolId::Zoom => t!("status-zoom"),
            ToolId::ZoomWindow => t!("status-zoom-window"),
            ToolId::FieldOfView => t!("status-field-of-view"),
            ToolId::PositionCamera => t!("status-position-camera"),
            ToolId::LookAround => t!("status-look-around"),
            ToolId::Walk => t!("status-walk"),
        }
    }

    pub fn measurement_label(&self) -> String {
        match self.active {
            ToolId::Rectangle => t!("measure-dimensions"),
            ToolId::Move if self.grip_active() => t!("measure-angle"),
            ToolId::Line | ToolId::TapeMeasure => t!("measure-length"),
            ToolId::Arc => self.arc.measurement_label(),
            ToolId::Circle => t!("measure-radius"),
            ToolId::Polygon => t!("measure-radius"),
            ToolId::CenterArc => self.center_arc.measurement_label(),
            ToolId::Pie => self.pie.measurement_label(),
            ToolId::RotatedRectangle => t!("measure-length"),
            ToolId::Board => self.board.measurement_label(),
            ToolId::Scale => t!("measure-scale"),
            ToolId::PushPull | ToolId::Move | ToolId::Offset => t!("measure-distance"),
            ToolId::Rotate => t!("measure-angle"),
            ToolId::Protractor => t!("measure-angle"),
            ToolId::Dimension => t!("measure-length"),
            ToolId::Text => t!("measure-text"),
            ToolId::Walk | ToolId::PositionCamera | ToolId::LookAround => t!("measure-eye-height"),
            ToolId::FieldOfView => t!("measure-field-of-view"),
            _ => t!("measure-measurements"),
        }
    }

    /// The Measurements box contents: what's being typed, else the active tool's live value.
    pub fn measurement(&self) -> String {
        self.measured().to_string()
    }

    /// What the Measurements box is showing, and what shape it is: see [`Measurement`]. What is
    /// being typed is `Other`, whatever it will turn out to mean, because it is somebody's
    /// keystrokes so far and not yet a length.
    pub fn measured(&self) -> Measurement {
        if self.is_typing() {
            return Measurement::Other(self.typed.clone());
        }
        match self.active {
            ToolId::Line => self.line.measured(),
            ToolId::TapeMeasure => self.tape.measured(),
            ToolId::Offset => self.offset.measured(),
            ToolId::Arc => self.arc.measured(),
            ToolId::Circle => self.circle.measured(),
            ToolId::Polygon => self.polygon.measured(),
            ToolId::CenterArc => self.center_arc.measured(),
            ToolId::Pie => self.pie.measured(),
            ToolId::RotatedRectangle => self.rotated_rectangle.measured(),
            ToolId::Board => self.board.measured(),
            ToolId::Scale => self.scale.measured(),
            ToolId::Rectangle => self.rectangle.measured(),
            ToolId::PushPull => self.push_pull.measured(),
            ToolId::Move if self.grip_active() => self.rotate.measured(),
            ToolId::Move => self.move_tool.measured(),
            ToolId::Rotate => self.rotate.measured(),
            ToolId::Protractor => self.protractor.measured(),
            ToolId::Dimension => self.dimension.measured(),
            ToolId::Walk => Measurement::Length(self.walk_eye),
            ToolId::FieldOfView => Measurement::Other(camera::format_fov(self.fov_shown)),
            ToolId::PositionCamera | ToolId::LookAround => Measurement::Length(self.eye_wanted),
            _ => Measurement::Nothing,
        }
    }

    /// What to draw over the viewport, in world coordinates.
    pub fn overlay(&self, doc: &Document) -> Overlay {
        let mut overlay = Overlay::default();
        // One part selected: show which way its grain runs.
        let selected: Vec<woodsketch_doc::Entity> = doc.selection().iter().collect();
        if let [woodsketch_doc::Entity::Instance(part)] = selected[..] {
            overlay.grain = doc.grain_line(part);
            let marks = doc.reference_marks(part);
            (overlay.reference_face, overlay.reference_edge, overlay.reference_symbols) = (marks.face, marks.edge, marks.symbols);
        }
        if let Some((lo, hi)) = doc.editing_box() {
            // Just outside the geometry, so the box doesn't hide behind the group's own edges.
            let margin = DVec3::splat(((hi - lo).length() * 0.02).max(0.125));
            overlay.dashed = box_edges(lo - margin, hi + margin);
        }
        match self.active {
            ToolId::Select => self.select.overlay(&mut overlay),
            ToolId::Line => self.line.overlay(&mut overlay),
            ToolId::TapeMeasure => self.tape.overlay(&mut overlay),
            ToolId::Offset => self.offset.overlay(doc, &mut overlay),
            ToolId::Arc => self.arc.overlay(&mut overlay),
            ToolId::Circle => self.circle.overlay(&mut overlay),
            ToolId::Polygon => self.polygon.overlay(&mut overlay),
            ToolId::CenterArc => self.center_arc.overlay(&mut overlay),
            ToolId::ThreePointArc => self.three_point_arc.overlay(&mut overlay),
            ToolId::Pie => self.pie.overlay(&mut overlay),
            ToolId::RotatedRectangle => self.rotated_rectangle.overlay(&mut overlay),
            ToolId::Board => self.board.overlay(&mut overlay),
            ToolId::Scale => self.scale.overlay(&mut overlay),
            ToolId::Eraser => self.eraser.overlay(doc, &mut overlay),
            ToolId::Rectangle => self.rectangle.overlay(&mut overlay),
            ToolId::PushPull => self.push_pull.overlay(doc.view().model(), &mut overlay),
            ToolId::Move if self.rotate.is_busy() => self.rotate.overlay(doc, &mut overlay),
            ToolId::Move => self.move_tool.overlay(doc, &mut overlay),
            ToolId::Rotate => self.rotate.overlay(doc, &mut overlay),
            ToolId::Protractor => self.protractor.overlay(doc, &mut overlay),
            ToolId::Dimension => self.dimension.overlay(&mut overlay),
            ToolId::Text => self.text.overlay(&mut overlay),
            ToolId::Axes => self.axes.overlay(doc, &mut overlay),
            ToolId::PaintBucket => self.paint.overlay(doc, &mut overlay),
            // The box being dragged, drawn solid: there is nothing to select, so nothing is
            // crossed into.
            ToolId::ZoomWindow => {
                if let Some((start, end)) = self.window {
                    overlay.window = Some(SelectionWindow { start, end, crossing: false });
                }
            }
            _ => {}
        }
        overlay.into_world(&doc.context_transform())
    }
}

/// The 12 edges of the axis-aligned box from `lo` to `hi`.
fn box_edges(lo: DVec3, hi: DVec3) -> Vec<[DVec3; 2]> {
    let corner = |i: usize| DVec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
    let pairs = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
    pairs.iter().map(|&(a, b)| [corner(a), corner(b)]).collect()
}
/// Copy and paste (Edit menu, Ctrl+C / Ctrl+X / Ctrl+V).
impl Tools {
    /// Copy the selection.
    pub fn copy(&mut self, doc: &Document) {
        match doc.copy_selection() {
            Some(clip) => self.clip = Some(clip),
            None => self.message = Some(t!("tools-select-to-copy")),
        }
    }

    /// Copy the selection, then delete it.
    pub fn cut(&mut self, doc: &mut Document) {
        self.cancel();
        self.copy(doc);
        if self.clip.is_some() && self.message.is_none() {
            doc.erase_selection();
        }
    }

    pub fn can_paste(&self) -> bool {
        self.clip.is_some()
    }

    /// Paste, carried by the corner of its box with the Move tool until a click puts it down
    /// (as in SketchUp).
    pub fn paste(&mut self, doc: &mut Document) {
        let Some(clip) = self.clip.clone() else {
            self.message = Some(t!("tools-nothing-to-paste"));
            return;
        };
        self.cancel();
        let pasted = doc.paste(&clip, DVec3::ZERO);
        self.active = ToolId::Move;
        self.move_tool.carry(doc, pasted, clip.bounds().0);
    }

    /// Build a template and carry it with Move until a click puts it down, as a paste is carried.
    /// It used to land a foot to the right of everything, which meant going to look for it; now it
    /// goes where you click. Esc while carrying undoes the build, since it is one step.
    pub fn place_template(
        &mut self,
        doc: &mut Document,
        template: &woodsketch_doc::template::Template,
        wood: Option<woodsketch_doc::MaterialId>,
    ) -> Result<(), String> {
        self.cancel();
        let group = doc.build_template(template, wood)?;
        // Built with its corner at the origin of whatever is being edited; Move carries it by a
        // world point, which inside a group is not the world origin.
        let base = doc.context_transform().transform_point3(DVec3::ZERO);
        self.active = ToolId::Move;
        self.move_tool.carry(doc, vec![woodsketch_doc::Entity::Instance(group)], base);
        Ok(())
    }

    /// Tools > 3D Text: build the letters and carry them, exactly as a template is carried.
    /// The font is the window's -- `tools` has no idea what a font is, and `doc` only reads the
    /// bytes it is handed.
    pub fn place_text_3d(&mut self, doc: &mut Document, font: &[u8], text: &str, style: &woodsketch_doc::text3d::Style) -> Result<(), String> {
        self.cancel();
        let group = doc.add_text_3d(font, text, style)?;
        let base = doc.context_transform().transform_point3(DVec3::ZERO);
        self.active = ToolId::Move;
        self.move_tool.carry(doc, vec![woodsketch_doc::Entity::Instance(group)], base);
        Ok(())
    }

    /// File > Import Reference Image: hand the picture to the Rectangle tool, which places it
    /// by its two corners the way SketchUp does, so a plan whose size is known arrives at that
    /// size rather than at a made-up one to be scaled afterwards.
    ///
    /// `called` names the group (the file's own name, from the window). Nothing is put in the
    /// drawing here: a file that isn't a picture is refused now, and an import nobody finishes
    /// leaves no undo step behind.
    pub fn place_reference_image(&mut self, bytes: Vec<u8>, called: &str) -> Result<(), String> {
        self.cancel();
        self.rectangle.place_image(bytes, called)?;
        self.active = ToolId::Rectangle;
        Ok(())
    }

    /// Tools > Reset Axes (SketchUp's right-click Reset on the axes): back to the world's own.
    pub fn reset_axes(&mut self, doc: &mut Document) {
        self.axes.reset(doc);
    }

    /// Paste where it was copied from.
    pub fn paste_in_place(&mut self, doc: &mut Document) {
        let Some(clip) = self.clip.clone() else {
            self.message = Some(t!("tools-nothing-to-paste"));
            return;
        };
        self.cancel();
        doc.paste(&clip, DVec3::ZERO);
    }

    /// A copy of the selection right beside it (to the right, 2" apart), selected. Doesn't
    /// touch what Copy holds.
    pub fn duplicate(&mut self, doc: &mut Document) {
        self.cancel();
        let Some(clip) = doc.copy_selection() else {
            self.message = Some(t!("tool-nothing-to-duplicate"));
            return;
        };
        let (lo, hi) = clip.bounds();
        doc.paste(&clip, DVec3::new(hi.x - lo.x + 2.0, 0.0, 0.0));
    }
}

/// Right-click: SketchUp's context menu acts on the selection, so what's under the pointer is
/// selected first unless it already is.
impl Tools {
    /// Select what's under `cursor` (resolved to the group it's in) unless it's already selected.
    /// Returns whether anything is selected.
    pub fn select_under(&mut self, doc: &mut Document, camera: &OrbitCamera, size: Vec2, cursor: Vec2) -> bool {
        let screen = pick::Screen::in_context(camera, size, doc.context_transform());
        if let Some(entity) = pick_resolved(doc, screen, cursor)
            && !doc.selection().contains(entity)
        {
            self.cancel();
            let selection = doc.selection_mut();
            selection.clear();
            selection.extend([entity]);
        }
        !doc.selection().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_unique_and_round_trip() {
        for tool in ToolId::ALL.into_iter().filter(|t| t.shortcut() != '\0') {
            assert_eq!(ToolId::from_shortcut(tool.shortcut()), Some(tool));
        }
        assert_eq!(ToolId::from_shortcut('\0'), None, "no key, no tool");
        assert_eq!(ToolId::from_shortcut(' '), Some(ToolId::Select));
        assert_eq!(ToolId::from_shortcut('R'), None);
    }

    #[test]
    fn shortcut_letters_never_start_values() {
        assert!(ToolId::ALL.iter().all(|t| !Tools::starts_value(t.shortcut())));
    }

    #[test]
    fn a_new_template_is_carried_by_move_until_a_click_puts_it_down() {
        use woodsketch_doc::template::{Cabinet, Template};
        let mut tools = Tools::default();
        let mut doc = Document::default();
        tools.activate(ToolId::Line);
        tools.place_template(&mut doc, &Template::Cabinet(Cabinet::default()), None).expect("a cabinet");
        // Move has it, the way a paste is held, so the next click in the drawing places it.
        assert_eq!(tools.active(), ToolId::Move, "Move takes over to carry it");
        assert!(tools.move_tool.is_pasting(), "it is being carried, not already put down");
        assert!(tools.status().contains("Click to put it down"), "and says so: {}", tools.status());
        // Esc takes it out again, since building it was one undo step.
        tools.escape(&mut doc);
        assert!(doc.bounds().is_none(), "the drawing is empty again");
        assert!(!tools.move_tool.is_pasting());
    }

    #[test]
    fn every_toolbar_tool_activates() {
        let mut tools = Tools::default();
        for tool in ToolId::ALL {
            tools.activate(tool);
            assert_eq!(tools.active(), tool, "{}", tool.name());
            assert!(!tools.status().contains("coming soon"));
        }
    }

    #[test]
    fn move_rotation_grip_turns_a_board_in_place() {
        use woodsketch_view::StandardView;
        let mut doc = Document::default();
        doc.edit(|m| {
            let face = m.add_rectangle(DVec3::new(10.0, 0.0, 0.0), DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z).unwrap();
            m.push_pull(face, 10.0).unwrap();
        });
        let mut camera = OrbitCamera { target: glam::Vec3::new(10.75, 1.75, 5.0), distance: 60.0, ..Default::default() };
        camera.set_view(StandardView::Iso);
        let size = Vec2::new(1000.0, 800.0);
        let mut tools = Tools::default();
        tools.activate(ToolId::Move);

        // Hovering the board shows grips on the box faces facing the camera.
        let middle = camera.project(glam::Vec3::new(10.75, 0.0, 5.0), size).unwrap();
        tools.pointer(PointerEvent::Move(middle), &mut doc, &mut camera, size);
        let overlay = tools.overlay(&doc);
        assert_eq!(overlay.grips.len(), 12, "3 visible box faces x 4 grips");

        // Far off, the board's narrow faces are too small on screen for grips.
        let mut far = camera.clone();
        far.distance = 400.0;
        let middle_far = far.project(glam::Vec3::new(10.75, 0.0, 5.0), size).unwrap();
        let mut fresh = Tools::default();
        fresh.activate(ToolId::Move);
        fresh.pointer(PointerEvent::Move(middle_far), &mut doc, &mut far, size);
        assert!(fresh.overlay(&doc).grips.len() < 12, "{}", fresh.overlay(&doc).grips.len());

        // Click a grip on the top face (z = 10) and turn a quarter.
        let top_grip = overlay.grips.iter().map(|(p, _)| *p).find(|p| (p.z - 10.0).abs() < 1e-9).unwrap();
        let at = |p: DVec3, camera: &OrbitCamera| camera.project(p.as_vec3(), size).unwrap();
        tools.pointer(PointerEvent::Move(at(top_grip, &camera)), &mut doc, &mut camera, size);
        assert!(tools.overlay(&doc).protractor.is_some());
        let mods = Modifiers::default();
        tools.pointer(PointerEvent::Click { pos: at(top_grip, &camera), count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(tools.measurement_label(), "Angle");
        let center = DVec3::new(10.75, 1.75, 10.0);
        let quarter = center + (top_grip - center).cross(DVec3::Z) * -1.0;
        tools.pointer(PointerEvent::Move(at(quarter, &camera)), &mut doc, &mut camera, size);
        for c in "90".chars() {
            tools.type_char(c);
        }
        tools.enter(&mut doc);

        // Turned about its own vertical center line: same footprint center, swapped sides.
        let (lo, hi) = doc.model().bounds().unwrap();
        assert!(((lo + hi) * 0.5).abs_diff_eq(DVec3::new(10.75, 1.75, 5.0), 1e-9), "{lo} {hi}");
        assert!((hi - lo).abs_diff_eq(DVec3::new(3.5, 1.5, 10.0), 1e-9), "{}", hi - lo);
        assert_eq!(tools.active(), ToolId::Move);
        assert_eq!(tools.measurement(), "90.0°");
        // Typing again changes that rotation, as with the Rotate tool.
        for c in "45".chars() {
            tools.type_char(c);
        }
        tools.enter(&mut doc);
        let (lo, hi) = doc.model().bounds().unwrap();
        assert!((hi - lo).x > 3.5 && (hi - lo).x < 4.0, "45° footprint {}", hi - lo);
    }

    #[test]
    fn select_click_picks_a_group_and_double_click_opens_it() {
        use woodsketch_view::StandardView;
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let group = doc.push_pull(face, 10.0, true).unwrap().unwrap();
        let mut camera = OrbitCamera { target: glam::Vec3::new(0.75, 1.75, 5.0), distance: 40.0, ..Default::default() };
        camera.set_view(StandardView::Iso);
        let size = Vec2::new(1000.0, 800.0);
        let side = camera.project(glam::Vec3::new(0.75, 0.0, 5.0), size).unwrap();
        let mut tools = Tools::default();
        let mods = Modifiers::default();
        tools.pointer(PointerEvent::Click { pos: side, count: 1, mods }, &mut doc, &mut camera, size);
        assert!(doc.selection().contains(woodsketch_doc::Entity::Instance(group)));
        tools.pointer(PointerEvent::Click { pos: side, count: 2, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.path(), &[group]);
        // Inside, the same spot is the board's own face.
        tools.pointer(PointerEvent::Click { pos: side, count: 1, mods }, &mut doc, &mut camera, size);
        assert!(matches!(doc.selection().iter().next(), Some(woodsketch_doc::Entity::Face(_))));
        // Clicking empty space closes the group.
        tools.pointer(PointerEvent::Click { pos: Vec2::new(5.0, 5.0), count: 1, mods }, &mut doc, &mut camera, size);
        assert!(doc.path().is_empty());
    }

    /// Esc during a drawing that opened the face's group steps out of it and the draw continues
    /// outside, on the same corner.
    #[test]
    fn escape_carries_a_drawing_out_of_the_group_it_opened() {
        use woodsketch_view::StandardView;
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let group = doc.push_pull(face, 10.0, true).unwrap().unwrap();
        let mut camera = OrbitCamera { target: glam::Vec3::new(0.75, 1.75, 5.0), distance: 40.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let size = Vec2::new(1000.0, 800.0);
        let at = camera.project(glam::Vec3::new(0.75, 1.75, 10.0), size).unwrap();
        let mut tools = Tools::default();
        tools.activate(ToolId::Rectangle);
        let mods = Modifiers::default();
        tools.pointer(PointerEvent::Click { pos: at, count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.path(), &[group], "the click opens the board's group");
        assert!(tools.rectangle.is_busy());
        tools.escape(&mut doc);
        assert!(tools.rectangle.is_busy(), "Esc leaves the rectangle drawing alone");
        assert!(doc.path().is_empty(), "Esc steps out of the auto-opened group");
        assert!(doc.selection().is_empty());

        // The second corner lands outside too: the rectangle is loose geometry at the top level.
        let far = camera.project(glam::Vec3::new(1.25, 2.75, 10.0), size).unwrap();
        tools.pointer(PointerEvent::Click { pos: far, count: 1, mods }, &mut doc, &mut camera, size);
        assert!(matches!(doc.model().faces().count(), 1), "one face at the top level");
        let (lo, hi) = doc.model().bounds().unwrap();
        assert!(((hi - lo) - DVec3::new(0.5, 1.0, 0.0)).abs_diff_eq(DVec3::ZERO, 0.01), "{}", hi - lo);
        // A second Esc, still sizing or just after, cancels without leaving anything else.
        tools.pointer(PointerEvent::Click { pos: at, count: 1, mods }, &mut doc, &mut camera, size);
        tools.escape(&mut doc);
        assert!(!tools.rectangle.is_busy(), "Esc cancels once outside");
        assert_eq!(doc.model().faces().count(), 1, "the first rectangle stays");
    }

    #[test]
    fn escape_carries_a_drawing_out_of_nested_groups() {
        use woodsketch_view::StandardView;
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let _board = doc.push_pull(face, 10.0, true).unwrap().unwrap();
        doc.select_all();
        doc.group_selection(woodsketch_doc::DefinitionKind::Group);
        let mut camera = OrbitCamera { target: glam::Vec3::new(0.75, 1.75, 5.0), distance: 40.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let size = Vec2::new(1000.0, 800.0);
        let at = camera.project(glam::Vec3::new(0.75, 1.75, 10.0), size).unwrap();
        let mut tools = Tools::default();
        tools.activate(ToolId::Rectangle);
        let mods = Modifiers::default();
        tools.pointer(PointerEvent::Click { pos: at, count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.path().len(), 2, "both levels opened: {:?}", doc.path());
        tools.escape(&mut doc);
        assert!(tools.rectangle.is_busy());
        assert!(doc.path().is_empty(), "Esc steps back out of both levels: {:?}", doc.path());
        let far = camera.project(glam::Vec3::new(1.25, 2.75, 10.0), size).unwrap();
        tools.pointer(PointerEvent::Click { pos: far, count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.path().len(), 0);
        assert_eq!(doc.model().faces().count(), 1, "the rectangle is loose at the top level");

        // The same drawing under a group entered by hand: Esc undoes only the auto-open.
        let outer = doc.container().instances().next().unwrap().0;
        doc.enter(outer);
        let at = camera.project(glam::Vec3::new(0.75, 1.75, 10.0), size).unwrap();
        tools.pointer(PointerEvent::Click { pos: at, count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.path().len(), 2, "the board's group opens inside the hand-entered one");
        tools.escape(&mut doc);
        assert!(tools.rectangle.is_busy());
        assert_eq!(doc.path().len(), 1, "the hand-entered level stays: {:?}", doc.path());
    }

    /// A drawing that *finished* left its geometry in the group, so the group is open for good,
    /// like one entered by hand: Esc leaves one level, not every level the drawing opened.
    #[test]
    fn a_finished_drawing_leaves_its_groups_open_like_ones_entered_by_hand() {
        use woodsketch_view::StandardView;
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        doc.push_pull(face, 10.0, true).unwrap().unwrap();
        doc.select_all();
        doc.group_selection(woodsketch_doc::DefinitionKind::Group);
        let mut camera = OrbitCamera { target: glam::Vec3::new(0.75, 1.75, 5.0), distance: 40.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let size = Vec2::new(1000.0, 800.0);
        let mut tools = Tools::default();
        tools.activate(ToolId::Rectangle);
        let mods = Modifiers::default();
        let at = camera.project(glam::Vec3::new(0.75, 1.75, 10.0), size).unwrap();
        let far = camera.project(glam::Vec3::new(1.25, 2.75, 10.0), size).unwrap();
        tools.pointer(PointerEvent::Click { pos: at, count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.path().len(), 2, "both levels opened to draw on the board");
        tools.pointer(PointerEvent::Click { pos: far, count: 1, mods }, &mut doc, &mut camera, size);
        assert!(!tools.rectangle.is_busy(), "the rectangle is drawn");

        tools.escape(&mut doc);
        assert_eq!(doc.path().len(), 1, "one Esc leaves one level, not both: {:?}", doc.path());
        tools.escape(&mut doc);
        assert!(doc.path().is_empty(), "the second leaves the other");
    }

    /// Esc in a group scaled unevenly: there is no faithful way to say a rectangle out here, so
    /// the drawing is cancelled and the group still closes -- one press, back where you were.
    #[test]
    fn a_drawing_in_an_unevenly_scaled_group_is_cancelled_rather_than_carried_wrong() {
        use woodsketch_view::StandardView;
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let board = doc.push_pull(face, 10.0, true).unwrap().unwrap();
        // The Scale tool writes a group's factors into its own transform; 4x across red only.
        let stretch = DAffine3::from_scale(DVec3::new(4.0, 1.0, 1.0));
        doc.transform_entities(&[woodsketch_doc::Entity::Instance(board)], &[stretch], false).unwrap();
        let mut camera = OrbitCamera { target: glam::Vec3::new(3.0, 1.75, 5.0), distance: 60.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let size = Vec2::new(1000.0, 800.0);
        let mut tools = Tools::default();
        tools.activate(ToolId::Rectangle);
        let mods = Modifiers::default();
        let at = camera.project(glam::Vec3::new(3.0, 1.75, 10.0), size).unwrap();
        tools.pointer(PointerEvent::Click { pos: at, count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.path(), &[board], "the stretched board's group opened to draw on");
        assert!(tools.rectangle.is_busy());

        tools.escape(&mut doc);
        assert!(!tools.rectangle.is_busy(), "the drawing is cancelled, not carried out stretched");
        assert!(doc.path().is_empty(), "and the group it opened is closed again");
        assert_eq!(doc.model().faces().count(), 0, "nothing was drawn at the top level");
    }

    /// Esc in a group scaled evenly: the drawing carries, and the rectangle that finishes outside
    /// is the size it looked while drawing. The tool measures with `u` and `v`, so a doubled group
    /// that left them doubled would draw it twice the size the cursor said.
    #[test]
    fn a_drawing_carried_out_of_an_evenly_scaled_group_is_the_size_it_looks() {
        use woodsketch_view::StandardView;
        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let board = doc.push_pull(face, 10.0, true).unwrap().unwrap();
        let twice = DAffine3::from_scale(DVec3::splat(2.0));
        doc.transform_entities(&[woodsketch_doc::Entity::Instance(board)], &[twice], false).unwrap();
        // The board is 3 x 7 x 20 in the drawing now, its top at 20.
        let mut camera = OrbitCamera { target: glam::Vec3::new(1.5, 3.5, 10.0), distance: 80.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let size = Vec2::new(1000.0, 800.0);
        let mut tools = Tools::default();
        tools.activate(ToolId::Rectangle);
        let mods = Modifiers::default();
        let at = camera.project(glam::Vec3::new(1.5, 3.5, 20.0), size).unwrap();
        tools.pointer(PointerEvent::Click { pos: at, count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.path(), &[board], "the doubled board's group opened to draw on");

        tools.escape(&mut doc);
        assert!(tools.rectangle.is_busy(), "the drawing carried out of the group");
        assert!(doc.path().is_empty());
        let far = camera.project(glam::Vec3::new(2.5, 5.5, 20.0), size).unwrap();
        tools.pointer(PointerEvent::Click { pos: far, count: 1, mods }, &mut doc, &mut camera, size);
        assert_eq!(doc.model().faces().count(), 1, "one rectangle, loose at the top level");
        let (lo, hi) = doc.model().bounds().unwrap();
        assert!((hi - lo).abs_diff_eq(DVec3::new(1.0, 2.0, 0.0), 0.01), "1\" x 2\", as drawn: {}", hi - lo);
        assert!(lo.abs_diff_eq(DVec3::new(1.5, 3.5, 20.0), 0.01), "and where it was drawn: {lo}");
    }

    /// **Nothing a tool draws moves the point it was started from.** The Tape Measure broke
    /// this and it took a report from the app to notice ("the anchor moves all over the
    /// place"), because every one of these tools has to be tried by hand to see it. So every
    /// tool that works from a first click is held to it here instead: click a corner, then move
    /// the cursor about and orbit, and the clicked point must still be among what the tool
    /// draws, to the inch it was clicked at.
    ///
    /// A tool added to [`ToolId`] that works this way belongs in the list. One that doesn't --
    /// it needs a selection, or drags rather than clicks -- has its own tests; this is about
    /// the family that all read the cursor through [`infer`] from a base point.
    #[test]
    fn nothing_a_tool_draws_moves_the_point_it_was_started_from() {
        const FROM_A_POINT: [ToolId; 12] = [
            ToolId::Line,
            ToolId::TapeMeasure,
            ToolId::Dimension,
            ToolId::Rectangle,
            ToolId::RotatedRectangle,
            ToolId::Circle,
            ToolId::Polygon,
            ToolId::Arc,
            ToolId::CenterArc,
            ToolId::ThreePointArc,
            ToolId::Pie,
            ToolId::Protractor,
        ];
        /// Every point a tool asks to be drawn: its preview, its rubber band, its dashed lines
        /// and its protractor's centre.
        fn drawn(overlay: &Overlay) -> Vec<DVec3> {
            let mut points: Vec<DVec3> = overlay.lines.iter().chain(overlay.dashed.iter()).flatten().copied().collect();
            if let Some(guide) = &overlay.guide {
                points.extend([guide.from, guide.to]);
            }
            if let Some(protractor) = &overlay.protractor {
                points.push(protractor.center);
            }
            if let Some((from, to, _)) = overlay.alignment {
                points.extend([from, to]);
            }
            // A guide being previewed is what the Tape, the Dimension tool and the Protractor
            // draw instead of plain lines.
            for (guide, _) in &overlay.guides {
                points.extend(match guide {
                    woodsketch_doc::Guide::Line { point, .. } => vec![*point],
                    woodsketch_doc::Guide::Point(point) => vec![*point],
                    woodsketch_doc::Guide::Segment { a, b } => vec![*a, *b],
                    woodsketch_doc::Guide::Dimension { a, b, .. } => vec![*a, *b],
                    woodsketch_doc::Guide::Text { at, .. } => vec![*at],
                });
            }
            points
        }

        use woodsketch_view::StandardView;

        let mut doc = Document::default();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 12.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 1.5, false).unwrap();
        // Looking down on the board's top face, which is what everything below is drawn on.
        let mut camera = OrbitCamera { target: glam::Vec3::new(12.0, 6.0, 1.5), distance: 60.0, ..Default::default() };
        camera.set_view(StandardView::Top);
        let size = Vec2::new(1000.0, 800.0);
        // A corner of the top face: an endpoint, so the click lands exactly on it and the
        // anchor is a number this test can name.
        let anchor = DVec3::new(0.0, 0.0, 1.5);

        for tool in FROM_A_POINT {
            let mut tools = Tools::default();
            tools.activate(tool);
            let mods = Modifiers::default();
            let start = camera.project(anchor.as_vec3(), size).unwrap();
            tools.pointer(PointerEvent::Move(start), &mut doc, &mut camera, size);
            tools.pointer(PointerEvent::Click { pos: start, count: 1, mods }, &mut doc, &mut camera, size);

            let mut held = camera.clone();
            let found = |tools: &Tools, doc: &Document, label: &str| {
                let points = drawn(&tools.overlay(doc));
                assert!(points.iter().any(|p| p.distance(anchor) < 1e-6), "{} drew nothing at the point it was started from, {label}: {points:?}", tool.name());
            };
            for (label, at) in
                [("moved away", DVec3::new(18.0, 9.0, 1.5)), ("moved back", DVec3::new(2.0, 1.0, 1.5)), ("across the corner", DVec3::new(-6.0, -3.0, 1.5))]
            {
                let cursor = held.project(at.as_vec3(), size).unwrap();
                tools.pointer(PointerEvent::Move(cursor), &mut doc, &mut held, size);
                found(&tools, &doc, label);
            }
            // And with the camera moved, which is what put the Tape's anchor furthest out: it
            // changes where the far end of the gesture lands, and the near end must not care.
            held.orbit(Vec2::new(130.0, -70.0));
            let cursor = held.project(DVec3::new(14.0, 8.0, 1.5).as_vec3(), size).unwrap();
            tools.pointer(PointerEvent::Move(cursor), &mut doc, &mut held, size);
            found(&tools, &doc, "after orbiting");
        }
    }

    #[test]
    fn escape_clears_typing_before_selection() {
        let mut doc = Document::default();
        doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z));
        doc.select_all();
        let mut tools = Tools::default();
        tools.type_char('1');
        tools.escape(&mut doc);
        assert!(!tools.is_typing());
        assert!(!doc.selection().is_empty());
        tools.escape(&mut doc);
        assert!(doc.selection().is_empty());
    }
}
