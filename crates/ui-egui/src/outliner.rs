//! The Outliner panel: where you are (which group is open), the groups and components at this
//! level, grouping commands, and the auto-group setting.

use eframe::egui;
use egui_phosphor::regular as ph;
use woodsketch_doc::{DefinitionId, DefinitionKind, Document, Entity, InstanceId, MaterialId};
use woodsketch_i18n::t;
use woodsketch_tools::Tools;

#[derive(Default)]
pub struct OutlinerPanel {
    /// What is typed in the filter box, while there is one.
    filter: String,
}

pub fn show(ui: &mut egui::Ui, panel: &mut OutlinerPanel, doc: &mut Document, tools: &mut Tools) {
    breadcrumb(ui, doc, tools);
    ui.separator();

    if doc.scene().root.instances().next().is_none() {
        ui.weak(t!("outliner-empty"));
    }
    // A long tree is searched rather than scrolled, as a long list of tags or materials is.
    // The box arrives with the drawing that needs it: a nightstand is read at a glance, while
    // an imported model runs to hundreds of rows and nothing can be found in it by eye.
    if doc.scene().definitions().count() > crate::chrome::FEW {
        crate::chrome::filter_bar(ui, &mut panel.filter, &t!("outliner-filter-hint"));
    }
    let keep = (!panel.filter.trim().is_empty()).then(|| doc.scene().definitions_matching(&panel.filter));
    // The whole model as a tree; act on a click after drawing it.
    let mut action = None;
    let shown = ui.vertical(|ui| rows(ui, doc, &[], None, keep.as_ref(), &mut action)).inner;
    if keep.is_some() && !shown {
        ui.weak(t!("outliner-filter-nothing", "text" => panel.filter.trim().to_owned()));
    }
    match action {
        Some(Action::Select { at, id, additive }) => {
            go_to(doc, tools, &at);
            let selection = doc.selection_mut();
            if !additive {
                selection.clear();
            }
            selection.toggle([Entity::Instance(id)]);
        }
        Some(Action::Open { at, id }) => {
            go_to(doc, tools, &at);
            tools.cancel();
            doc.enter(id);
        }
        Some(Action::Unhide { at, id }) => {
            go_to(doc, tools, &at);
            doc.selection_mut().clear();
            doc.selection_mut().extend([Entity::Instance(id)]);
            tools.unhide_selection(doc);
        }
        None => {}
    }

    ui.separator();
    ui.horizontal_wrapped(|ui| {
        if ui.button(format!("{} {}", ph::CUBE, t!("outliner-group"))).on_hover_text(t!("outliner-group-hint")).clicked() {
            tools.make_group(doc, DefinitionKind::Group);
        }
        if ui.button(format!("{} {}", ph::PUZZLE_PIECE, t!("outliner-component"))).on_hover_text(t!("outliner-component-hint")).clicked() {
            tools.make_group(doc, DefinitionKind::Component);
        }
        if ui.button(t!("edit-explode")).on_hover_text(t!("outliner-explode-hint")).clicked() {
            tools.explode(doc);
        }
    });
    let mut auto_group = tools.auto_group();
    if ui.checkbox(&mut auto_group, t!("outliner-auto-group")).on_hover_text(t!("outliner-auto-group-hint")).changed() {
        tools.set_auto_group(auto_group);
    }
}

/// "Model › Group#1 › Leg", with a button to close the innermost open group.
fn breadcrumb(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
    let path = doc.path().to_vec();
    let names = doc.path_names();
    ui.horizontal_wrapped(|ui| {
        ui.label(t!("outliner-model"));
        for name in &names {
            ui.label("›");
            ui.strong(name);
        }
    });
    if !path.is_empty() && ui.button(t!("outliner-close-group")).clicked() {
        tools.cancel();
        doc.exit();
    }
}

/// What a click in the tree asks for: select a part (opening the groups it's in), or open it.
enum Action {
    Select {
        at: Vec<InstanceId>,
        id: InstanceId,
        additive: bool,
    },
    Open {
        at: Vec<InstanceId>,
        id: InstanceId,
    },
    /// Unhide one object from its own row. This is the route that needs nothing turned on first:
    /// with View > Hidden Objects off there is nothing in the drawing to click, and the Outliner
    /// is where SketchUp lists a hidden object too, greyed, to be put back from.
    Unhide {
        at: Vec<InstanceId>,
        id: InstanceId,
    },
}

/// The groups and components in the container at `at`, each with its own inside it (folded
/// unless the group being edited is in there). `inherited` is the material painted on an
/// enclosing group, which parts inside show.
/// `keep` is what a filter leaves standing (`None` when nothing is typed, which is not the same
/// as an empty set: that is "nothing matched"). Answers whether it drew anything.
fn rows(
    ui: &mut egui::Ui,
    doc: &Document,
    at: &[InstanceId],
    inherited: Option<MaterialId>,
    keep: Option<&std::collections::HashSet<DefinitionId>>,
    action: &mut Option<Action>,
) -> bool {
    let scene = doc.scene();
    let Some(container) = scene.container(at) else { return false };
    let mut drew = false;
    for (id, inst) in container.instances() {
        let Some(def) = scene.definition(inst.definition) else { continue };
        if keep.is_some_and(|keep| !keep.contains(&inst.definition)) {
            continue;
        }
        drew = true;
        let mut here = at.to_vec();
        here.push(id);
        let material = inst.material.or(inherited);
        let model = &def.container.model;
        // A reference image isn't cut from anything, so it is never short of a material.
        let needs_material = def.image.is_none() && model.faces().next().is_some() && material.is_none() && model.faces().all(|(_, f)| f.material.is_none());
        let icon = match def.kind {
            DefinitionKind::Group => ph::CUBE,
            DefinitionKind::Component => ph::PUZZLE_PIECE,
        };
        let visible = scene.is_visible(inst);
        // Hidden on its own, as against hidden because its tag is off: that one is the Tags
        // panel's to put back, this one is undone right here.
        let hidden_alone = inst.hidden && inst.tag.is_none_or(|t| scene.tag_shown(t));
        let editing = doc.path() == here.as_slice();
        let selected = doc.path() == at && doc.selection().contains(Entity::Instance(id));
        let mut row = |ui: &mut egui::Ui| -> Option<egui::Response> {
            // Locked says so in its row: the only other sign is the red highlight, which needs it
            // selected first, and locking is a thing you do and come back to much later.
            let name = if inst.locked { format!("{}  {}", def.name, t!("outliner-locked")) } else { def.name.clone() };
            let mut text = egui::RichText::new(format!("{icon}  {name}"));
            if editing {
                text = text.strong();
            }
            if !visible {
                let note = if hidden_alone { t!("outliner-hidden-alone") } else { t!("outliner-hidden") };
                let label = ui.weak(format!("{icon}  {}  {}", def.name, note));
                if hidden_alone {
                    // Right-click to put it back, which is how SketchUp's Outliner does it too.
                    label.on_hover_text(t!("outliner-unhide-hint")).context_menu(|ui| {
                        if ui.button(t!("outliner-unhide")).clicked() {
                            *action = Some(Action::Unhide { at: at.to_vec(), id });
                            ui.close();
                        }
                    });
                }
                return None;
            }
            let response = ui.selectable_label(selected, text);
            let response = if editing { response.on_hover_text(t!("outliner-open-hint")) } else { response };
            if needs_material {
                ui.colored_label(ui.visuals().warn_fg_color, ph::WARNING).on_hover_text(t!("outliner-needs-material-hint"));
            }
            Some(response)
        };
        let response = if def.container.instances().next().is_some() {
            let open = doc.path().starts_with(&here);
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), ui.make_persistent_id(("outliner", &here)), open);
            // A folded group would hide the match inside it, so filtering opens every one of
            // them -- and it has to be said each frame rather than passed as the default, which
            // egui only reads the first time it sees a fold and never again.
            if keep.is_some() {
                state.set_open(true);
            }
            let (_, header, _) = state.show_header(ui, |ui| ui.horizontal(row).inner).body(|ui| rows(ui, doc, &here, material, keep, action));
            header.inner
        } else {
            // Line up with rows that have a fold arrow.
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().indent);
                row(ui)
            })
            .inner
        };
        if let Some(response) = response {
            if response.double_clicked() {
                *action = Some(Action::Open { at: at.to_vec(), id });
            } else if response.clicked() {
                let additive = ui.input(|i| i.modifiers.command);
                *action = Some(Action::Select { at: at.to_vec(), id, additive });
            }
        }
    }
    drew
}

/// Make `at` the container being edited: close groups until it's on the way, then open down.
fn go_to(doc: &mut Document, tools: &mut Tools, at: &[InstanceId]) {
    if doc.path() == at {
        return;
    }
    tools.cancel();
    while !at.starts_with(doc.path()) {
        doc.exit();
    }
    for &id in &at[doc.path().len()..] {
        if !doc.enter(id) {
            break;
        }
    }
}
