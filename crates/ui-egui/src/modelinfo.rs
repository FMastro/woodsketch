//! Window > Model Info: what the drawing is made of, and Purge Unused.
//!
//! SketchUp keeps Purge Unused in Model Info > Statistics rather than on a menu, and the counts
//! beside it are the point of putting it there: they are how you see what the purge took, and
//! how you notice there is anything to take. An imported model brings in hundreds of unused
//! definitions and nothing else in the window would ever mention them.

use egui_phosphor::regular as ph;
use woodsketch_doc::Document;
use woodsketch_i18n::t;
use woodsketch_tools::Tools;

#[derive(Default)]
pub struct ModelInfoWindow {
    pub open: bool,
    /// What the last purge took, kept until the window is closed so it can be read.
    purged: Option<woodsketch_doc::Purged>,
}

impl ModelInfoWindow {
    pub fn show(&mut self, ctx: &egui::Context, doc: &mut Document, tools: &mut Tools) {
        if !self.open {
            self.purged = None;
            return;
        }
        let mut open = self.open;
        egui::Window::new(format!("{} {}", ph::INFO, t!("modelinfo-title")))
            .id(egui::Id::unique("model_info"))
            .open(&mut open)
            .default_size([380.0, 340.0])
            .resizable(true)
            .show(ctx, |ui| self.body(ui, doc, tools));
        self.open = open;
    }

    fn body(&mut self, ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
        ui.heading(t!("modelinfo-statistics"));
        ui.add_space(4.0);
        let stats = doc.scene().statistics();
        egui::Grid::new("model_info_statistics").num_columns(2).striped(true).show(ui, |ui| {
            for (label, n) in [
                (t!("modelinfo-edges"), stats.edges),
                (t!("modelinfo-faces"), stats.faces),
                (t!("modelinfo-groups"), stats.groups),
                (t!("modelinfo-components"), stats.components),
                (t!("modelinfo-placements"), stats.placements),
                (t!("modelinfo-materials"), stats.materials),
                (t!("modelinfo-tags"), stats.tags),
                (t!("modelinfo-guides"), stats.guides),
            ] {
                ui.label(label);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.monospace(n.to_string()));
                ui.end_row();
            }
        });
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        if ui.button(format!("{} {}", ph::BROOM, t!("modelinfo-purge"))).on_hover_text(t!("modelinfo-purge-hint")).clicked() {
            self.purged = Some(tools.purge_unused(doc));
        }
        // Said rather than left to be guessed at: on a tidy drawing the button looks broken
        // otherwise, which is the complaint SketchUp's own has.
        if let Some(purged) = self.purged {
            ui.add_space(4.0);
            if purged.is_empty() {
                ui.weak(t!("modelinfo-purged-nothing"));
            } else {
                ui.weak(t!(
                    "modelinfo-purged",
                    "definitions" => purged.definitions,
                    "materials" => purged.materials,
                    "tags" => purged.tags
                ));
            }
        }
    }
}
