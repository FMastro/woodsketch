//! Keyboard input, SketchUp style: just type. Digits and length punctuation go to the
//! Measurements box; letters switch tools (unless a value is being typed); Enter submits.
//! Arrow keys lock an axis; tapping Ctrl on its own toggles copy in Move.

use eframe::egui;
use woodsketch_doc::{DefinitionKind, Document};
use woodsketch_tools::{Axis, ToolId, Tools};

use crate::viewport::Viewport;

#[derive(Default)]
pub struct Keyboard {
    ctrl_down: bool,
    /// Ctrl went down and nothing else happened yet: releasing it is a tap.
    ctrl_tap_pending: bool,
}

impl Keyboard {
    pub fn handle(&mut self, ctx: &egui::Context, doc: &mut Document, tools: &mut Tools, viewport: &mut Viewport) {
        // F1 is help wherever you are, even with a length half typed: it opens a tab and takes
        // nothing away from what you were doing, so it goes before the text-field guard below.
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            ctx.open_url(egui::OpenUrl::new_tab(crate::help::for_tool(tools.active())));
        }
        // The keyboard belongs to the drawing unless a text field is being typed in. Buttons
        // and other widgets don't keep focus: a focused button would swallow shortcuts and
        // re-press itself on Space or Enter.
        if ctx.text_edit_focused() {
            return;
        }
        if let Some(focused) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(focused));
        }
        // Walking: W A S D and the arrows walk (the viewport reads them), Esc stops.
        let walking = tools.active() == ToolId::Walk;
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            // Follow Ctrl in event order, so even a tap within one frame registers.
            match &event {
                egui::Event::ModifiersChanged(modifiers) => self.track_ctrl(modifiers.command, tools),
                // Ctrl's own press and release are the tap itself, so they mustn't cancel it.
                // egui reports the modifier keys as `ControlLeft` / `ControlRight` presses as
                // well as in `ModifiersChanged`, and a held Ctrl repeats.
                egui::Event::Key { key: egui::Key::ControlLeft | egui::Key::ControlRight, .. } => {}
                // Ctrl+C, Ctrl+X and Ctrl+V arrive as these rather than key presses; they aren't taps.
                egui::Event::Key { pressed: true, .. }
                | egui::Event::PointerButton { pressed: true, .. }
                | egui::Event::Copy
                | egui::Event::Cut
                | egui::Event::Paste(_) => {
                    self.ctrl_tap_pending = false;
                }
                _ => {}
            }
            match event {
                // Copies stay inside WoodSketch; a note goes on the system clipboard too, since egui
                // only reports Ctrl+V while it holds text.
                egui::Event::Copy => {
                    tools.copy(doc);
                    note_copy(ctx, tools);
                }
                egui::Event::Cut => {
                    tools.cut(doc);
                    note_copy(ctx, tools);
                }
                egui::Event::Paste(_) if ctx.input(|i| i.modifiers.shift) => tools.paste_in_place(doc),
                egui::Event::Paste(_) => tools.paste(doc),
                egui::Event::Text(text) if walking && !tools.is_typing() && text.chars().all(|c| "wasdqefWASDQEF".contains(c)) => {}
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } if walking => tools.activate(ToolId::Select),
                egui::Event::Key { key: egui::Key::ArrowUp | egui::Key::ArrowDown | egui::Key::ArrowLeft | egui::Key::ArrowRight, .. } if walking => {}
                egui::Event::Text(text) => {
                    for c in text.chars() {
                        // A text note's words take letters and spaces too.
                        if tools.is_typing() || Tools::starts_value(c) || tools.takes_text(doc) {
                            tools.type_char(c);
                        } else if c == 'g' {
                            // SketchUp's Make Component shortcut.
                            tools.make_group(doc, DefinitionKind::Component);
                        } else if c == 'Z' {
                            viewport.request_zoom_extents();
                        } else if c == 'w' && tools.active() == ToolId::Board && tools.board().is_busy() {
                            // Halfway through a board W mirrors it; otherwise it picks the Board tool.
                            tools.board_mut().mirror();
                        } else if let Some(tool) = ToolId::from_shortcut(c) {
                            tools.activate(tool);
                        }
                    }
                }
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    let command = modifiers.command;
                    match key {
                        egui::Key::Enter => tools.enter(doc),
                        egui::Key::Backspace if tools.is_typing() => tools.backspace(),
                        egui::Key::Escape => tools.escape(doc),
                        egui::Key::Delete if !tools.is_typing() => {
                            tools.cancel();
                            doc.erase_selection();
                        }
                        // Carrying a paste: hold it by the next corner round. (Walk reads these
                        // as up and down, and has nothing carried, so it never sees them here.)
                        egui::Key::PageDown => {
                            tools.step_grab_point(true);
                        }
                        egui::Key::PageUp => {
                            tools.step_grab_point(false);
                        }
                        // SketchUp's axis-lock keys.
                        egui::Key::ArrowRight => tools.lock_axis(Axis::X),
                        egui::Key::ArrowLeft => tools.lock_axis(Axis::Y),
                        egui::Key::ArrowUp | egui::Key::ArrowDown => tools.lock_axis(Axis::Z),
                        egui::Key::Z if command && modifiers.shift => redo(doc, tools),
                        egui::Key::Z if command => undo(doc, tools),
                        egui::Key::Y if command => redo(doc, tools),
                        egui::Key::A if command => doc.select_all(),
                        egui::Key::G if command => tools.make_group(doc, DefinitionKind::Group),
                        egui::Key::D if command => tools.duplicate(doc),
                        // SketchUp for Windows also binds Zoom Extents to Ctrl+Shift+E.
                        egui::Key::E if command && modifiers.shift => viewport.request_zoom_extents(),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// egui reports no key events for modifiers alone, so a Ctrl tap is Ctrl going down, then
    /// up, with no key press or click in between.
    fn track_ctrl(&mut self, ctrl: bool, tools: &mut Tools) {
        match (self.ctrl_down, ctrl) {
            (false, true) => self.ctrl_tap_pending = true,
            (true, false) if self.ctrl_tap_pending => {
                self.ctrl_tap_pending = false;
                tools.ctrl_tap();
            }
            _ => {}
        }
        self.ctrl_down = ctrl;
    }
}

fn undo(doc: &mut Document, tools: &mut Tools) {
    tools.cancel();
    doc.undo();
}

fn redo(doc: &mut Document, tools: &mut Tools) {
    tools.cancel();
    doc.redo();
}

/// Put a note of what was copied on the system clipboard.
pub(crate) fn note_copy(ctx: &egui::Context, tools: &Tools) {
    if tools.can_paste() {
        ctx.copy_text("WoodSketch drawing parts (paste them in WoodSketch)".into());
    }
}
