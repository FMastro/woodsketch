//! Entity Info: what is selected, what it is called and what it belongs to -- and, for one part,
//! how it is made.
//!
//! It is laid out in groups rather than as one list of rows. The panel grew a field at a time
//! until it was a dozen rows of equal weight with the tag at the bottom, under the grain, the
//! reference marks and the glue-up, which is where people lost it; SketchUp's own Entity Info
//! lists the tag first and folds the rest away. So the name, the tag and the material -- what the
//! thing is called and what it belongs to -- stand at the top, and what it is made of and how it
//! is marked out follow under quiet headings.
//!
//! The fields themselves are `part`'s, one function each, so this file is only the arrangement.

use eframe::egui;
use woodsketch_doc::{Document, Entity, InstanceId};
use woodsketch_i18n::t;
use woodsketch_tools::Tools;

use crate::part;

/// How wide the label column comes out for the fields in these groups.
const LABELS: f32 = 66.0;

pub fn show(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
    if doc.selection().is_empty() {
        ui.weak(t!("entity-nothing-selected"));
        return;
    }
    match only_instance(doc) {
        Some(instance) => one_part(ui, doc, tools, instance),
        None => crate::tags::entity_info(ui, doc, tools),
    }
}

/// The one group or component selected, if that is the whole selection.
fn only_instance(doc: &Document) -> Option<InstanceId> {
    let mut found = None;
    for entity in doc.selection().iter() {
        match entity {
            Entity::Instance(instance) if found.is_none() => found = Some(instance),
            _ => return None,
        }
    }
    found
}

/// One group or component: the whole panel.
fn one_part(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools, instance: InstanceId) {
    identity(ui, doc, tools, instance);
    let Some(facts) = part::facts(doc, instance) else {
        // An assembly of other parts: it has no size or grain of its own.
        ui.add_space(6.0);
        ui.weak(t!("part-assembly"));
        ui.add_space(4.0);
        return work(ui, doc, instance);
    };

    heading(ui, t!("entity-group-part"));
    let width = controls_line_up(ui, LABELS);
    egui::Grid::new(("entity_part", instance)).max_col_width(width).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        part::size_row(ui, &facts);
        part::stock_row(ui, &facts);
        stock_trouble_row(ui, &facts);
        part::grain_row(ui, doc, instance, &facts);
        if facts.sawn() {
            part::cut_row(ui, doc, instance, &facts);
        }
        part::glue_rows(ui, doc, instance, &facts);
    });

    heading(ui, t!("entity-group-marks"));
    reference_block(ui, doc, tools, instance, &facts);
    if facts.sawn() {
        ui.add_space(2.0);
        let mut free = facts.info.free_to_move;
        if ui.checkbox(&mut free, t!("part-free-to-move")).on_hover_text(t!("part-free-to-move-hint")).changed() {
            doc.edit_part(instance, |p| p.free_to_move = free);
        }
    }

    if has_work(doc, instance) {
        ui.add_space(6.0);
        ui.separator();
        work(ui, doc, instance);
    }
}

/// Whether [`work`] has anything to say, so the line above it is never drawn over nothing.
fn has_work(doc: &Document, instance: InstanceId) -> bool {
    !doc.joint_rows(instance).is_empty()
        || !doc.profiles_of(instance).is_empty()
        || (doc.parametric_of(instance).is_none() && doc.template_of(instance).is_none())
}

/// Name, tag and material: what the part is called and what it belongs to. At the top because it
/// is what the panel is opened for.
fn identity(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools, instance: InstanceId) {
    let width = controls_line_up(ui, LABELS);
    egui::Grid::new(("entity_identity", instance)).max_col_width(width).num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
        ui.label(t!("entity-name"));
        name_field(ui, doc, instance, width);
        ui.end_row();
        ui.label(t!("entity-tag"));
        crate::tags::tag_value(ui, doc, tools);
        ui.end_row();
        if crate::materials::takes_material(doc) {
            ui.label(t!("entity-material"));
            crate::materials::material_value(ui, doc, tools);
            ui.end_row();
        }
    });
}

/// The part's name, which is what the cut list calls it. As wide as the pickers below it, so the
/// column of answers has one right-hand edge.
fn name_field(ui: &mut egui::Ui, doc: &mut Document, instance: InstanceId, width: f32) {
    let key = egui::Id::unique(("entity_info_name", instance));
    let current = doc.instance_name(instance).unwrap_or_default().to_owned();
    // While typing, keep what's typed (even blank); otherwise show the drawing's name.
    let mut text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or(current);
    let response = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width)).accessible_name(t!("entity-name"));
    if response.changed() {
        doc.rename_instance(instance, &text);
    }
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(key));
    }
}

/// Everything the value column holds the same width, so the panel reads as one column of answers
/// rather than a ragged edge. The label column is as wide as its widest word; this is the rest.
fn controls_line_up(ui: &mut egui::Ui, labels: f32) -> f32 {
    let width = (ui.available_width() - labels - 16.0).max(90.0);
    ui.spacing_mut().combo_width = width;
    width
}

/// A quiet heading with a line under it: enough to say that a different sort of thing starts
/// here, without a second typeface -- the fonts the app ships have no bold.
fn heading(ui: &mut egui::Ui, text: String) {
    ui.add_space(7.0);
    ui.label(egui::RichText::new(text).small().color(ui.visuals().weak_text_color()));
    ui.add_space(1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0, ui.visuals().weak_text_color().gamma_multiply(0.5)));
    ui.add_space(4.0);
}

/// The reference marks as a block of their own: the name and the buttons on one line, what they
/// are set to underneath. In a two-column grid the three stacked values left a ragged hole beside
/// a one-word label, which was most of why the panel read as untidy.
fn reference_block(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools, instance: InstanceId, facts: &part::Facts) {
    ui.horizontal(|ui| {
        ui.label(t!("part-reference")).on_hover_text(t!("part-reference-hint"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            part::reference_buttons(ui, doc, tools, instance, facts);
        });
    });
    // Nothing picked, which is most parts most of the time: one line saying so beats two lines
    // of "not set, not set" and "left as drawn".
    let info = &facts.info;
    if info.reference_face.is_none() && info.reference_edge.is_none() && info.reference_end.is_none() {
        ui.weak(t!("part-reference-none"));
        return;
    }
    let (face_edge, end) = part::reference_words(doc, instance, facts);
    ui.weak(face_edge);
    ui.weak(end);
}

/// Why the stock warning is there, in a row under it: a warning nobody can act on is just a red
/// mark, and this used to be on hover alone.
fn stock_trouble_row(ui: &mut egui::Ui, facts: &part::Facts) {
    let Some(reason) = part::stock_trouble(facts) else { return };
    ui.label(String::new());
    ui.weak(reason);
    ui.end_row();
}

/// What has been done to the part and what can be done with it: its joints, its profiles, and
/// the offer to give it sizes that can be changed.
fn work(ui: &mut egui::Ui, doc: &mut Document, instance: InstanceId) {
    crate::joinery::part_joints(ui, doc, instance);
    crate::profile::part_profiles(ui, doc, instance);
    crate::parametric::offer(ui, doc, instance);
}
