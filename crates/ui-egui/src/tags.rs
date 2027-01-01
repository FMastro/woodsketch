//! The Tags panel (SketchUp's renamed layers) and the Entity Info tag picker.

use eframe::egui;
use egui_phosphor::regular as ph;
use woodsketch_doc::{Document, TagId};
use woodsketch_i18n::t;
use woodsketch_tools::Tools;

/// How many tags before the list is worth a box to narrow it. Under this it would be furniture
/// over a handful of rows. The same number the Materials panel uses.
const FEW: usize = 6;

#[derive(Default)]
pub struct TagsPanel {
    /// The tag being renamed, and the text typed so far.
    renaming: Option<(TagId, String)>,
    /// Whether the rename box got its initial focus.
    focused: bool,
    /// What is typed in the filter box, while there is one.
    filter: String,
}

/// What every row of the tree is drawn against, passed down the recursion as one thing.
struct Tree<'a> {
    doc: &'a Document,
    /// What the filter leaves standing: the matches and the folders above them. `None` when
    /// nothing is typed, which is not the same as an empty set (that is "nothing matched").
    keep: Option<&'a std::collections::HashSet<TagId>>,
}

/// What a row asked for, done after drawing the tree.
enum Change {
    Visible(TagId, bool),
    Rename(TagId, String),
    Delete(TagId),
    Move(TagId, Option<TagId>),
    /// Select everything carrying one of these tags (a folder means every tag under it), called
    /// `name` in the status bar.
    /// Select everything carrying these tags; the `bool` is Shift, which adds to the selection
    /// instead of replacing it, so several tags can be gathered one at a time.
    Select(Vec<Option<TagId>>, String, bool),
    /// Fold a folder shut, or open it.
    Fold(TagId, bool),
}

impl TagsPanel {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
        // Gathered before the buttons, which take `doc` mutably.
        let folders: Vec<TagId> = doc.scene().tags().filter(|(_, tag)| tag.folder).map(|(id, _)| id).collect();
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let start_renaming = |this: &mut Self, doc: &Document, tag: TagId| {
                    let name = doc.scene().tag(tag).map(|t| t.name.clone()).unwrap_or_default();
                    this.renaming = Some((tag, name));
                    this.focused = false;
                };
                if ui.button(ph::PLUS).on_hover_text(t!("tags-add-hint")).clicked() {
                    let tag = doc.add_tag();
                    start_renaming(self, doc, tag);
                }
                if ui.button(ph::FOLDER_PLUS).on_hover_text(t!("tags-add-folder-hint")).clicked() {
                    let folder = doc.add_tag_folder();
                    start_renaming(self, doc, folder);
                }
                // Only where there is something to fold. Added after the two above, so in this
                // right-to-left row they sit to their left, reading as collapse then expand.
                if !folders.is_empty() {
                    if ui.button(ph::CARET_DOUBLE_DOWN).on_hover_text(t!("tags-expand-all")).clicked() {
                        doc.fold_all_tags(false);
                    }
                    if ui.button(ph::CARET_DOUBLE_UP).on_hover_text(t!("tags-collapse-all")).clicked() {
                        doc.fold_all_tags(true);
                    }
                }
            });
        });

        let tags = doc.scene().tags().count();
        if tags > FEW {
            crate::chrome::filter_bar(ui, &mut self.filter, &t!("tags-filter-hint"));
        }
        // What the filter leaves standing: every tag whose name matches, and the folders above
        // them, so a match is shown where it actually lives rather than ripped out of its tree.
        let wanted = self.filter.trim().to_lowercase();
        let keep = (tags > FEW && !wanted.is_empty()).then(|| {
            let scene = doc.scene();
            let mut keep: std::collections::HashSet<TagId> = std::collections::HashSet::new();
            for (id, tag) in scene.tags() {
                if !tag.name.to_lowercase().contains(&wanted) {
                    continue;
                }
                keep.insert(id);
                // Its folders, as far up as they go.
                let mut parent = tag.parent;
                while let Some(folder) = parent {
                    if !keep.insert(folder) {
                        break;
                    }
                    parent = scene.tag(folder).and_then(|t| t.parent);
                }
            }
            keep
        });

        // Untagged is always there and always visible, as in SketchUp. A tag dropped on it goes to
        // the top level.
        let mut changes = Vec::new();
        let untagged = ui.horizontal(|ui| {
            ui.add_enabled(false, egui::Button::new(ph::EYE).frame(false));
            let row = ui.add(egui::Label::new(t!("tags-untagged")).selectable(false).sense(egui::Sense::click()));
            row.on_hover_text(t!("tags-select-untagged-hint")).context_menu(|ui| {
                if ui.button(t!("tags-select-untagged")).on_hover_text(t!("tags-select-tagged-add-hint")).clicked() {
                    let adding = ui.input(|i| i.modifiers.shift);
                    changes.push(Change::Select(vec![None], t!("tags-untagged"), adding));
                    ui.close();
                }
            });
        });
        drop_target(ui, &untagged.response, None, &mut changes);

        self.rows(ui, &Tree { doc, keep: keep.as_ref() }, None, 0, true, &mut changes);
        if keep.as_ref().is_some_and(std::collections::HashSet::is_empty) {
            ui.add_space(2.0);
            ui.weak(t!("tags-filter-nothing", "text" => self.filter.trim().to_owned()));
        }
        for change in changes {
            match change {
                Change::Visible(tag, visible) => doc.set_tag_visible(tag, visible),
                Change::Rename(tag, name) => doc.rename_tag(tag, &name),
                Change::Delete(tag) => doc.delete_tag(tag),
                Change::Select(tags, name, adding) => tools.select_tagged(doc, &tags, &name, adding),
                Change::Move(tag, folder) => {
                    doc.move_tag(tag, folder);
                    if let Some(f) = folder {
                        doc.set_tag_closed(f, false);
                    }
                }
                Change::Fold(tag, closed) => doc.set_tag_closed(tag, closed),
            }
        }
    }

    /// The tags and folders in `folder`: folders first, then tags, each by name. `shown` is
    /// whether the folders around them are visible (hidden ones dim what's inside).
    fn rows(&mut self, ui: &mut egui::Ui, tree: &Tree<'_>, folder: Option<TagId>, depth: usize, shown: bool, changes: &mut Vec<Change>) {
        let scene = tree.doc.scene();
        let keep = tree.keep;
        let mut here: Vec<(TagId, String, bool, bool)> =
            scene.tags().filter(|(_, t)| t.parent == folder).map(|(id, t)| (id, t.name.clone(), t.visible, t.folder)).collect();
        if let Some(keep) = keep {
            here.retain(|(id, ..)| keep.contains(id));
        }
        here.sort_by_key(|(_, name, _, is_folder)| (!is_folder, name.to_lowercase()));
        for (id, name, visible, is_folder) in here {
            // The whole row drags onto a folder to move it there: sensed under the row's buttons and
            // name, so they still click.
            let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
            let handle = ui.interact(egui::Rect::from_min_size(ui.cursor().min, size), egui::Id::unique(("tag_row_drag", id)), egui::Sense::drag());
            // The payload set by hand, not with `dnd_set_drag_payload`: that helper also paints
            // the Grab cursor over everything its response covers, and this response is the full
            // width of the panel. The hint belongs on the name, below.
            // Whether the pointer is on one of the row's buttons (they click; the rest of the row drags).
            let mut on_button = false;
            // Where those buttons are. `hovered()` is no use for deciding whether a *drag* began
            // on one: once the drag handle has the pointer the button reports no hover at all,
            // so the press position is tested against these instead.
            let mut buttons: Vec<egui::Rect> = Vec::new();
            // Where the name is, which is the only part that says "pick me up".
            let mut name_rect = None;
            let row = ui.horizontal(|ui| {
                ui.add_space(16.0 * depth as f32);
                if is_folder {
                    // A folded folder would hide a match, so filtering opens every one of them.
                    let folded = scene.tag(id).is_some_and(|t| t.closed);
                    let open = !folded || keep.is_some();
                    let caret = if open { ph::CARET_DOWN } else { ph::CARET_RIGHT };
                    let fold = ui.add(egui::Button::new(caret).frame(false));
                    on_button |= fold.hovered();
                    buttons.push(fold.rect);
                    if fold.on_hover_text(if open { t!("tags-fold") } else { t!("tags-unfold") }).clicked() {
                        // What is folded lives in the drawing, so the tree keeps its shape when
                        // the file is opened again. Filtering opens a folder without folding it
                        // back, so `open` isn't what gets written: `folded` is.
                        changes.push(Change::Fold(id, !folded));
                    }
                }
                let eye = if visible { ph::EYE } else { ph::EYE_SLASH };
                let hint = match (visible, is_folder) {
                    (true, true) => t!("tags-hide-folder"),
                    (true, false) => t!("tags-hide-tag"),
                    (false, _) => t!("tags-show"),
                };
                let eye = ui.add(egui::Button::new(eye).frame(false));
                on_button |= eye.hovered();
                buttons.push(eye.rect);
                if eye.on_hover_text(hint).clicked() {
                    changes.push(Change::Visible(id, !visible));
                }

                match &mut self.renaming {
                    Some((renaming, text)) if *renaming == id => {
                        let edit = ui.add(egui::TextEdit::singleline(text).desired_width(110.0)).accessible_name(t!("tags-rename-field"));
                        if !self.focused {
                            edit.request_focus();
                            self.focused = true;
                        }
                        let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        let done = edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if cancel || done {
                            if !cancel {
                                changes.push(Change::Rename(id, text.clone()));
                            }
                            // Hand the keyboard back to the drawing.
                            edit.surrender_focus();
                            self.renaming = None;
                        }
                    }
                    _ => {
                        let text = if is_folder { format!("{} {name}", ph::FOLDER) } else { name.clone() };
                        let label = if visible && shown { egui::RichText::new(text) } else { egui::RichText::new(text).weak() };
                        let response = ui.add(egui::Label::new(label).selectable(false).sense(egui::Sense::click()));
                        name_rect = Some(response.rect);
                        let response = response.on_hover_text(t!("tags-rename-hint"));
                        if response.double_clicked() {
                            self.renaming = Some((id, name.clone()));
                            self.focused = false;
                        }
                        response.context_menu(|ui| {
                            let select = ui.button(t!("tags-select-tagged"));
                            // Shift is read when the item is clicked, not when the menu opened,
                            // so it can be pressed at any point up to choosing.
                            if select.on_hover_text(t!("tags-select-tagged-hint")).on_hover_text(t!("tags-select-tagged-add-hint")).clicked() {
                                let tags = scene.tags_under(id).into_iter().map(Some).collect();
                                let adding = ui.input(|i| i.modifiers.shift);
                                changes.push(Change::Select(tags, scene.tag_path(id), adding));
                                ui.close();
                            }
                            ui.separator();
                            move_menu(ui, scene, id, changes);
                        });
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let hint = if is_folder { t!("tags-delete-folder-hint") } else { t!("tags-delete-tag-hint") };
                    let trash = ui.add(egui::Button::new(ph::TRASH).frame(false));
                    on_button |= trash.hovered();
                    buttons.push(trash.rect);
                    if trash.on_hover_text(hint).clicked() {
                        changes.push(Change::Delete(id));
                    }
                });
            });
            // An open hand over the name: that is what says the row can be picked up. Over its
            // name only, though the whole row still drags -- a row is wall-to-wall in the panel,
            // so hinting across all of it meant the pointer never showed anything else while it
            // was over the list. Windows has no open-hand cursor and draws `Grab` as the
            // four-way move arrows, which made a list of buttons read as a drag surface and made
            // reaching for the eye or the ✕ feel wrong (reported from the app).
            // Picked up only from the row itself, never from one of its buttons: clicking and
            // holding the eye used to start a drag, because the drag rect spans the whole row so
            // that the gaps between the buttons still drag (reported from the app). `on_button`
            // is only known once the row has been laid out, which is why this is down here.
            if handle.drag_started()
                && let Some(at) = handle.interact_pointer_pos()
                && !buttons.iter().any(|r| r.contains(at))
            {
                egui::DragAndDrop::set_payload(ui.ctx(), Dragged(id));
            }
            // Carrying *this* tag: a drag that began on a button set no payload and shows nothing.
            let carrying = egui::DragAndDrop::payload::<Dragged>(ui.ctx()).is_some_and(|d| d.0 == id);
            if handle.dragged() && carrying {
                dragging_label(ui, &name);
            }
            let over_name = name_rect.is_some_and(|rect| ui.rect_contains_pointer(rect));
            if over_name && !handle.dragged() && !on_button && self.renaming.is_none() && ui.ctx().dragged_id().is_none() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            // Dropped on a folder: into it. On a tag: beside it, in its folder.
            drop_target(ui, &row.response, if is_folder { Some(id) } else { folder }, changes);
            if is_folder && (!scene.tag(id).is_some_and(|t| t.closed) || keep.is_some()) {
                self.rows(ui, tree, Some(id), depth + 1, shown && visible, changes);
            }
        }
    }
}

/// Right-click on a tag or folder: move it into a folder, or out to the top.
fn move_menu(ui: &mut egui::Ui, scene: &woodsketch_doc::Scene, tag: TagId, changes: &mut Vec<Change>) {
    let current = scene.tag(tag).and_then(|t| t.parent);
    // Any folder but itself or one inside it.
    let mut folders: Vec<(TagId, String)> =
        scene.tags().filter(|(id, t)| t.folder && *id != tag && scene.tag_ancestors(*id).all(|a| a != tag)).map(|(id, _)| (id, scene.tag_path(id))).collect();
    folders.sort_by_key(|(_, path)| path.to_lowercase());
    ui.label(egui::RichText::new(t!("tags-move-to")).weak());
    if current.is_some() && ui.button(t!("tags-top-level")).clicked() {
        changes.push(Change::Move(tag, None));
        ui.close();
    }
    for (folder, path) in folders {
        if Some(folder) != current && ui.button(format!("{} {path}", ph::FOLDER)).clicked() {
            changes.push(Change::Move(tag, Some(folder)));
            ui.close();
        }
    }
    if scene.tags().all(|(id, t)| !t.folder || id == tag) {
        ui.weak(t!("tags-no-folders"));
    }
}

/// Entity Info for a selection that isn't one group or component: several things, loose
/// geometry, a guide, a dimension or a note. One part is `entityinfo::show`'s own business.
pub(crate) fn entity_info(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
    let count = doc.selection().len();
    if count == 0 {
        ui.weak(t!("entity-nothing-selected"));
        return;
    }
    let instances = doc.selection().iter().filter(|e| matches!(e, woodsketch_doc::Entity::Instance(_))).count();
    let single = doc.selection().iter().find_map(|e| if let woodsketch_doc::Entity::Instance(i) = e { Some(i) } else { None });
    let note = doc.selection().iter().find_map(|e| if let woodsketch_doc::Entity::Guide(g) = e { Some(g) } else { None });
    match (count, instances, single) {
        (1, 1, Some(instance)) => name_field(ui, doc, instance),
        #[allow(clippy::match_same_arms)]
        (1, 0, _) if note.is_some_and(|g| doc.note_text(g).is_some()) => note_field(ui, doc, note.expect("checked")),
        (1, 0, _) if let Some(length) = note.and_then(|g| dimension_length(doc, g)) => {
            ui.label(t!("entity-dimension", "length" => woodsketch_doc::units::format_length(length)));
        }
        (n, 0, _) => {
            ui.label(t!("entity-loose", "count" => n));
        }
        (n, i, _) => {
            ui.label(t!("entity-selected", "count" => n, "groups" => i));
        }
    }
    // Guides, dimensions and notes take no material or tag.
    if doc.selection().iter().all(|e| matches!(e, woodsketch_doc::Entity::Guide(_))) {
        return;
    }
    crate::materials::entity_info_material(ui, doc, tools);
    // One group or component: its part details (size, stock, grain, cut).
    if let (1, 1, Some(instance)) = (count, instances, single) {
        crate::part::show(ui, doc, tools, instance);
        crate::joinery::part_joints(ui, doc, instance);
        crate::profile::part_profiles(ui, doc, instance);
        crate::parametric::offer(ui, doc, instance);
    }
    if instances == 0 {
        ui.weak(t!("entity-tags-note"));
        return;
    }

    tag_row(ui, doc, tools);
}

/// The tag picker with its label, as Entity Info shows it.
pub(crate) fn tag_row(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
    ui.horizontal(|ui| {
        ui.label(format!("{} {}", ph::TAG, t!("entity-tag")));
        tag_value(ui, doc, tools);
    });
}

/// The tag picker alone, for a layout that puts the label somewhere of its own.
pub(crate) fn tag_value(ui: &mut egui::Ui, doc: &mut Document, tools: &mut Tools) {
    // Tags with their folders (`Deck / Joist`); folders themselves can't be put on anything.
    let name_of = |doc: &Document, tag: Option<TagId>| match tag.filter(|t| doc.scene().tag(*t).is_some()) {
        Some(t) => doc.scene().tag_path(t),
        None => t!("tags-untagged"),
    };
    let current = doc.selection_tag();
    let shown = match current {
        Some(tag) => name_of(doc, tag),
        None => "(mixed)".to_owned(),
    };
    let mut choices: Vec<(Option<TagId>, String)> = vec![(None, t!("tags-untagged"))];
    let mut tags: Vec<(Option<TagId>, String)> = doc.scene().tags().filter(|(_, t)| !t.folder).map(|(id, _)| (Some(id), doc.scene().tag_path(id))).collect();
    tags.sort_by_key(|(_, path)| path.to_lowercase());
    choices.extend(tags);

    let says = crate::chrome::Words {
        name: &t!("entity-tag"),
        hint: &t!("tags-picker-filter-hint"),
        tip: &t!("tags-picker-filter-tip"),
        nothing: &|text: &str| t!("tags-filter-nothing", "text" => text.to_owned()),
    };
    let picked = crate::chrome::picker(ui, "entity_info_tag", shown, current.as_ref(), &choices, &says);
    if let Some(tag) = picked {
        tools.cancel();
        doc.tag_selection(tag);
    }
}

/// The selected group's or component's name, editable: it names the part in the cut list.
pub(crate) fn name_field(ui: &mut egui::Ui, doc: &mut Document, instance: woodsketch_doc::InstanceId) {
    let key = egui::Id::unique(("entity_info_name", instance));
    let current = doc.instance_name(instance).unwrap_or_default().to_owned();
    // While typing, keep what's typed (even blank); otherwise show the drawing's name.
    let mut text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or(current);
    ui.horizontal(|ui| {
        let named_0 = ui.label(t!("entity-name"));
        let response = ui.add(egui::TextEdit::singleline(&mut text).desired_width(150.0)).labelled_by(named_0.id);
        if response.changed() {
            doc.rename_instance(instance, &text);
        }
        if response.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(key));
        }
    });
}

/// The Entity Info field with a text note's words.
pub(crate) fn note_field_id(note: woodsketch_doc::GuideId) -> egui::Id {
    egui::Id::unique(("entity_info_note", note))
}

fn note_field(ui: &mut egui::Ui, doc: &mut Document, note: woodsketch_doc::GuideId) {
    let key = note_field_id(note);
    let current = doc.note_text(note).unwrap_or_default().to_owned();
    // While typing, keep what's typed (even blank); otherwise show the drawing's words.
    let mut text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or(current);
    let named_1 = ui.label(t!("entity-text"));
    let response = ui.add(egui::TextEdit::multiline(&mut text).id(key).desired_rows(2).desired_width(f32::INFINITY)).labelled_by(named_1.id);
    if response.changed() {
        doc.set_note_text(note, &text);
    }
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(key));
    }
}

fn dimension_length(doc: &Document, id: woodsketch_doc::GuideId) -> Option<f64> {
    match doc.model().guide(id)? {
        woodsketch_doc::Guide::Dimension { a, b, .. } => Some(a.distance(*b)),
        _ => None,
    }
}

/// A tag being dragged in the Tags panel.
#[derive(Clone, Copy)]
struct Dragged(TagId);

/// A row a dragged tag can be dropped on, moving it into `folder` (`None`: the top level). The row
/// is outlined while a tag is held over it.
fn drop_target(ui: &egui::Ui, row: &egui::Response, folder: Option<TagId>, changes: &mut Vec<Change>) {
    let Some(dragged) = row.dnd_hover_payload::<Dragged>() else { return };
    if Some(dragged.0) == folder {
        return;
    }
    let stroke = egui::Stroke::new(1.5, ui.visuals().selection.stroke.color);
    ui.painter().rect_stroke(row.rect.expand(1.0), 3.0, stroke, egui::StrokeKind::Outside);
    if let Some(dragged) = row.dnd_release_payload::<Dragged>() {
        changes.push(Change::Move(dragged.0, folder));
    }
}

/// The dragged tag's name, following the pointer.
fn dragging_label(ui: &egui::Ui, name: &str) {
    let Some(pointer) = ui.ctx().pointer_interact_pos() else { return };
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    egui::Area::new(egui::Id::unique("dragged_tag")).order(egui::Order::Tooltip).fixed_pos(pointer + egui::vec2(12.0, 4.0)).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            // `Extend`, or the name wraps to a character a line: an `Area` beside the pointer has
            // no width of its own to lay out against, and a plain label takes that as nearly none
            // (reported from the app, as a tall thin column spelling the tag downwards).
            ui.add(egui::Label::new(format!("{} {name}", ph::TAG)).wrap_mode(egui::TextWrapMode::Extend));
        });
    });
}
