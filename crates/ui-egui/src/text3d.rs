//! Tools > 3D Text: the words, how tall, how thick and which way they line up, then Place.
//!
//! SketchUp's is a dialog box with a Place button, and Place is where it hands over to the Move
//! tool -- which is what happens here too ([`woodsketch_tools::Tools::place_text_3d`]), so a
//! name lands where it is wanted and Esc takes it away again. The window closes on Place for
//! the same reason SketchUp's does: what comes next is a click in the drawing.
//!
//! The font is the one the app draws with ([`crate::fonts::LETTERS`]), rather than a list of
//! what is installed on the machine: reading the system's fonts means another dependency and a
//! different answer on every computer, and a drawing holds the letters as geometry, so the font
//! it was made with is not something the file can go looking for later.

use eframe::egui;
use egui_phosphor::regular as ph;
use woodsketch_doc::Document;
use woodsketch_doc::text3d::{Align, Style};
use woodsketch_doc::units::{format_length, parse_length};
use woodsketch_i18n::t;
use woodsketch_tools::Tools;

#[derive(Default)]
pub struct TextWindow {
    pub open: bool,
    words: String,
    /// Typed, not a number, so a height can be written the way it is spoken: `1 1/2"`, `38mm`.
    height: String,
    thickness: String,
    align: Align,
    trouble: Option<String>,
}

impl TextWindow {
    /// Open it, filling in the sizes in the drawing's units the first time.
    pub fn start(&mut self) {
        if self.height.trim().is_empty() {
            let standing = Style::default();
            self.height = format_length(standing.height);
            self.thickness = format_length(standing.thickness);
        }
        self.trouble = None;
        self.open = true;
    }

    pub fn show(&mut self, ctx: &egui::Context, doc: &mut Document, tools: &mut Tools) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new(format!("{} {}", ph::TEXT_AA, t!("text3d-title")))
            .id(egui::Id::unique("text_3d"))
            .open(&mut open)
            .default_width(320.0)
            .resizable(false)
            .show(ctx, |ui| self.body(ui, doc, tools));
        self.open = open;
    }

    fn body(&mut self, ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
        let named_0 = ui.label(t!("text3d-words"));
        ui.add(egui::TextEdit::singleline(&mut self.words).hint_text(t!("text3d-words-hint")).desired_width(f32::INFINITY)).labelled_by(named_0.id);
        ui.add_space(6.0);
        egui::Grid::new("text_3d_sizes").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            let named_1 = ui.label(t!("text3d-height"));
            ui.add(egui::TextEdit::singleline(&mut self.height).desired_width(90.0)).labelled_by(named_1.id);
            ui.end_row();
            let named_2 = ui.label(t!("text3d-thickness"));
            ui.add(egui::TextEdit::singleline(&mut self.thickness).desired_width(90.0)).labelled_by(named_2.id).on_hover_text(t!("text3d-thickness-hint"));
            ui.end_row();
            ui.label(t!("text3d-align"));
            ui.horizontal(|ui| {
                for align in Align::ALL {
                    if ui.selectable_label(self.align == align, align_name(align)).clicked() {
                        self.align = align;
                    }
                }
            });
            ui.end_row();
        });
        ui.add_space(8.0);
        let style = self.style();
        let place = ui.add_enabled(style.is_some(), egui::Button::new(format!("{} {}", ph::CURSOR_CLICK, t!("text3d-place"))));
        if place.on_hover_text(t!("text3d-place-hint")).clicked()
            && let Some(style) = style
        {
            match tools.place_text_3d(doc, crate::fonts::LETTERS, self.words.trim(), &style) {
                Ok(()) => {
                    self.trouble = None;
                    self.open = false;
                }
                Err(why) => self.trouble = Some(why),
            }
        }
        if let Some(trouble) = &self.trouble {
            ui.add_space(4.0);
            ui.colored_label(ui.visuals().warn_fg_color, trouble);
        }
    }

    /// What was typed, or `None` while it isn't a thing that can be built.
    fn style(&self) -> Option<Style> {
        let height = parse_length(self.height.trim()).ok()?;
        let thickness = if self.thickness.trim().is_empty() { 0.0 } else { parse_length(self.thickness.trim()).ok()? };
        (!self.words.trim().is_empty() && height > 0.0 && thickness >= 0.0).then_some(Style { height, thickness, align: self.align })
    }
}

/// The names are in a `match` rather than on `Align` itself: `doc` says nothing on screen.
fn align_name(align: Align) -> String {
    match align {
        Align::Left => t!("text3d-align-left"),
        Align::Center => t!("text3d-align-center"),
        Align::Right => t!("text3d-align-right"),
    }
}
