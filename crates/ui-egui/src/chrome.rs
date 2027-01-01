//! The window around the viewport, laid out the way SketchUp users expect on Windows: a menu
//! bar, a toolbar of standard and view buttons, the two-column Large Tool Set down the left,
//! the Default Tray of panels on the right (`crate::tray`), and the status bar with the
//! Measurements box at the bottom right.

use eframe::egui;
use egui_phosphor::regular as ph;
use woodsketch_doc::DefinitionKind;
use woodsketch_doc::export::ExportUnits;
use woodsketch_tools::{ToolId, Tools};
use woodsketch_view::StandardView;

use woodsketch_i18n::t;

use crate::tray::{self, Panel, Shows};
use crate::{WoodSketchApp, files, icons, outliner, tags};

const BUTTON_SIZE: f32 = 32.0;

/// The Large Tool Set, two columns, grouped as in SketchUp.
const TOOL_SET: &[&[ToolId]] = &[
    &[ToolId::Select, ToolId::Eraser, ToolId::PaintBucket],
    &[
        ToolId::Line,
        ToolId::Arc,
        ToolId::CenterArc,
        ToolId::ThreePointArc,
        ToolId::Pie,
        ToolId::Rectangle,
        ToolId::RotatedRectangle,
        ToolId::Circle,
        ToolId::Polygon,
        ToolId::Board,
    ],
    &[ToolId::PushPull, ToolId::Move, ToolId::Rotate, ToolId::Scale, ToolId::Offset],
    &[ToolId::TapeMeasure, ToolId::Protractor, ToolId::Dimension, ToolId::Text, ToolId::Axes],
    &[ToolId::Orbit, ToolId::Pan, ToolId::Zoom, ToolId::ZoomWindow, ToolId::FieldOfView, ToolId::PositionCamera, ToolId::LookAround, ToolId::Walk],
];

const VIEWS: [StandardView; 4] = [StandardView::Iso, StandardView::Top, StandardView::Front, StandardView::Right];

/// What Flip Along's three directions are called. A match for the same reason as [`view_name`].
pub fn axis_name(axis: usize) -> String {
    match axis {
        0 => t!("edit-flip-red"),
        1 => t!("edit-flip-green"),
        _ => t!("edit-flip-blue"),
    }
}

/// What a standard view is called. A match rather than a string beside each view, so every key
/// stays a literal where `t!` can see it and the test that checks the catalog can find it.
fn view_name(view: StandardView) -> String {
    match view {
        StandardView::Iso => t!("camera-view-iso"),
        StandardView::Top => t!("camera-view-top"),
        StandardView::Front => t!("camera-view-front"),
        StandardView::Right => t!("camera-view-right"),
    }
}

/// A light theme in the spirit of SketchUp's Windows interface: pale grey chrome, white fields,
/// a soft blue selection.
pub fn visuals(dark: bool) -> egui::Visuals {
    if dark {
        // Dark mode: soft charcoal panels (not black), the same blue selection, dimmed.
        let mut v = egui::Visuals::dark();
        v.panel_fill = egui::Color32::from_gray(36);
        v.window_fill = egui::Color32::from_gray(42);
        v.extreme_bg_color = egui::Color32::from_gray(24);
        v.faint_bg_color = egui::Color32::from_gray(46);
        v.selection.bg_fill = egui::Color32::from_rgb(38, 72, 110);
        v.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(140, 190, 240));
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(64));
        return v;
    }
    let mut v = egui::Visuals::light();
    v.panel_fill = egui::Color32::from_gray(240);
    v.window_fill = egui::Color32::from_gray(248);
    v.extreme_bg_color = egui::Color32::WHITE;
    v.faint_bg_color = egui::Color32::from_gray(232);
    v.selection.bg_fill = egui::Color32::from_rgb(204, 228, 247);
    v.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0, 84, 153));
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(210));
    v
}

/// The fill behind a tray panel's header bar, a shade off the tray itself so the column reads as
/// panels rather than as one long list. Here, beside [`visuals`], because it belongs to the theme
/// and both themes have to answer for it.
pub fn panel_header_fill(visuals: &egui::Visuals) -> egui::Color32 {
    if visuals.dark_mode { egui::Color32::from_gray(58) } else { egui::Color32::from_gray(221) }
}

/// A box to narrow a long list with: a magnifier, the text, and a ✕ to clear it, inside a field
/// of its own on the input colour.
///
/// Drawn as chrome rather than as content on purpose. A bare `TextEdit` sitting above a list
/// reads as the first row of it, which is what the Materials panel looked like when it got one
/// (reported from the app). The frame, the magnifier and the background are what say "this is
/// the thing that filters what's below", the way SketchUp's browsers put their search in a strip
/// of their own.
///
/// Shared by the Tags and Materials panels so the two can't drift apart.
/// How many choices before a drop-down is worth a box to narrow it. The same number the Tags
/// and Materials panels use to earn their own filter bars.
pub const FEW: usize = 6;

/// What a [`picker`] says: the filter box's hint and its tooltip, and what to say when nothing
/// matches. One thing rather than three arguments, since they are one voice.
pub struct Words<'a> {
    /// What the drop-down is, for a screen reader: it has no visible label of its own.
    pub name: &'a str,
    pub hint: &'a str,
    pub tip: &'a str,
    pub nothing: &'a dyn Fn(&str) -> String,
}

/// A drop-down narrowed by typing. Past [`FEW`] choices, scrolling to find the one you want is
/// the slow way round (reported from the app for tags, and the materials list has the same
/// problem), so the list opens with a filter box at the top that already holds the keyboard:
/// type a few letters and only what matches is left, and `Enter` takes the first of them.
/// Returns what was picked, if anything.
///
/// Two things the shape forces. The popup must be [`egui::PopupCloseBehavior::CloseOnClickOutside`],
/// since by default a click anywhere inside closes it and clicking into the filter box would
/// count as choosing something; so picking closes it by hand. And what was typed is thrown away
/// as soon as the list shuts -- `show_ui` answers `inner: None` once it is closed, which is the
/// signal -- so it never opens still filtered from last time.
pub fn picker<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    salt: &'static str,
    shown: String,
    current: Option<&T>,
    choices: &[(T, String)],
    says: &Words<'_>,
) -> Option<T> {
    let typed = egui::Id::unique(("picker_filter", salt));
    let narrow = choices.len() > FEW;
    let mut picked = None;
    let list = egui::ComboBox::from_id_salt(salt).selected_text(shown).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        let (mut filter, held) = ui.data(|d| d.get_temp::<(String, bool)>(typed)).unwrap_or_default();
        if narrow {
            let field = filter_bar(ui, &mut filter, says.hint).on_hover_text(says.tip);
            // Just type: the box takes the keyboard the moment the list opens.
            if !held {
                field.request_focus();
            }
            ui.data_mut(|d| d.insert_temp(typed, (filter.clone(), true)));
        }
        let wanted = filter.trim().to_lowercase();
        let matching: Vec<&(T, String)> = choices.iter().filter(|(_, name)| name.to_lowercase().contains(&wanted)).collect();
        // Enter takes the first one left standing, so a choice can be made without the mouse.
        if !wanted.is_empty()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && let Some((value, _)) = matching.first()
        {
            picked = Some(value.clone());
            ui.close();
        }
        for (value, name) in &matching {
            if ui.selectable_label(current == Some(value), name).clicked() {
                picked = Some(value.clone());
                ui.close();
            }
        }
        if matching.is_empty() {
            ui.weak((says.nothing)(filter.trim()));
        }
    });
    list.response.accessible_name(says.name);
    if list.inner.is_none() {
        ui.data_mut(|d| d.remove::<(String, bool)>(typed));
    }
    picked
}

pub fn filter_bar(ui: &mut egui::Ui, text: &mut String, hint: &str) -> egui::Response {
    let visuals = ui.visuals();
    let field = egui::Frame::new()
        .fill(visuals.extreme_bg_color)
        .stroke(visuals.widgets.noninteractive.bg_stroke)
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(5, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add(egui::Label::new(egui::RichText::new(ph::MAGNIFYING_GLASS).weak()).selectable(false));
                // The ✕ keeps its room whether or not it is there, so the field doesn't resize
                // under the cursor as the first letter is typed.
                let room = (ui.available_width() - 20.0).max(40.0);
                let field = ui.add(egui::TextEdit::singleline(text).hint_text(hint).desired_width(room).frame(egui::Frame::NONE));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if text.is_empty() {
                        ui.add_space(14.0);
                    } else if ui.add(egui::Button::new(ph::X).frame(false)).on_hover_text(t!("filter-clear")).clicked() {
                        text.clear();
                    }
                });
                field
            })
            .inner
        })
        .inner;
    ui.add_space(2.0);
    field
}

/// View > Theme's choices: the preference, its name, and how it's saved.
pub const THEMES: [(egui::ThemePreference, &str); 3] =
    [(egui::ThemePreference::Light, "light"), (egui::ThemePreference::Dark, "dark"), (egui::ThemePreference::System, "system")];

/// Which language the app speaks. Only shown once there is a choice: with English alone it would
/// be a menu with one answer, and it appears by itself the day a translation is added. The choice
/// is written to the settings by `WoodSketchApp::save`, which reads it back from here.
fn language_menu(ui: &mut egui::Ui) {
    if woodsketch_i18n::languages().count() < 2 {
        return;
    }
    ui.menu_button(t!("view-language"), |ui| {
        let current = woodsketch_i18n::language();
        for (tag, endonym) in woodsketch_i18n::languages() {
            // Each named in its own language, so a reader looking for theirs recognises it
            // without being able to read the one it would otherwise be listed under.
            if ui.radio(current == tag, endonym).on_hover_text(t!("view-language-hint")).clicked() {
                woodsketch_i18n::set_language(tag);
                ui.close();
            }
        }
    });
}

/// What a theme is called on screen, by the same reasoning as `view_name`.
/// What View > Units calls each one. `Units::name()` is the English name and stays that way: it
/// goes into an OBJ's header, a CNC file's title and the system block of a problem report, which
/// are read by programs and by whoever the report reaches. This is the one that is read off a menu.
fn unit_name(units: woodsketch_doc::units::Units) -> String {
    use woodsketch_doc::units::Units;
    match units {
        Units::Inches => t!("view-units-inches"),
        Units::FeetInches => t!("view-units-feet-inches"),
        Units::Millimeters => t!("view-units-millimeters"),
    }
}

fn theme_name(theme: egui::ThemePreference) -> String {
    match theme {
        egui::ThemePreference::Light => t!("view-theme-light"),
        egui::ThemePreference::Dark => t!("view-theme-dark"),
        egui::ThemePreference::System => t!("view-theme-system"),
    }
}

impl WoodSketchApp {
    pub(crate) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("menu bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                self.file_menu(ui);
                // On the Start page, only File and Help mean anything. The rest act on the
                // drawing underneath, which nobody can see from here: undoing, painting or
                // zooming something out of sight is not a thing anyone meant to do, and a menu
                // whose items appear to do nothing reads as a broken program.
                if self.start.open {
                    self.help_menu(ui);
                    return;
                }
                self.edit_menu(ui);
                self.view_menu(ui);
                self.camera_menu(ui);
                tool_menu(
                    ui,
                    &mut self.tools,
                    &t!("menu-draw"),
                    &[
                        ToolId::Line,
                        ToolId::Arc,
                        ToolId::CenterArc,
                        ToolId::ThreePointArc,
                        ToolId::Pie,
                        ToolId::Rectangle,
                        ToolId::RotatedRectangle,
                        ToolId::Circle,
                        ToolId::Polygon,
                        ToolId::Board,
                    ],
                );
                self.tools_menu(ui);
                self.window_menu(ui);
                self.help_menu(ui);
            });
        });
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.menu_button(t!("menu-file"), |ui| {
            if ui.button(t!("file-start-page")).on_hover_text(t!("file-start-page-hint")).clicked() {
                ui.close();
                self.show_start_page();
            }
            ui.separator();
            if ui.add(egui::Button::new(t!("file-new")).shortcut_text("Ctrl+N")).clicked() {
                ui.close();
                self.request(&ctx, files::Discard::New);
            }
            if ui.add(egui::Button::new(t!("file-open")).shortcut_text("Ctrl+O")).clicked() {
                ui.close();
                self.request(&ctx, files::Discard::Open);
            }
            ui.add_enabled_ui(!self.recent.is_empty(), |ui| {
                ui.menu_button(t!("file-open-recent"), |ui| {
                    let mut open = None;
                    for (i, path) in self.recent.iter().enumerate() {
                        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                        if ui.button(format!("{} {name}", i + 1)).on_hover_text(path.display().to_string()).clicked() {
                            open = Some(i);
                        }
                    }
                    if let Some(i) = open {
                        ui.close();
                        self.request(&ctx, files::Discard::OpenRecent(i));
                    }
                });
            });
            ui.separator();
            if ui.add(egui::Button::new(t!("file-save")).shortcut_text("Ctrl+S")).clicked() {
                ui.close();
                self.save(&ui.ctx().clone(), false);
            }
            if ui.add(egui::Button::new(t!("file-save-as")).shortcut_text("Ctrl+Shift+S")).clicked() {
                ui.close();
                self.save(&ui.ctx().clone(), true);
            }
            ui.separator();
            if ui.button(t!("file-import-skp")).on_hover_text(t!("file-import-skp-hint")).clicked() {
                ui.close();
                if let Some(path) = files::import_dialog(&ui.ctx().clone(), self.files.path.as_deref())
                    && let Err(e) = self.import_sketchup(&path)
                {
                    self.files.show_error(e);
                }
            }
            if ui.button(t!("file-import-obj")).on_hover_text(t!("file-import-obj-hint")).clicked() {
                ui.close();
                if let Some(path) = files::obj_dialog(&ui.ctx().clone(), self.files.path.as_deref())
                    && let Err(e) = self.import_obj(&path)
                {
                    self.files.show_error(e);
                }
            }
            if ui.button(t!("file-import-dxf")).on_hover_text(t!("file-import-dxf-hint")).clicked() {
                ui.close();
                if let Some(path) = files::dxf_dialog(&ui.ctx().clone(), self.files.path.as_deref())
                    && let Err(e) = self.import_dxf(&path)
                {
                    self.files.show_error(e);
                }
            }
            if ui.button(t!("file-import-image")).on_hover_text(t!("file-import-image-hint")).clicked() {
                ui.close();
                if let Some(path) = files::picture_dialog(&ui.ctx().clone(), self.files.path.as_deref())
                    && let Err(e) = self.import_reference_image(&path)
                {
                    self.files.show_error(e);
                }
            }
            if ui.button(t!("file-print-build-sheets")).on_hover_text(t!("file-print-build-sheets-hint")).clicked() {
                ui.close();
                self.cut_list.export_build_sheets(&ui.ctx().clone(), &self.doc);
            }
            ui.menu_button(t!("file-export"), |ui| {
                // Built here rather than as a const, so each label is a `t!` the catalog test
                // can see, and so the menu is in the language being spoken now.
                let formats = [
                    (t!("file-export-obj"), files::ExportFormat::Obj, t!("file-export-obj-hint")),
                    (t!("file-export-stl"), files::ExportFormat::Stl, t!("file-export-stl-hint")),
                    (t!("file-export-dxf"), files::ExportFormat::Dxf, t!("file-export-dxf-hint")),
                    (t!("file-export-svg"), files::ExportFormat::Svg, t!("file-export-svg-hint")),
                ];
                for (label, format, hint) in formats {
                    if format == files::ExportFormat::Dxf {
                        ui.separator();
                    }
                    if ui.button(label).on_hover_text(hint).clicked() {
                        ui.close();
                        if let Some(path) = files::export_dialog(&ui.ctx().clone(), self.files.path.as_deref(), format)
                            && let Err(error) = self.export_to(&path, format)
                        {
                            self.files.show_error(error);
                        }
                    }
                }
                ui.separator();
                ui.label(t!("file-export-units"));
                ui.radio_value(&mut self.export_units, ExportUnits::Inches, t!("file-export-inches"));
                ui.radio_value(&mut self.export_units, ExportUnits::Millimeters, t!("file-export-millimeters"));
            });
            ui.separator();
            if ui.button(t!("file-exit")).clicked() {
                ui.close();
                self.request(&ctx, files::Discard::Close);
            }
        });
    }

    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(t!("menu-edit"), |ui| {
            if ui.add(egui::Button::new(t!("edit-undo")).shortcut_text("Ctrl+Z")).clicked() {
                ui.close();
                self.undo();
            }
            if ui.add(egui::Button::new(t!("edit-redo")).shortcut_text("Ctrl+Y")).clicked() {
                ui.close();
                self.redo();
            }
            ui.separator();
            let selected = !self.doc.selection().is_empty();
            if ui.add_enabled(selected, egui::Button::new(t!("edit-cut")).shortcut_text("Ctrl+X")).clicked() {
                ui.close();
                self.tools.cut(&mut self.doc);
                crate::keys::note_copy(ui.ctx(), &self.tools);
            }
            if ui.add_enabled(selected, egui::Button::new(t!("edit-copy")).shortcut_text("Ctrl+C")).clicked() {
                ui.close();
                self.tools.copy(&self.doc);
                crate::keys::note_copy(ui.ctx(), &self.tools);
            }
            let can_paste = self.tools.can_paste();
            if ui.add_enabled(can_paste, egui::Button::new(t!("edit-paste")).shortcut_text("Ctrl+V")).on_hover_text(t!("edit-paste-hint")).clicked() {
                ui.close();
                self.tools.paste(&mut self.doc);
            }
            if ui.add_enabled(can_paste, egui::Button::new(t!("edit-paste-in-place")).shortcut_text("Ctrl+Shift+V")).clicked() {
                ui.close();
                self.tools.paste_in_place(&mut self.doc);
            }
            if ui.add_enabled(selected, egui::Button::new(t!("edit-duplicate")).shortcut_text("Ctrl+D")).on_hover_text(t!("edit-duplicate-hint")).clicked() {
                ui.close();
                self.tools.duplicate(&mut self.doc);
            }
            ui.separator();
            if ui.add(egui::Button::new(t!("edit-delete")).shortcut_text("Delete")).clicked() {
                ui.close();
                self.tools.cancel();
                self.doc.erase_selection();
            }
            if ui.button(t!("edit-delete-guides")).clicked() {
                ui.close();
                self.tools.delete_guides(&mut self.doc);
            }
            ui.separator();
            if ui.add(egui::Button::new(t!("edit-select-all")).shortcut_text("Ctrl+A")).clicked() {
                ui.close();
                self.doc.select_all();
            }
            if ui.button(t!("edit-select-none")).clicked() {
                ui.close();
                self.doc.selection_mut().clear();
            }
            // SketchUp's Edit > Invert Selection, native since 2019.2 and bound to Ctrl+Shift+I
            // there. The other half of selecting by tag: "everything but this".
            if ui.add(egui::Button::new(t!("edit-invert-selection")).shortcut_text("Ctrl+Shift+I")).on_hover_text(t!("edit-invert-selection-hint")).clicked() {
                ui.close();
                self.tools.invert_selection(&mut self.doc);
            }
            ui.separator();
            // SketchUp's Hide turns into Unhide when what is selected is already hidden, rather
            // than offering both: one object is either in the way or it isn't.
            if self.doc.selection_hidden() {
                if ui.button(t!("edit-unhide")).on_hover_text(t!("edit-unhide-hint")).clicked() {
                    ui.close();
                    self.tools.unhide_selection(&mut self.doc);
                }
            } else if ui.add_enabled(selected, egui::Button::new(t!("edit-hide"))).on_hover_text(t!("edit-hide-hint")).clicked() {
                ui.close();
                self.tools.hide_selection(&mut self.doc);
            }
            if ui.add_enabled(self.doc.anything_hidden(), egui::Button::new(t!("edit-unhide-all"))).on_hover_text(t!("edit-unhide-all-hint")).clicked() {
                ui.close();
                self.tools.unhide_all(&mut self.doc);
            }
            // Lock turns into Unlock the same way, which is what SketchUp's item does.
            if self.doc.selection_locked() {
                if ui.button(t!("edit-unlock")).on_hover_text(t!("edit-unlock-hint")).clicked() {
                    ui.close();
                    self.tools.unlock_selection(&mut self.doc);
                }
            } else if ui.add_enabled(selected, egui::Button::new(t!("edit-lock"))).on_hover_text(t!("edit-lock-hint")).clicked() {
                ui.close();
                self.tools.lock_selection(&mut self.doc);
            }
            ui.separator();
            if ui.add(egui::Button::new(t!("edit-make-group")).shortcut_text("Ctrl+G")).clicked() {
                ui.close();
                self.tools.make_group(&mut self.doc, DefinitionKind::Group);
            }
            if ui.add(egui::Button::new(t!("edit-make-component")).shortcut_text("G")).clicked() {
                ui.close();
                self.tools.make_group(&mut self.doc, DefinitionKind::Component);
            }
            if ui.button(t!("edit-explode")).clicked() {
                ui.close();
                self.tools.explode(&mut self.doc);
            }
            ui.separator();
            ui.add_enabled_ui(selected, |ui| {
                ui.menu_button(t!("edit-flip-along"), |ui| {
                    for axis in 0..3 {
                        if ui.button(axis_name(axis)).on_hover_text(t!("edit-flip-along-hint")).clicked() {
                            ui.close();
                            self.tools.flip(&mut self.doc, axis);
                        }
                    }
                })
                .response
                .on_hover_text(t!("edit-flip-along-hint"));
            });
        });
    }

    fn view_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(t!("menu-view"), |ui| {
            ui.checkbox(&mut self.viewport.show_grid, t!("view-grid"));
            // The switch alone, as SketchUp has it in View; everything else about the sun is in
            // the panel, which this opens with it so the date and time are to hand the first
            // time anybody turns shadows on and finds them pointing the wrong way.
            let mut shadows = self.doc.shadows();
            if ui.checkbox(&mut shadows.shown, t!("view-shadows")).on_hover_text(t!("view-shadows-hint")).changed() {
                self.doc.set_shadows(shadows);
                if shadows.shown {
                    self.panels.set(Panel::Shadows, Shows::Always);
                    self.show_tray = true;
                }
            }
            ui.checkbox(&mut self.viewport.show_movement, t!("view-wood-movement")).on_hover_text(t!("view-wood-movement-hint"));
            ui.menu_button(t!("view-theme"), |ui| {
                let current = ui.ctx().options(|o| o.theme_preference);
                for (theme, _) in THEMES {
                    if ui.radio(current == theme, theme_name(theme)).on_hover_text(t!("view-theme-hint")).clicked() {
                        ui.ctx().set_theme(theme);
                        ui.close();
                    }
                }
            });
            ui.menu_button(t!("view-units"), |ui| {
                use woodsketch_doc::units::Units;
                let current = self.doc.units();
                for choice in Units::ALL {
                    if ui.radio(current == choice, unit_name(choice)).on_hover_text(t!("view-units-hint")).clicked() {
                        self.doc.set_units(choice);
                        ui.close();
                    }
                }
            });
            let mut ghosts = self.doc.hidden_objects_shown();
            if ui.checkbox(&mut ghosts, t!("view-hidden-objects")).on_hover_text(t!("view-hidden-objects-hint")).changed() {
                self.doc.show_hidden_objects(ghosts);
            }
            let mut guides = !self.doc.scene().guides_hidden;
            if ui.checkbox(&mut guides, t!("view-guides")).on_hover_text(t!("view-guides-hint")).changed() {
                self.doc.set_guides_hidden(!guides);
            }
            let mut dimensions = !self.doc.scene().dimensions_hidden;
            if ui.checkbox(&mut dimensions, t!("view-dimensions")).on_hover_text(t!("view-dimensions-hint")).changed() {
                self.doc.set_dimensions_hidden(!dimensions);
            }
            let mut text = !self.doc.scene().text_hidden;
            if ui.checkbox(&mut text, t!("view-text")).on_hover_text(t!("view-text-hint")).changed() {
                self.doc.set_text_hidden(!text);
            }
            language_menu(ui);
        });
    }

    /// Camera, in SketchUp's own order: where you have been, then the fixed views, then the
    /// tools that move the view, then the ones that stand you in the drawing.
    fn camera_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(t!("menu-camera"), |ui| {
            // Greyed rather than hidden at the ends of the line, as Undo and Redo are: a
            // reflex reaches for where the item was, and an item that moves is worse than one
            // that is there and says it can do nothing.
            let back = egui::Button::new(t!("camera-previous"));
            if ui.add_enabled(self.viewport.can_go_back(), back).on_hover_text(t!("camera-previous-hint")).clicked() {
                ui.close();
                self.viewport.previous_view();
            }
            let forward = egui::Button::new(t!("camera-next"));
            if ui.add_enabled(self.viewport.can_go_forward(), forward).on_hover_text(t!("camera-next-hint")).clicked() {
                ui.close();
                self.viewport.next_view();
            }
            ui.separator();
            ui.menu_button(t!("camera-standard-views"), |ui| {
                for view in VIEWS {
                    if ui.button(view_name(view)).clicked() {
                        ui.close();
                        self.viewport.camera.set_view(view);
                    }
                }
            });
            ui.separator();
            for tool in [ToolId::Orbit, ToolId::Pan, ToolId::Zoom, ToolId::FieldOfView, ToolId::ZoomWindow] {
                tool_item(ui, &mut self.tools, tool);
            }
            if ui.add(egui::Button::new(t!("camera-zoom-extents")).shortcut_text("Shift+Z")).clicked() {
                ui.close();
                self.viewport.request_zoom_extents();
            }
            ui.separator();
            for tool in [ToolId::PositionCamera, ToolId::Walk, ToolId::LookAround] {
                tool_item(ui, &mut self.tools, tool);
            }
        });
    }

    fn tools_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(t!("menu-tools"), |ui| {
            for tool in [ToolId::Select, ToolId::Eraser, ToolId::PaintBucket] {
                tool_item(ui, &mut self.tools, tool);
            }
            ui.separator();
            for tool in [ToolId::Move, ToolId::Rotate, ToolId::Scale, ToolId::PushPull, ToolId::Offset] {
                tool_item(ui, &mut self.tools, tool);
            }
            ui.separator();
            tool_item(ui, &mut self.tools, ToolId::TapeMeasure);
            tool_item(ui, &mut self.tools, ToolId::Protractor);
            tool_item(ui, &mut self.tools, ToolId::Dimension);
            tool_item(ui, &mut self.tools, ToolId::Text);
            tool_item(ui, &mut self.tools, ToolId::Axes);
            if ui.button(t!("tools-axes-reset")).on_hover_text(t!("tools-axes-reset-hint")).clicked() {
                ui.close();
                self.tools.reset_axes(&mut self.doc);
            }
            if ui.button(t!("tools-3d-text")).on_hover_text(t!("tools-3d-text-hint")).clicked() {
                ui.close();
                self.text_3d.start();
            }
            ui.separator();
            if ui.button(t!("tools-cut-list")).clicked() {
                ui.close();
                self.cut_list.open = true;
            }
        });
    }

    /// Window: the tray and its panels (as SketchUp keeps them, under the tray's own name), and
    /// the Cut List window.
    fn window_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(t!("menu-window"), |ui| {
            ui.menu_button(t!("window-default-tray"), |ui| {
                ui.checkbox(&mut self.show_tray, t!("window-show-tray")).on_hover_text(t!("window-show-tray-hint"));
                ui.separator();
                for panel in Panel::ALL {
                    let mut on = self.panels.showing(panel, self.panel_applies(panel));
                    if ui.checkbox(&mut on, panel.name()).changed() {
                        self.panels.set(panel, if on { Shows::Always } else { Shows::Never });
                        // A panel asked for while the tray is hidden means the tray, too.
                        self.show_tray |= on;
                    }
                }
                ui.separator();
                if ui.button(t!("window-panels-show-all")).clicked() {
                    self.panels.set_all(Shows::Always);
                    self.show_tray = true;
                }
                if ui.button(t!("window-panels-hide-all")).clicked() {
                    self.panels.set_all(Shows::Never);
                }
                if ui.button(t!("window-panels-automatic")).on_hover_text(t!("window-panels-automatic-hint")).clicked() {
                    self.panels.set_all(Shows::Auto);
                    self.show_tray = true;
                }
            });
            ui.checkbox(&mut self.cut_list.open, t!("window-cut-list"));
            ui.checkbox(&mut self.model_info.open, t!("window-model-info"));
        });
    }

    fn help_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(t!("menu-help"), |ui| {
            if ui.button(t!("help-user-guide")).on_hover_text(t!("help-user-guide-hint")).clicked() {
                ui.close();
                ui.ctx().open_url(egui::OpenUrl::new_tab(crate::help::BASE));
            }
            ui.separator();
            if ui.button(t!("help-check-for-updates")).clicked() {
                ui.close();
                self.check_for_updates();
            }
            ui.checkbox(&mut self.check_updates, t!("help-check-at-startup")).on_hover_text(t!("help-check-at-startup-hint"));
            ui.separator();
            if ui.button(t!("help-whats-new")).on_hover_text(t!("help-whats-new-hint")).clicked() {
                ui.close();
                self.read_the_changes();
            }
            if ui.button(t!("help-release-notes")).on_hover_text(t!("help-release-notes-hint")).clicked() {
                ui.close();
                ui.ctx().open_url(egui::OpenUrl::new_tab(crate::updates::RELEASES_URL));
            }
            ui.separator();
            if ui.button(t!("help-report-problem")).on_hover_text(t!("help-report-problem-hint")).clicked() {
                ui.close();
                self.feedback.start(woodsketch_doc::feedback::Kind::Problem);
            }
            if ui.button(t!("help-send-feedback")).on_hover_text(t!("help-send-feedback-hint")).clicked() {
                ui.close();
                self.feedback.start(woodsketch_doc::feedback::Kind::Idea);
            }
            ui.separator();
            if ui.button(t!("help-problems-and-ideas")).on_hover_text(t!("help-problems-and-ideas-hint")).clicked() {
                ui.close();
                ui.ctx().open_url(egui::OpenUrl::new_tab(crate::updates::ISSUES_URL));
            }
            if ui.button(t!("help-discussions")).on_hover_text(t!("help-discussions-hint")).clicked() {
                ui.close();
                ui.ctx().open_url(egui::OpenUrl::new_tab(crate::updates::DISCUSSIONS_URL));
            }
            ui.separator();
            if ui.button(t!("help-about")).clicked() {
                ui.close();
                self.show_about = true;
            }
        });
    }

    pub(crate) fn about_window(&mut self, ctx: &egui::Context) {
        // `open` holds a borrow of the flag, so What's New is asked for through a local.
        let mut show_about = self.show_about;
        let mut changes = false;
        egui::Window::new(t!("about-title")).open(&mut show_about).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(t!("about-version", "version" => crate::updates::VERSION));
                changes = ui.link(t!("about-whats-new")).clicked();
            });
            ui.label(t!("about-what-it-is"));
            ui.label(t!("about-not-affiliated"));
        });
        self.show_about = show_about;
        if changes {
            self.read_the_changes();
        }
    }

    /// What the last few updates brought, newest first. Releases are small and frequent, so one
    /// version on its own reads like nothing happened; this gathers them, each under its version,
    /// from the notes built into the app, so it works with no connection.
    pub(crate) fn changes_window(&mut self, ctx: &egui::Context) {
        if !self.show_changes {
            return;
        }
        let releases = self.changes_to_show();
        let mut open = true;
        let mut read = false;
        egui::Window::new(t!("whats-new-title")).open(&mut open).collapsible(false).default_width(520.0).default_height(440.0).show(ctx, |ui| {
            // Always the recent versions, however the window was opened: the one you just got is
            // marked "(this one)", so there is nothing a second kind of list would add.
            ui.label(t!("whats-new-recent"));
            ui.separator();
            // Leave room for the buttons below: an unbounded scroll area takes the whole
            // window and pushes them off the bottom, out of reach.
            let room = (ui.available_height() - 36.0).max(80.0);
            egui::ScrollArea::vertical().max_height(room).auto_shrink([false, false]).show(ui, |ui| {
                for release in &releases {
                    ui.horizontal(|ui| {
                        ui.heading(&release.version);
                        if release.version == crate::updates::VERSION {
                            ui.label(t!("whats-new-this-one"));
                        }
                    });
                    for note in crate::updates::notes_items(&release.notes) {
                        let job = note_line(ui, &note);
                        ui.label(job);
                    }
                    ui.add_space(10.0);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                // "Done" rather than "Close": it marks the notes read, which is why the
                // status bar stops offering them afterwards.
                read = ui.button(t!("whats-new-done")).on_hover_text(t!("whats-new-done-hint")).clicked();
                ui.hyperlink_to(t!("whats-new-every-version"), crate::updates::RELEASES_URL);
            });
        });
        if read || !open {
            self.show_changes = false;
            // Read, so the status bar needn't keep offering it.
            self.updated_from = None;
        }
    }

    /// Standard and view buttons under the menu bar.
    pub(crate) fn toolbar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let ctx = ui.ctx().clone();
                if icon_button(ui, icons::NEW, false, true, &t!("toolbar-new-hint")) {
                    self.request(&ctx, files::Discard::New);
                }
                if icon_button(ui, icons::OPEN, false, true, &t!("toolbar-open-hint")) {
                    self.request(&ctx, files::Discard::Open);
                }
                if icon_button(ui, icons::SAVE, false, true, &t!("toolbar-save-hint")) {
                    self.save(&ctx, false);
                }
                ui.separator();
                if icon_button(ui, icons::UNDO, false, true, &t!("toolbar-undo-hint")) {
                    self.undo();
                }
                if icon_button(ui, icons::REDO, false, true, &t!("toolbar-redo-hint")) {
                    self.redo();
                }
                ui.separator();
                if icon_button(ui, icons::ZOOM_EXTENTS, false, true, &t!("toolbar-zoom-extents-hint")) {
                    self.viewport.request_zoom_extents();
                }
                for view in VIEWS {
                    let name = view_name(view);
                    let label = if view == StandardView::Iso { format!("{} {name}", icons::ISO) } else { name.clone() };
                    let response = ui
                        .add(egui::Button::selectable(false, label).min_size(egui::vec2(0.0, BUTTON_SIZE)))
                        .on_hover_text(t!("camera-view-hint", "view" => name.as_str()));
                    if response.clicked() {
                        response.surrender_focus();
                        self.viewport.camera.set_view(view);
                    }
                }
                ui.separator();
                let open = self.cut_list.open;
                if icon_button(ui, icons::CUT_LIST, open, true, &t!("toolbar-cut-list-hint")) {
                    self.cut_list.open = !open;
                }
            });
        });
    }

    /// SketchUp's Large Tool Set: every tool, two to a row.
    pub(crate) fn tool_set(&mut self, ui: &mut egui::Ui) {
        // Two buttons and the gap between them, plus the panel margins.
        let width = BUTTON_SIZE * 2.0 + 2.0 + 16.0;
        egui::Panel::left("tool set").resizable(false).exact_size(width).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for (i, group) in TOOL_SET.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                for pair in group.chunks(2) {
                    ui.horizontal(|ui| {
                        for &tool in pair {
                            let hint = if tool.is_available() {
                                t!("tool-hint", "tool" => tool.name(), "key" => tool.shortcut_label())
                            } else {
                                t!("tool-hint-coming-soon", "tool" => tool.name(), "key" => tool.shortcut_label())
                            };
                            let selected = self.tools.active() == tool;
                            if icon_button(ui, icons::tool(tool), selected, tool.is_available(), &hint) {
                                self.tools.activate(tool);
                            }
                        }
                    });
                }
            }
        });
    }

    /// The one selected part, which Edge profile and Template sizes are about.
    fn selected_part(&self) -> Option<woodsketch_doc::InstanceId> {
        let part = match self.doc.selection().iter().collect::<Vec<_>>()[..] {
            [woodsketch_doc::Entity::Instance(part)] => part,
            _ => None?,
        };
        // A reference image is a picture to build over, not a part: nothing asks it for its
        // grain, its sizes or an edge profile.
        let definition = self.doc.container().instance(part)?.definition;
        self.doc.scene().definition(definition)?.image.is_none().then_some(part)
    }

    /// Whether a panel has anything to say right now, which is what [`Shows::Auto`] follows.
    fn panel_applies(&self, panel: Panel) -> bool {
        match panel {
            // Tool settings: the stock the next board is cut from.
            Panel::Board => self.tools.active() == ToolId::Board,
            Panel::Joinery => crate::joinery::selected_pair(&self.doc).is_some(),
            Panel::TemplateSizes => self.selected_part().is_some_and(|part| self.doc.template_of(part).is_some() || self.doc.parametric_of(part).is_some()),
            Panel::EdgeProfile => self.selected_part().is_some(),
            _ => true,
        }
    }

    /// SketchUp's Default Tray: a column of panels, each with a header bar that folds it and a ✕
    /// that closes it, and Window > Default Tray to bring one back. Which of them stand here is
    /// kept between runs ([`crate::tray::Tray`]).
    pub(crate) fn tray(&mut self, ui: &mut egui::Ui) {
        // A text note double-clicked: its words, in Entity Info, ready to type over. The panel is
        // asked for by name, in case it was closed -- otherwise the words would open out of sight.
        if let Some(note) = self.tools.take_edit_note() {
            self.show_tray = true;
            self.panels.set(Panel::EntityInfo, Shows::Always);
            ui.memory_mut(|m| m.request_focus(tags::note_field_id(note)));
        }
        if !self.show_tray {
            return;
        }
        let showing: Vec<Panel> = Panel::ALL.into_iter().filter(|&p| self.panels.showing(p, self.panel_applies(p))).collect();
        let part = self.selected_part();
        let pair = crate::joinery::selected_pair(&self.doc);
        let made = part.and_then(|part| self.doc.template_of(part));
        egui::Panel::right("default tray").default_size(250.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong(t!("tray-title"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let hide = ui.small_button(icons::CLOSE);
                    hide.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("tray-hide")));
                    if hide.on_hover_text(t!("tray-hide-hint")).clicked() {
                        self.show_tray = false;
                    }
                });
            });
            ui.separator();
            // The ✕ on a panel is answered after the column is drawn: the tray is being read
            // while it's drawn, and a panel that vanished mid-column would take the next one's
            // place under the cursor.
            let mut closed = None;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for panel in showing {
                    // A panel asked for with nothing to work on says what to select instead.
                    let needs = (!self.panel_applies(panel)).then(|| panel.needs()).flatten();
                    let title = match (panel, made) {
                        (Panel::TemplateSizes, Some(made)) => t!("tray-template-sizes", "template" => made.template.name()),
                        (Panel::TemplateSizes, None) => match part.and_then(|part| self.doc.instance_name(part)) {
                            Some(name) => t!("tray-template-sizes", "template" => name),
                            None => panel.name(),
                        },
                        _ => panel.name(),
                    };
                    let shut = tray::section(ui, panel, &title, |ui| {
                        if let Some(needs) = needs {
                            // Dimmed, like Entity Info's "Nothing selected.": it's the panel
                            // waiting, not something to read.
                            ui.weak(needs);
                            return;
                        }
                        match panel {
                            Panel::Board => crate::board::show(ui, &mut self.doc, &mut self.tools),
                            Panel::EntityInfo => crate::entityinfo::show(ui, &mut self.doc, &mut self.tools),
                            Panel::Joinery => {
                                if let Some(pair) = pair {
                                    crate::joinery::show(ui, &mut self.doc, pair);
                                }
                            }
                            Panel::TemplateSizes => match (part, made) {
                                (Some(part), Some(made)) => crate::template::change(ui, &mut self.doc, part, made),
                                (Some(part), None) => crate::parametric::change(ui, &mut self.doc, part),
                                _ => {}
                            },
                            Panel::EdgeProfile => {
                                if let Some(part) = part {
                                    crate::profile::show(ui, &mut self.doc, part);
                                }
                            }
                            // No Zoom Extents after making one any more: it is carried to the
                            // cursor, so it is already where you are looking.
                            Panel::Templates => crate::template::new(ui, &mut self.doc, &mut self.tools),
                            Panel::Materials => self.materials.show(ui, &mut self.doc, &mut self.tools),
                            Panel::Tags => self.tags.show(ui, &mut self.doc, &mut self.tools),
                            Panel::Outliner => outliner::show(ui, &mut self.outliner, &mut self.doc, &mut self.tools),
                            Panel::Shadows => crate::shadows::show(ui, &mut self.doc),
                        }
                    });
                    if shut {
                        closed = Some(panel);
                    }
                }
                if !Panel::ALL.into_iter().any(|p| self.panels.showing(p, self.panel_applies(p))) {
                    ui.add_space(4.0);
                    ui.label(t!("tray-no-panels"));
                }
            });
            if let Some(panel) = closed {
                self.panels.set(panel, Shows::Never);
            }
        });
    }

    /// What the status bar would be saying about an update, for the Start page, which stands in
    /// front of the status bar and so hid it: a drawing opened on a Start page left open would
    /// download an update and never offer the restart, until you happened to leave the page.
    ///
    /// Across the top rather than the bottom, because the page has no bottom bar to sit in and
    /// the restart is the one thing here worth interrupting for.
    pub(crate) fn start_update_banner(&mut self, ui: &mut egui::Ui) {
        let state = self.update_state();
        let busy = matches!(state, Some(crate::updates::UpdateState::Downloading(_) | crate::updates::UpdateState::Ready(_)));
        if !busy && !self.updated() {
            return;
        }
        egui::Panel::top("start update").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                // Just updated: the same note the status bar gives, so arriving on the Start
                // page after an update says as much as arriving in a drawing does.
                if self.updated() {
                    ui.label(format!("{} {}", egui_phosphor::regular::CHECK_CIRCLE, t!("status-updated", "version" => crate::updates::VERSION)));
                    if ui.link(t!("status-whats-new")).on_hover_text(t!("status-whats-new-hint")).clicked() {
                        self.read_the_changes();
                    }
                    if ui.small_button(egui_phosphor::regular::X).on_hover_text(t!("status-dismiss")).clicked() {
                        self.updated_from = None;
                    }
                }
                if let Some(crate::updates::UpdateState::Downloading(version)) = &state {
                    ui.label(t!("status-downloading", "version" => version.as_str()));
                    ui.add(egui::Spinner::new());
                }
                if let Some(crate::updates::UpdateState::Ready(version)) = &state {
                    let label = egui::RichText::new(format!(
                        "{} {}",
                        egui_phosphor::regular::ARROW_CIRCLE_UP,
                        t!("status-restart-to-update", "version" => version.as_str())
                    ))
                    .color(egui::Color32::WHITE)
                    .strong();
                    let restart =
                        ui.add(egui::Button::new(label).fill(egui::Color32::from_rgb(34, 139, 34))).on_hover_text(t!("status-restart-to-update-hint"));
                    if restart.clicked() {
                        let ctx = ui.ctx().clone();
                        self.restart_to_update(&ctx);
                    }
                }
            });
            ui.add_space(2.0);
        });
    }

    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    measurements_box(ui, &self.tools);
                    ui.label(self.tools.measurement_label());
                    ui.separator();
                    // Reloaded because the file changed outside (an assistant working through
                    // woodsketch-cli, a synced folder): say so briefly, so it isn't a mystery.
                    if self.reloaded_recently() {
                        ui.label(format!("{} {}", egui_phosphor::regular::ARROWS_CLOCKWISE, t!("status-reloaded"))).on_hover_text(t!("status-reloaded-hint"));
                        ui.separator();
                    }
                    // Drawing on another backend because the preferred one went wrong here: say
                    // which and why, rather than changing under someone in silence (#13).
                    if let Some((backend, failed)) = self.fell_back() {
                        let (backend, failed) = (backend.to_owned(), failed.to_owned());
                        if ui.small_button(egui_phosphor::regular::X).on_hover_text(t!("status-dismiss")).clicked() {
                            self.fell_back = None;
                        }
                        ui.label(format!(
                            "{} {}",
                            egui_phosphor::regular::MONITOR,
                            t!("status-graphics-fell-back", "backend" => backend, "failed" => failed.clone())
                        ))
                        .on_hover_text(t!("status-graphics-fell-back-hint", "failed" => failed));
                        ui.separator();
                    }
                    // Just updated: say so once, with everything the update brought.
                    if self.updated() {
                        if ui.small_button(egui_phosphor::regular::X).on_hover_text(t!("status-dismiss")).clicked() {
                            self.updated_from = None;
                        }
                        if ui.link(t!("status-whats-new")).on_hover_text(t!("status-whats-new-hint")).clicked() {
                            self.read_the_changes();
                        }
                        ui.label(format!("{} {}", egui_phosphor::regular::CHECK_CIRCLE, t!("status-updated", "version" => crate::updates::VERSION)));
                        ui.separator();
                    }
                    // A new version downloading, then downloaded: offer the restart (green, so it's seen),
                    // never force it.
                    if let Some(crate::updates::UpdateState::Downloading(version)) = self.update_state() {
                        ui.label(t!("status-downloading", "version" => version.as_str()));
                        ui.add(egui::Spinner::new());
                        ui.separator();
                    }
                    if let Some(crate::updates::UpdateState::Ready(version)) = self.update_state() {
                        let label = egui::RichText::new(format!(
                            "{} {}",
                            egui_phosphor::regular::ARROW_CIRCLE_UP,
                            t!("status-restart-to-update", "version" => version.as_str())
                        ))
                        .color(egui::Color32::WHITE)
                        .strong();
                        let restart =
                            ui.add(egui::Button::new(label).fill(egui::Color32::from_rgb(34, 139, 34))).on_hover_text(t!("status-restart-to-update-hint"));
                        if restart.clicked() {
                            let ctx = ui.ctx().clone();
                            self.restart_to_update(&ctx);
                        }
                        ui.separator();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(icons::HELP).color(egui::Color32::from_rgb(0, 102, 204)));
                        ui.add(egui::Label::new(self.tools.status()).truncate());
                    });
                });
            });
        });
    }

    fn undo(&mut self) {
        self.tools.cancel();
        self.doc.undo();
    }

    fn redo(&mut self) {
        self.tools.cancel();
        self.doc.redo();
    }
}

/// One note as a line of What's New: the bullet, the lead in the strong colour, then the rest in
/// the ordinary one, laid out together so the whole thing wraps to the window as one paragraph.
/// There is no bold typeface in the fonts the app ships, so the lead is told apart by colour,
/// which is how everything else here is emphasised.
fn note_line(ui: &egui::Ui, note: &crate::updates::Note) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    // Wrapping is the whole reason this is one laid-out line rather than labels side by side:
    // the lead and the detail are one paragraph and have to break like one.
    job.wrap.max_width = ui.available_width();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let plain = egui::TextFormat { font_id: font.clone(), color: ui.visuals().text_color(), ..Default::default() };
    let strong = egui::TextFormat { font_id: font, color: ui.visuals().strong_text_color(), ..Default::default() };
    job.append(&format!("{} ", egui_phosphor::regular::DOT_OUTLINE), 0.0, plain.clone());
    if let Some(lead) = &note.lead {
        job.append(lead, 0.0, strong);
        // The break between the two, in the ordinary colour so it reads as a gap rather than
        // as part of either one.
        if !note.rest.is_empty() {
            job.append(" - ", 0.0, plain.clone());
        }
    }
    job.append(&note.rest, 0.0, plain);
    job
}

/// A menu of tools, each with its shortcut.
fn tool_menu(ui: &mut egui::Ui, tools: &mut Tools, title: &str, list: &[ToolId]) {
    ui.menu_button(title, |ui| {
        for &tool in list {
            tool_item(ui, tools, tool);
        }
    });
}

fn tool_item(ui: &mut egui::Ui, tools: &mut Tools, tool: ToolId) {
    let button = egui::Button::new(tool.name()).shortcut_text(tool.shortcut_label());
    if ui.add_enabled(tool.is_available(), button).clicked() {
        ui.close();
        tools.activate(tool);
    }
}

/// A square icon button with a tooltip. Returns whether it was clicked.
fn icon_button(ui: &mut egui::Ui, icon: &str, selected: bool, enabled: bool, hint: &str) -> bool {
    // An empty button, the icon painted over it in two colors (its name kept for screen readers
    // and tests).
    let button = egui::Button::selectable(selected, "").min_size(egui::vec2(BUTTON_SIZE, BUTTON_SIZE));
    let response = ui.add_enabled(enabled, button);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, icon));
    icons::paint(ui, response.rect, icon, 20.0, enabled);
    let response = if enabled { response.on_hover_text(hint) } else { response.on_disabled_hover_text(hint) };
    if response.clicked() {
        // Don't keep keyboard focus, or Space would press the button again.
        response.surrender_focus();
        return true;
    }
    false
}

/// SketchUp's Measurements box: shows live values, and whatever is being typed.
fn measurements_box(ui: &mut egui::Ui, tools: &Tools) {
    // Shown in feet and inches, one length also says the plain inches: `10' 3" (123")`. A piece is
    // read in feet and a fence is set in inches, and 123 is not a number anybody reads as ten feet
    // without stopping to divide. Only ever one length, which is why the tool says what shape its
    // measurement is rather than handing over text to be guessed at (`Measurement`): Scale shows a
    // bare `1.50`, which reads perfectly well as an inch and a half and is nothing of the kind.
    let measured = tools.measured();
    let text = match measured.length().and_then(woodsketch_doc::units::also_in_inches) {
        Some(plain) => format!("{measured} ({plain})"),
        None => measured.to_string(),
    };
    let color = if tools.is_typing() { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
    egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(170)))
        .corner_radius(2.0)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.set_min_width(150.0);
            ui.label(egui::RichText::new(text).monospace().color(color));
        });
}
