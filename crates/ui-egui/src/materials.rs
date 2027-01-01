//! The Materials panel: the drawing's materials (click one to paint with it), a library of
//! common shop materials to add, and an editor for the selected material: name, color, and the
//! fields cut lists need (type, grain, thickness, stock sizes).

use eframe::egui;
use egui_phosphor::regular as ph;
use woodsketch_doc::cutplan::Standard;
use woodsketch_doc::cutplan::lumber_sizes;
use woodsketch_doc::library::LIBRARY;
use woodsketch_doc::units::{format_length, parse_length, parse_lengths};
use woodsketch_doc::{Document, Entity, Material, MaterialId, MaterialKind};
use woodsketch_i18n::t;
use woodsketch_tools::{ToolId, Tools};

/// How many materials before the list is worth filtering and folding. Under this, a box to type
/// in and a heading per type would be furniture over a handful of rows.
const FEW: usize = 6;

#[derive(Default)]
pub struct MaterialsPanel {
    /// The material open in the editor (shown without having to paint with it).
    pub editing: Option<MaterialId>,
    /// What is typed in the filter box, while there is one.
    filter: String,
    /// Types folded shut. A `Vec` rather than a set: there are five of them.
    closed: Vec<MaterialKind>,
}

impl MaterialsPanel {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(ph::PLUS, |ui| {
                    if let Some(id) = add_menu(ui, doc, tools) {
                        self.editing = Some(id);
                    }
                })
                .response
                .on_hover_text(t!("materials-add-hint"));
            });
        });

        // No material: the default look; painting with it removes paint.
        ui.horizontal(|ui| {
            swatch(ui, [250, 250, 246]);
            let none = ui.selectable_label(tools.active_material.is_none(), t!("materials-none")).on_hover_text(t!("materials-none-hint"));
            if none.clicked() {
                activate(tools, None);
            }
        });

        let materials: Vec<(MaterialId, Material)> = doc.scene().materials().map(|(id, m)| (id, m.clone())).collect();

        // Past a handful, the list is worth narrowing and folding. A drawing of a deck came in
        // with so many materials that finding one was work, which is the same complaint tags had
        // before they got folders -- and this is the half of it that needs nothing saved in the
        // file, so it works on the drawings people already have.
        let plenty = materials.len() > FEW;
        if plenty {
            crate::chrome::filter_bar(ui, &mut self.filter, &t!("materials-filter-hint"));
        }
        let wanted = if plenty { self.filter.trim().to_lowercase() } else { String::new() };
        let showing: Vec<&(MaterialId, Material)> = materials.iter().filter(|(_, m)| wanted.is_empty() || m.name.to_lowercase().contains(&wanted)).collect();

        // Grouped the way the cut list already thinks of them, so the grouping needs no keeping
        // up. One heading over the whole list says nothing, so they appear only where there is
        // more than one type to tell apart.
        let kinds: Vec<MaterialKind> = MaterialKind::ALL.into_iter().filter(|kind| showing.iter().any(|(_, m)| m.kind == *kind)).collect();
        let headings = plenty && kinds.len() > 1;
        for kind in kinds {
            let mine: Vec<&(MaterialId, Material)> = showing.iter().copied().filter(|(_, m)| m.kind == kind).collect();
            if headings {
                // A folded group would hide a match, so filtering opens every one of them.
                let open = !self.closed.contains(&kind) || !wanted.is_empty();
                ui.horizontal(|ui| {
                    let caret = if open { ph::CARET_DOWN } else { ph::CARET_RIGHT };
                    let fold = ui.add(egui::Button::new(format!("{caret} {}", group_name(kind))).frame(false));
                    if fold.on_hover_text(if open { t!("materials-group-fold") } else { t!("materials-group-unfold") }).clicked() {
                        if self.closed.contains(&kind) {
                            self.closed.retain(|folded| *folded != kind);
                        } else {
                            self.closed.push(kind);
                        }
                    }
                    ui.weak(mine.len().to_string());
                });
                if !open {
                    continue;
                }
            }
            for (id, material) in mine {
                // Indented under the heading, so the group reads as one thing.
                self.row(ui, doc, tools, *id, material, if headings { 12.0 } else { 0.0 });
            }
        }

        if materials.is_empty() {
            ui.add_space(2.0);
            ui.weak(t!("materials-empty", "plus" => ph::PLUS));
        } else if showing.is_empty() {
            ui.add_space(2.0);
            ui.weak(t!("materials-filter-nothing", "text" => self.filter.trim().to_owned()));
        } else if tools.active_material.is_none() && tools.active() == ToolId::PaintBucket {
            ui.add_space(2.0);
            ui.colored_label(ui.visuals().warn_fg_color, t!("materials-none-selected"));
        }

        // Deleted (or undone away): close the editor.
        if self.editing.is_some_and(|id| doc.scene().material(id).is_none()) {
            self.editing = None;
        }
        if let Some(id) = self.editing {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.strong(t!("materials-editing", "name" => doc.scene().material(id).map_or("", |m| m.name.as_str())));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(ph::X).on_hover_text(t!("materials-close-editor")).clicked() {
                        self.editing = None;
                    }
                });
            });
            if self.editing.is_some() {
                editor(ui, doc, tools, id);
            }
        }
    }

    /// One material: its colour, its name to paint with, and the pencil that opens the editor.
    fn row(&mut self, ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools, id: MaterialId, material: &Material, indent: f32) {
        ui.horizontal(|ui| {
            ui.add_space(indent);
            swatch(ui, material.color);
            let active = tools.active_material == Some(id);
            let response = ui
                .selectable_label(active, &material.name)
                .on_hover_text(t!("materials-paint-hint", "kind" => material.kind.said(), "pencil" => ph::PENCIL_SIMPLE));
            // SketchUp's own Materials panel selects from this same right-click, and the Tags
            // panel beside this one selects a tag's things from its row, so this is where a hand
            // already goes. Shift gathers, exactly as it does there.
            response.context_menu(|ui| {
                if ui.button(t!("materials-select-painted")).on_hover_text(t!("materials-select-painted-hint")).clicked() {
                    tools.select_painted(doc, id, ui.input(|i| i.modifiers.shift));
                    ui.close();
                }
            });
            if response.clicked() {
                activate(tools, Some(id));
                self.editing = Some(id);
            }
            let editing = self.editing == Some(id);
            let edit = ui.selectable_label(editing, ph::PENCIL_SIMPLE).on_hover_text(t!("materials-edit-hint"));
            if edit.clicked() {
                self.editing = if editing { None } else { Some(id) };
            }
        });
    }
}

/// A type's heading. The kind's own `name()` is data -- it goes into reports and into the paint
/// hint in English, like every material name -- while this is screen furniture, so it belongs to
/// the catalog. A `match`, not a key built from the variant, so the i18n guard can see it.
fn group_name(kind: MaterialKind) -> String {
    match kind {
        MaterialKind::SolidWood => t!("materials-group-solid-wood"),
        MaterialKind::SheetGood => t!("materials-group-sheet-goods"),
        MaterialKind::DimensionalLumber => t!("materials-group-lumber"),
        MaterialKind::Hardware => t!("materials-group-hardware"),
        MaterialKind::Other => t!("materials-group-other"),
    }
}

/// The + menu: library materials, or a blank one of a type. Returns the material added.
fn add_menu(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) -> Option<MaterialId> {
    let mut added = None;
    ui.weak(t!("materials-library"));
    for preset in LIBRARY {
        let clicked = ui
            .horizontal(|ui| {
                swatch(ui, preset.color);
                ui.button(preset.name).clicked()
            })
            .inner;
        if clicked {
            added = Some(doc.add_preset(preset));
        }
    }
    ui.separator();
    ui.menu_button(t!("materials-new-blank"), |ui| {
        for kind in MaterialKind::ALL {
            if ui.button(kind.said()).clicked() {
                added = Some(doc.add_material(kind));
            }
        }
    });
    if let Some(id) = added {
        activate(tools, Some(id));
        ui.close();
    }
    added
}

/// A text field showing `current`, editable: while it has focus what's typed is kept (even if
/// it doesn't parse yet). Returns the text whenever it changes.
fn text_field(ui: &mut egui::Ui, key: egui::Id, current: String, named: egui::Id, hint: &str, width: f32) -> Option<String> {
    let mut text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or(current);
    let response = ui.add(egui::TextEdit::singleline(&mut text).hint_text(hint).desired_width(width)).labelled_by(named);
    let changed = response.changed().then(|| text.clone());
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(key));
    }
    changed
}

/// Lengths as typed text: `3/4", 1/2"`.
fn list_text(values: &[f64]) -> String {
    values.iter().map(|&v| format_length(v)).collect::<Vec<_>>().join(", ")
}

/// Comma-separated lengths; `None` if any doesn't read as one.
fn parse_list(text: &str) -> Option<Vec<f64>> {
    let mut values: Vec<f64> = parse_lengths(text).ok()?.into_iter().map(|v| v.map(f64::abs)).collect::<Option<_>>()?;
    values.retain(|v| *v > 0.0);
    values.sort_by(f64::total_cmp);
    values.dedup();
    Some(values)
}

/// Sheet sizes as typed text: `96" x 48", 60" x 60"`.
fn sizes_text(sizes: &[(f64, f64)]) -> String {
    sizes.iter().map(|&(l, w)| format!("{} x {}", format_length(l), format_length(w))).collect::<Vec<_>>().join(", ")
}

fn parse_sizes(text: &str) -> Option<Vec<(f64, f64)>> {
    text.split([',', ';'])
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            let (l, w) = s.split_once(['x', 'X', '×'])?;
            Some((parse_length(l.trim()).ok()?.abs(), parse_length(w.trim()).ok()?.abs()))
        })
        .collect()
}

/// The selected material's editor.
fn editor(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools, id: MaterialId) {
    let Some(material) = doc.scene().material(id).cloned() else { return };
    let key = |field: &str| egui::Id::unique(("material", id, field.to_owned()));
    let standard = material.standard.clone();
    egui::Frame::group(ui.style()).show(ui, |ui| {
        egui::Grid::new(("material_editor", id)).num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
            let named = ui.label(t!("materials-name"));
            if let Some(name) = text_field(ui, key("name"), material.name.clone(), named.id, &t!("materials-name"), 150.0)
                && !name.trim().is_empty()
            {
                doc.edit_material(id, |m| m.name = name.trim().to_owned());
            }
            ui.end_row();

            ui.label(t!("materials-color"));
            let mut color = material.color;
            if egui::color_picker::color_edit_button_srgb(ui, &mut color).changed() {
                doc.edit_material(id, |m| m.color = color);
            }
            ui.end_row();

            ui.label(t!("materials-type"));
            egui::ComboBox::from_id_salt(("material_kind", id))
                .selected_text(material.kind.said())
                .show_ui(ui, |ui| {
                    for kind in MaterialKind::ALL {
                        if ui.selectable_label(material.kind == kind, kind.said()).clicked() && kind != material.kind {
                            // A different type comes in different stock: start from its standards.
                            doc.edit_material(id, |m| {
                                m.kind = kind;
                                m.standard = Standard::for_kind(kind);
                            });
                        }
                    }
                })
                .response
                .accessible_name(t!("materials-type"));
            ui.end_row();

            ui.label(t!("materials-grain"));
            let mut grained = material.grained;
            if ui.checkbox(&mut grained, t!("materials-has-grain")).on_hover_text(t!("materials-has-grain-hint")).changed() {
                doc.edit_material(id, |m| m.grained = grained);
            }
            ui.end_row();

            // The standard stock it comes in; the cut list picks from it for each part.
            let mut list_row = |ui: &mut egui::Ui, label: &str, field: &str, values: &[f64], hint: &str, apply: fn(&mut Standard, Vec<f64>)| {
                let named = ui.label(label);
                if let Some(text) = text_field(ui, key(field), list_text(values), named.id, hint, 160.0)
                    && let Some(values) = parse_list(&text)
                {
                    doc.edit_material(id, |m| apply(&mut m.standard, values));
                }
                ui.end_row();
            };
            match material.kind {
                MaterialKind::SheetGood => {
                    list_row(ui, &t!("materials-thicknesses"), "thicknesses", &standard.thicknesses, "1/4, 1/2, 3/4", |s, v| s.thicknesses = v);
                    let named = ui.label(t!("materials-sheet-sizes"));
                    if let Some(text) = text_field(ui, key("sheets"), sizes_text(&standard.sheets), named.id, "96 x 48, 60 x 60", 160.0)
                        && let Some(sheets) = parse_sizes(&text)
                    {
                        doc.edit_material(id, |m| m.standard.sheets = sheets);
                    }
                    ui.end_row();
                }
                MaterialKind::SolidWood => {
                    list_row(ui, &t!("materials-thicknesses"), "thicknesses", &standard.thicknesses, "3/4, 1, 1 1/4", |s, v| s.thicknesses = v);
                    list_row(ui, &t!("materials-board-lengths"), "lengths", &standard.lengths, "72, 96, 120", |s, v| s.lengths = v);
                    list_row(ui, &t!("materials-board-widths"), "widths", &standard.widths, "3 1/2, 5 1/2", |s, v| s.widths = v);
                }
                MaterialKind::DimensionalLumber => {
                    list_row(ui, &t!("materials-lengths"), "lengths", &standard.lengths, "96, 120, 144", |s, v| s.lengths = v);
                }
                MaterialKind::Hardware | MaterialKind::Other => {
                    ui.label("");
                    ui.weak(t!("materials-not-cut"));
                    ui.end_row();
                }
            }

            // How it swells and shrinks: a species from the Wood Handbook (a custom wood, or one
            // not named for its species, picks the one it moves like).
            if matches!(material.kind, MaterialKind::SolidWood | MaterialKind::DimensionalLumber) {
                use woodsketch_doc::movement::{species_list, species_name};
                ui.label(t!("materials-moves-like")).on_hover_text(t!("materials-moves-like-hint"));
                let shown = match material.movement {
                    Some(m) => species_name(m).unwrap_or_else(|| t!("materials-movement-custom")),
                    None => t!("materials-movement-unknown"),
                };
                egui::ComboBox::from_id_salt(("material_movement", id))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(material.movement.is_none(), t!("materials-movement-unknown")).clicked() {
                            doc.edit_material(id, |m| m.movement = None);
                        }
                        for (name, movement) in species_list() {
                            if ui.selectable_label(material.movement == Some(movement), &name).clicked() {
                                doc.edit_material(id, |m| m.movement = Some(movement));
                            }
                        }
                    })
                    .response
                    .accessible_name(t!("materials-moves-like"));
                ui.end_row();
            }
        });

        if material.kind == MaterialKind::DimensionalLumber {
            egui::CollapsingHeader::new(t!("materials-sections", "shown" => standard.sections.len(), "total" => lumber_sizes().len()))
                .id_salt(("lumber_sections", id))
                .show(ui, |ui| {
                    ui.weak(t!("materials-sections-note"));
                    egui::Grid::new(("lumber_table", id)).striped(true).num_columns(2).show(ui, |ui| {
                        for (name, t, w) in lumber_sizes() {
                            let mut on = standard.sections.iter().any(|&(st, sw)| (st - t).abs() < 1e-9 && (sw - w).abs() < 1e-9);
                            if ui.checkbox(&mut on, name).changed() {
                                doc.edit_material(id, |m| {
                                    m.standard.sections.retain(|&(st, sw)| (st - t).abs() > 1e-9 || (sw - w).abs() > 1e-9);
                                    if on {
                                        m.standard.sections.push((t, w));
                                        m.standard.sections.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                                    }
                                });
                            }
                            ui.label(format!("{} x {}", format_length(t), format_length(w)));
                            ui.end_row();
                        }
                    });
                });
        }

        if ui.button(format!("{} {}", ph::TRASH, t!("materials-delete"))).on_hover_text(t!("materials-delete-hint")).clicked() {
            doc.delete_material(id);
            tools.active_material = None;
        }
    });
}

/// Make `material` the Paint Bucket's and switch to it, as clicking a material does in SketchUp.
fn activate(tools: &mut Tools, material: Option<MaterialId>) {
    tools.active_material = material;
    if tools.active() != ToolId::PaintBucket {
        tools.activate(ToolId::PaintBucket);
    }
}

fn swatch(ui: &mut egui::Ui, color: [u8; 3]) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
    ui.painter().rect(rect, 3.0, egui::Color32::from_rgb(color[0], color[1], color[2]), egui::Stroke::new(1.0, egui::Color32::GRAY), egui::StrokeKind::Inside);
}

/// Entity Info's material picker for the selection, label and all.
pub fn entity_info_material(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
    if !doc.selection().iter().any(|e| !matches!(e, Entity::Edge(_))) {
        return;
    }
    ui.horizontal(|ui| {
        ui.label(format!("{} {}", ph::PAINT_BUCKET, t!("entity-material")));
        material_value(ui, doc, tools);
    });
}

/// Whether the selection is something that takes a material at all.
pub(crate) fn takes_material(doc: &Document) -> bool {
    doc.selection().iter().any(|e| !matches!(e, Entity::Edge(_)))
}

/// The material picker alone, for a layout that puts the label somewhere of its own.
pub(crate) fn material_value(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
    let name_of = |doc: &Document, m: Option<MaterialId>| match m.and_then(|m| doc.scene().material(m)) {
        Some(m) => m.name.clone(),
        None => t!("entity-material-default"),
    };
    let current = doc.selection_material();
    let shown = match current {
        Some(m) => name_of(doc, m),
        None => "(mixed)".to_owned(),
    };
    let mut choices: Vec<(Option<MaterialId>, String)> = vec![(None, t!("entity-material-default"))];
    choices.extend(doc.scene().materials().map(|(id, m)| (Some(id), m.name.clone())));
    let says = crate::chrome::Words {
        name: &t!("entity-material"),
        hint: &t!("materials-picker-filter-hint"),
        tip: &t!("materials-picker-filter-tip"),
        nothing: &|text: &str| t!("materials-filter-nothing", "text" => text.to_owned()),
    };
    let picked = crate::chrome::picker(ui, "entity_info_material", shown, current.as_ref(), &choices, &says);
    if let Some(material) = picked {
        tools.cancel();
        let selected: Vec<Entity> = doc.selection().iter().collect();
        doc.paint(&selected, material);
    }
}
