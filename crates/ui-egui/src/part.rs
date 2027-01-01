//! The part section of Entity Info, for one selected group or component: its size measured
//! the way a woodworker does (length along the grain), the stock it's cut from, and its grain
//! direction and cut.
//!
//! Each field is its own small function over [`Facts`], worked out once, so a layout can put
//! them in whatever order and grouping it likes without any of them being written twice.
//! Every one of them draws a row of a two-column `egui::Grid` and ends it.

use eframe::egui;
use egui_phosphor::regular as ph;
use woodsketch_doc::cutlist::Part;
use woodsketch_doc::cutplan::{glue_up, match_stock};
use woodsketch_doc::part::{Cut, EdgeJoint, GlueUp, PartAxis, PartInfo};
use woodsketch_doc::units::format_length;
use woodsketch_i18n::t;

use woodsketch_doc::{Document, Entity, InstanceId, Material, MaterialKind};

/// What every field of the part section needs, read from the drawing once.
pub(crate) struct Facts {
    pub size: [f64; 3],
    pub extents: glam::DVec3,
    pub info: PartInfo,
    pub material: Option<Material>,
}

impl Facts {
    /// A part the cut list's reckoning can be run on, which is how the stock is matched.
    fn as_part(&self) -> Part {
        Part { count: 1, length: self.size[0], width: self.size[1], thickness: self.size[2], glue_up: self.info.glue_up, ..Part::default() }
    }

    /// Sawn boards only: sheet goods don't move like solid wood, so the cut and the movement
    /// have nothing to say about them.
    pub fn sawn(&self) -> bool {
        self.material.as_ref().is_none_or(|m| matches!(m.kind, MaterialKind::SolidWood | MaterialKind::DimensionalLumber))
    }

    /// Solid wood can be glued up from narrower boards; nothing else is.
    pub fn solid(&self) -> Option<&Material> {
        self.material.as_ref().filter(|m| m.kind == MaterialKind::SolidWood)
    }
}

/// What the drawing says about this part, or `None` where it isn't one (an assembly of others).
pub(crate) fn facts(doc: &Document, instance: InstanceId) -> Option<Facts> {
    let (size, extents, info) = (doc.part_size(instance)?, doc.part_extents(instance)?, doc.part_info(instance)?);
    let material = doc.material_of(Entity::Instance(instance)).and_then(|m| doc.scene().material(m)).cloned();
    Some(Facts { size, extents, info, material })
}

pub fn show(ui: &mut egui::Ui, doc: &mut Document, tools: &mut woodsketch_tools::Tools, instance: InstanceId) {
    let Some(facts) = facts(doc, instance) else {
        ui.weak(t!("part-assembly"));
        return;
    };
    egui::Grid::new(("part_info", instance)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        size_row(ui, &facts);
        stock_row(ui, &facts);
        grain_row(ui, doc, instance, &facts);
        reference_row(ui, doc, tools, instance, &facts);
        if facts.sawn() {
            cut_row(ui, doc, instance, &facts);
            movement_row(ui, doc, instance, &facts);
        }
        glue_rows(ui, doc, instance, &facts);
    });
}

/// Length x width x thickness, length along the grain.
pub(crate) fn size_row(ui: &mut egui::Ui, facts: &Facts) {
    let [length, width, thickness] = facts.size;
    ui.label(t!("part-size"));
    ui.label(format!("{} x {} x {}", format_length(length), format_length(width), format_length(thickness))).on_hover_text(t!("part-size-hint"));
    ui.end_row();
}

/// The stock it comes out of, or a warning where nothing it is made of will do.
pub(crate) fn stock_row(ui: &mut egui::Ui, facts: &Facts) {
    ui.label(t!("part-stock"));
    stock_value(ui, facts);
    ui.end_row();
}

/// The stock line itself, without its label: a layout may want it somewhere other than a row.
pub(crate) fn stock_value(ui: &mut egui::Ui, facts: &Facts) {
    let Some(m) = facts.material.as_ref() else {
        ui.colored_label(ui.visuals().warn_fg_color, t!("part-needs-material"));
        return;
    };
    let part = facts.as_part();
    match match_stock(&part, m.kind, &m.standard) {
        Ok(stock) => match glue_up(&part, &m.standard).filter(|_| m.kind == MaterialKind::SolidWood) {
            Some(n) => {
                ui.label(t!("part-stock-glued-up", "material" => m.name.as_str(), "stock" => stock.name.as_str(), "boards" => n));
            }
            None => {
                ui.label(t!("part-stock-line", "material" => m.name.as_str(), "stock" => stock.name.as_str()));
            }
        },
        Err(reason) if !matches!(m.kind, MaterialKind::Hardware | MaterialKind::Other) => {
            ui.colored_label(ui.visuals().warn_fg_color, format!("{} {}", ph::WARNING, m.name)).on_hover_text(reason);
        }
        Err(_) => {
            ui.label(&m.name);
        }
    }
}

/// Why the stock couldn't be matched, where it couldn't: the sentence behind the warning, which
/// today is only on hover.
pub(crate) fn stock_trouble(facts: &Facts) -> Option<String> {
    let m = facts.material.as_ref()?;
    if matches!(m.kind, MaterialKind::Hardware | MaterialKind::Other) {
        return None;
    }
    match_stock(&facts.as_part(), m.kind, &m.standard).err()
}

/// The reference face and edge, and the end, as the panel words them.
pub(crate) fn reference_words(doc: &Document, instance: InstanceId, facts: &Facts) -> (String, String) {
    let info = &facts.info;
    let axes = doc.container().instance(instance).map(|i| doc.context_transform().matrix3 * i.transform.matrix3);
    let named = |side: Option<woodsketch_doc::part::Side>, unset: String| match (side, axes) {
        (Some(side), Some(axes)) => crate::profile::facing_name(axes * side.normal()),
        _ => unset,
    };
    let face_edge = t!("part-reference-face-edge",
        "face" => named(info.reference_face, t!("part-reference-not-set")),
        "edge" => named(info.reference_edge, t!("part-reference-not-set")));
    let end = t!("part-reference-end", "end" => named(info.reference_end, t!("part-reference-as-drawn")));
    (face_edge, end)
}

/// The buttons that pick the reference marks on the model, and clear them.
pub(crate) fn reference_buttons(ui: &mut egui::Ui, doc: &mut Document, tools: &mut woodsketch_tools::Tools, instance: InstanceId, facts: &Facts) {
    let info = &facts.info;
    let picking = tools.picking_reference();
    let pick = ui.selectable_label(picking, format!("{} {}", ph::CURSOR_CLICK, t!("part-pick"))).on_hover_text(t!("part-pick-hint"));
    if pick.clicked() {
        if picking {
            tools.cancel();
        } else {
            tools.pick_reference_on(instance);
        }
    }
    if (info.reference_face.is_some() || info.reference_edge.is_some() || info.reference_end.is_some()) && ui.small_button(t!("part-clear")).clicked() {
        doc.edit_part(instance, |p| {
            p.reference_face = None;
            p.reference_edge = None;
            p.reference_end = None;
        });
    }
}

/// Which way the grain runs: the part's own axis, or its longest side.
pub(crate) fn grain_row(ui: &mut egui::Ui, doc: &mut Document, instance: InstanceId, facts: &Facts) {
    ui.label(t!("part-grain"));
    let side = |axis: PartAxis| t!("part-grain-along-side", "length" => format_length(facts.extents[axis.index()]));
    let shown = facts.info.grain.map_or_else(|| t!("part-grain-along-length"), side);
    let mut picked = None;
    egui::ComboBox::from_id_salt(("part_grain", instance))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if ui.selectable_label(facts.info.grain.is_none(), t!("part-grain-along-length")).on_hover_text(t!("part-grain-along-length-hint")).clicked() {
                picked = Some(None);
            }
            for axis in PartAxis::ALL {
                if ui.selectable_label(facts.info.grain == Some(axis), side(axis)).clicked() {
                    picked = Some(Some(axis));
                }
            }
        })
        .response
        .accessible_name(t!("part-grain"));
    if let Some(grain) = picked {
        doc.edit_part(instance, |p| p.grain = grain);
    }
    ui.end_row();
}

/// The face and edge it's measured from, named by where they face in the drawing; stacked,
/// so the tray keeps its width.
pub(crate) fn reference_row(ui: &mut egui::Ui, doc: &mut Document, tools: &mut woodsketch_tools::Tools, instance: InstanceId, facts: &Facts) {
    ui.label(t!("part-reference")).on_hover_text(t!("part-reference-hint"));
    ui.vertical(|ui| reference_value(ui, doc, tools, instance, facts));
    ui.end_row();
}

/// The reference face, edge and end, with the button that picks them on the model.
pub(crate) fn reference_value(ui: &mut egui::Ui, doc: &mut Document, tools: &mut woodsketch_tools::Tools, instance: InstanceId, facts: &Facts) {
    let info = &facts.info;
    let axes = doc.container().instance(instance).map(|i| doc.context_transform().matrix3 * i.transform.matrix3);
    let named = |side: Option<woodsketch_doc::part::Side>, unset: String| match (side, axes) {
        (Some(side), Some(axes)) => crate::profile::facing_name(axes * side.normal()),
        _ => unset,
    };
    ui.label(t!("part-reference-face-edge",
        "face" => named(info.reference_face, t!("part-reference-not-set")),
        "edge" => named(info.reference_edge, t!("part-reference-not-set"))));
    ui.label(t!("part-reference-end", "end" => named(info.reference_end, t!("part-reference-as-drawn"))));
    ui.horizontal(|ui| {
        let picking = tools.picking_reference();
        let pick = ui.selectable_label(picking, format!("{} {}", ph::CURSOR_CLICK, t!("part-pick"))).on_hover_text(t!("part-pick-hint"));
        if pick.clicked() {
            if picking {
                tools.cancel();
            } else {
                tools.pick_reference_on(instance);
            }
        }
        if (info.reference_face.is_some() || info.reference_edge.is_some() || info.reference_end.is_some()) && ui.small_button(t!("part-clear")).clicked() {
            doc.edit_part(instance, |p| {
                p.reference_face = None;
                p.reference_edge = None;
                p.reference_end = None;
            });
        }
    });
}

/// Flat sawn or quartersawn, which decides how much it moves.
pub(crate) fn cut_row(ui: &mut egui::Ui, doc: &mut Document, instance: InstanceId, facts: &Facts) {
    ui.label(t!("part-cut"));
    let mut picked = None;
    egui::ComboBox::from_id_salt(("part_cut", instance))
        .selected_text(facts.info.cut.said())
        .show_ui(ui, |ui| {
            for cut in Cut::ALL {
                let hint = match cut {
                    Cut::Unknown => t!("part-cut-unknown-hint"),
                    Cut::FlatSawn => t!("part-cut-flat-hint"),
                    Cut::QuarterSawn => t!("part-cut-quarter-hint"),
                };
                if ui.selectable_label(facts.info.cut == cut, cut.said()).on_hover_text(hint).clicked() {
                    picked = Some(cut);
                }
            }
        })
        .response
        .accessible_name(t!("part-cut"));
    if let Some(cut) = picked {
        doc.edit_part(instance, |p| p.cut = cut);
    }
    ui.end_row();
}

/// Glued solid, or fastened so it can move (the wood movement check lets it).
pub(crate) fn movement_row(ui: &mut egui::Ui, doc: &mut Document, instance: InstanceId, facts: &Facts) {
    ui.label(t!("part-movement"));
    let mut free = facts.info.free_to_move;
    if ui.checkbox(&mut free, t!("part-free-to-move")).on_hover_text(t!("part-free-to-move-hint")).changed() {
        doc.edit_part(instance, |p| p.free_to_move = free);
    }
    ui.end_row();
}

/// Solid wood: glued up from narrower boards (on its own when it's too wide for one), and what
/// reinforces the seams once it is.
pub(crate) fn glue_rows(ui: &mut egui::Ui, doc: &mut Document, instance: InstanceId, facts: &Facts) {
    let Some(m) = facts.solid() else { return };
    let info = &facts.info;
    ui.label(t!("part-glue-up"));
    let part = facts.as_part();
    let auto = Part { glue_up: GlueUp::Auto, ..part.clone() };
    let boards = |n: Option<u32>| n.map_or_else(|| t!("part-board-one"), |n| t!("part-boards-n", "count" => n));
    let label = |g: GlueUp| match g {
        GlueUp::Auto => t!("part-glue-auto", "boards" => boards(glue_up(&auto, &m.standard))),
        GlueUp::Boards(0 | 1) => t!("part-glue-one"),
        GlueUp::Boards(n) => t!("part-glue-from", "count" => n),
    };
    let mut picked = None;
    egui::ComboBox::from_id_salt(("part_glue", instance))
        .selected_text(label(info.glue_up))
        .show_ui(ui, |ui| {
            for g in [GlueUp::Auto, GlueUp::Boards(1), GlueUp::Boards(2), GlueUp::Boards(3), GlueUp::Boards(4), GlueUp::Boards(5)] {
                if ui.selectable_label(info.glue_up == g, label(g)).clicked() {
                    picked = Some(g);
                }
            }
        })
        .response
        .accessible_name(t!("part-glue-up"));
    if let Some(g) = picked {
        doc.edit_part(instance, |p| p.glue_up = g);
    }
    ui.end_row();

    if glue_up(&part, &m.standard).is_none() {
        return;
    }
    ui.label(t!("part-edge-joint"));
    let mut picked = None;
    egui::ComboBox::from_id_salt(("part_edge_joint", instance))
        .selected_text(info.edge_joint.name())
        .show_ui(ui, |ui| {
            for e in EdgeJoint::ALL {
                let response = ui.selectable_label(info.edge_joint == e, e.name());
                let response = match e.piece(facts.size[2]) {
                    Some((piece, spacing)) => response.on_hover_text(t!("part-edge-joint-hint", "piece" => piece, "spacing" => format_length(spacing))),
                    None => response.on_hover_text(t!("part-edge-glued-hint")),
                };
                if response.clicked() {
                    picked = Some(e);
                }
            }
        })
        .response
        .accessible_name(t!("part-edge-joint"));
    if let Some(e) = picked {
        doc.edit_part(instance, |p| p.edge_joint = e);
    }
    ui.end_row();
}
