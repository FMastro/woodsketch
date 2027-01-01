//! New / Open / Save / Save As, the window title, and "save changes?" before losing work.

use std::path::{Path, PathBuf};

use eframe::egui;
use woodsketch_doc::export::{self, ExportUnits};
use woodsketch_doc::file::{self, EXTENSION, OLD_EXTENSION};
use woodsketch_doc::flat;
use woodsketch_doc::obj;
use woodsketch_doc::units::Units;
use woodsketch_doc::{Document, Scene};
use woodsketch_i18n::t;

/// Something that would discard the drawing, waiting on the "save changes?" answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Discard {
    New,
    /// Start a new drawing that shows lengths in these units (the Start page's New cards).
    NewIn(woodsketch_doc::units::Units),
    Open,
    /// Open the drawing at this place in the recent list.
    OpenRecent(usize),
    /// Build and open the sample at this place in `woodsketch_doc::samples::SAMPLES`.
    Sample(usize),
    Close,
    /// Install the downloaded update and restart.
    RestartToUpdate,
}

#[derive(Default)]
pub struct Files {
    /// Where the drawing was last saved or opened from.
    pub path: Option<PathBuf>,
    /// The document's model version when last saved or opened; anything else is unsaved.
    saved_version: u64,
    /// Waiting for "save changes?" before doing this.
    pending: Option<Discard>,
    /// An error to show (failed to open or save).
    error: Option<String>,
    /// The last error shown, kept for a problem report.
    pub last_error: Option<String>,
    /// Set once the user has agreed to close, so the next close request goes through.
    closing: bool,
    title: String,
    /// The name for an unsaved drawing opened from another format (a SketchUp model).
    pub name_hint: Option<String>,
}

impl Files {
    pub fn mark_saved(&mut self, doc: &Document) {
        self.saved_version = doc.model_version();
    }

    /// Count the drawing as unsaved (recovered after a crash).
    pub fn mark_unsaved(&mut self) {
        self.saved_version = u64::MAX;
    }

    pub fn is_dirty(&self, doc: &Document) -> bool {
        doc.model_version() != self.saved_version
    }

    pub fn name(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_stem)
            .map(|s| s.to_string_lossy().into_owned())
            .or_else(|| self.name_hint.clone())
            .unwrap_or_else(|| t!("files-untitled"))
    }

    /// Write the drawing to `path` and remember it as the drawing's file.
    pub fn save_to(&mut self, doc: &Document, path: &Path) -> Result<(), String> {
        crate::autosave::write_safely(path, file::to_string(doc.scene()))
            .map_err(|e| t!("files-save-failed", "path" => path.display().to_string(), "error" => e.to_string()))?;
        self.path = Some(path.to_owned());
        self.mark_saved(doc);
        Ok(())
    }

    /// Read a SketchUp model (`.skp`) as a new drawing; also says how many faces were left out.
    pub fn read_sketchup(path: &Path) -> Result<(Document, usize), String> {
        let bytes = std::fs::read(path).map_err(|e| t!("files-open-failed", "path" => path.display().to_string(), "error" => e.to_string()))?;
        let imported = woodsketch_doc::skp::read(&bytes).map_err(|e| e.to_string())?;
        Ok((Document::from_scene(imported.scene), imported.skipped_faces))
    }

    /// Read an OBJ model, with the colors from the MTL file it names if that is beside it; also
    /// says how many faces were left out. Its numbers are read in the units the app is showing,
    /// unless WoodSketch wrote it and said which.
    pub fn read_obj(path: &Path) -> Result<(Scene, usize), String> {
        let read = |path: &Path| std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let text = read(path).map_err(|e| t!("files-open-failed", "path" => path.display().to_string(), "error" => e.to_string()))?;
        let mtl = obj::material_library(&text).and_then(|name| read(&path.with_file_name(name)).ok());
        let units = match woodsketch_doc::units::units() {
            // Feet are how an inch is written, not a thing to measure in, so a file with no unit
            // of its own is read in inches either way.
            Units::Inches | Units::FeetInches => ExportUnits::Inches,
            Units::Millimeters => ExportUnits::Millimeters,
        };
        let name = path.file_stem().map_or_else(|| t!("files-untitled"), |s| s.to_string_lossy().into_owned());
        let imported = obj::read(&text, mtl.as_deref(), &name, units);
        Ok((imported.scene, imported.skipped_faces))
    }

    /// Read a DXF drawing, and say which entity types were left behind. Its numbers are read in
    /// the units the file names (`$INSUNITS`) and in the app's own where it names none.
    ///
    /// A DWG is refused here rather than attempted: the format is undocumented and every open
    /// reader of it is GPL, which this cannot link against (`docs/BACKLOG.md`). Saying so is the
    /// whole of the handling, because the alternative is a file that opens to nothing.
    pub fn read_dxf(path: &Path) -> Result<(Scene, std::collections::BTreeMap<String, usize>), String> {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dwg")) {
            return Err(t!("files-dwg-not-read"));
        }
        let bytes = std::fs::read(path).map_err(|e| t!("files-open-failed", "path" => path.display().to_string(), "error" => e.to_string()))?;
        let text = String::from_utf8_lossy(&bytes);
        let units = match woodsketch_doc::units::units() {
            // Feet are how an inch is written, not a thing to measure in, so a file with no unit
            // of its own is read in inches either way.
            Units::Inches | Units::FeetInches => ExportUnits::Inches,
            Units::Millimeters => ExportUnits::Millimeters,
        };
        let name = path.file_stem().map_or_else(|| t!("files-untitled"), |s| s.to_string_lossy().into_owned());
        let imported = woodsketch_doc::dxf::read(&text, &name, units);
        Ok((imported.scene, imported.skipped))
    }

    /// Read a drawing from `path`.
    pub fn read(path: &Path) -> Result<Document, String> {
        let text = std::fs::read_to_string(path).map_err(|e| t!("files-open-failed", "path" => path.display().to_string(), "error" => e.to_string()))?;
        let scene = file::from_str(&text).map_err(|e| e.to_string())?;
        Ok(Document::from_scene(scene))
    }

    pub fn show_error(&mut self, error: String) {
        self.last_error = Some(error.clone());
        self.error = Some(error);
    }

    /// Ask before discarding unsaved work; returns whether `action` can happen right away.
    pub fn request(&mut self, doc: &Document, action: Discard) -> bool {
        if self.is_dirty(doc) {
            self.pending = Some(action);
            false
        } else {
            true
        }
    }

    /// The window is closing: let it, or hold it while asking about unsaved changes.
    pub fn on_close_requested(&mut self, ctx: &egui::Context, doc: &Document) {
        if !self.closing && !self.request(doc, Discard::Close) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    /// Keep the window title as "Name* - WoodSketch".
    pub fn update_title(&mut self, ctx: &egui::Context, doc: &Document) {
        let dirty = if self.is_dirty(doc) { "*" } else { "" };
        let title = t!("files-window-title", "name" => self.name(), "dirty" => dirty);
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// The "save changes?" and error dialogs. Returns the action to carry out now, if any.
    pub fn dialogs(&mut self, ctx: &egui::Context) -> Option<FileAction> {
        let mut action = None;
        if let Some(error) = self.error.clone() {
            egui::Modal::new(egui::Id::unique("file_error")).show(ctx, |ui| {
                ui.set_max_width(360.0);
                ui.label(error);
                if ui.button(t!("files-ok")).clicked() {
                    self.error = None;
                }
            });
        }
        if let Some(pending) = self.pending {
            egui::Modal::new(egui::Id::unique("save_changes")).show(ctx, |ui| {
                ui.set_max_width(320.0);
                ui.heading(t!("files-save-changes"));
                ui.label(t!("files-save-changes-question", "name" => self.name()));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(t!("files-save")).clicked() {
                        action = Some(FileAction::SaveThen(pending));
                        self.pending = None;
                    }
                    if ui.button(t!("files-dont-save")).clicked() {
                        action = Some(FileAction::Discard(pending));
                        self.pending = None;
                    }
                    if ui.button(t!("files-cancel")).clicked() {
                        self.pending = None;
                    }
                });
            });
        }
        action
    }

    /// Whether a dialog is up (the drawing shouldn't take keyboard input meanwhile).
    pub fn is_asking(&self) -> bool {
        self.pending.is_some() || self.error.is_some()
    }

    /// Let the window close, now that the user has decided about unsaved changes.
    pub fn close(&mut self, ctx: &egui::Context) {
        self.closing = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// What to do after the "save changes?" dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    SaveThen(Discard),
    Discard(Discard),
}

/// Show a native dialog, and take the keyboard back when it closes.
///
/// A dialog here is opened with no owner window, because owning one means handing `rfd` a window
/// handle and the only way to build one is `unsafe`, which is forbidden across this workspace. An
/// unowned dialog on Windows leaves the window it came from without the keyboard when it closes:
/// the mouse still orbits the drawing and the menus still open, so nothing looks wrong, but every
/// shortcut silently does nothing until you click in the window or leave it and come back. That
/// reads as a broken keyboard rather than as lost focus, and it was reported as one -- opening a
/// drawing and then pressing T, which did nothing until the reporter alt-tabbed away and back. So
/// every native dialog goes through here, and the window asks for the keyboard the moment the
/// dialog is gone.
///
/// The ceremony is the point: a dialog function that takes the [`egui::Context`] can't be written
/// without the means to ask, and nothing calls `rfd` outside this module.
fn asking<T>(ctx: &egui::Context, dialog: impl FnOnce() -> Option<T>) -> Option<T> {
    let picked = dialog();
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    picked
}

/// The native dialog for choosing where to save.
pub fn save_dialog(ctx: &egui::Context, current: Option<&Path>) -> Option<PathBuf> {
    let name = current.and_then(Path::file_name).map_or_else(|| format!("{}.{EXTENSION}", t!("files-untitled")), |n| n.to_string_lossy().into_owned());
    let mut dialog = rfd::FileDialog::new().add_filter(t!("files-filter-drawing"), &[EXTENSION]).set_file_name(name);
    if let Some(dir) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(dir);
    }
    asking(ctx, || dialog.save_file())
}

/// The native dialog for choosing a drawing to open.
pub fn open_dialog(ctx: &egui::Context, current: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .add_filter(t!("files-filter-drawings-and-skp"), &[EXTENSION, OLD_EXTENSION, SKETCHUP])
        .add_filter(t!("files-filter-drawing"), &[EXTENSION, OLD_EXTENSION])
        .add_filter(t!("files-filter-sketchup"), &[SKETCHUP]);
    if let Some(dir) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(dir);
    }
    asking(ctx, || dialog.pick_file())
}

/// The native dialog for choosing where to put something the app writes beside a drawing (a cut
/// list, a cut sheet, the build sheets), named `name` and filtered to its one kind.
pub fn write_dialog(ctx: &egui::Context, label: &str, ext: &str, name: &str) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new().add_filter(label, &[ext]).set_file_name(name);
    asking(ctx, || dialog.save_file())
}

/// An export format (File > Export): a 3D model, or each part flat for CNC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Obj,
    Stl,
    Dxf,
    Svg,
}

impl ExportFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Obj => "obj",
            Self::Stl => "stl",
            Self::Dxf => "dxf",
            Self::Svg => "svg",
        }
    }
}

/// Write the drawing to `path` (an OBJ also gets its `.mtl` alongside).
pub fn export_to(doc: &Document, path: &Path, format: ExportFormat, units: ExportUnits) -> Result<(), String> {
    let fail = |e: std::io::Error| t!("files-export-failed", "path" => path.display().to_string(), "error" => e.to_string());
    match format {
        ExportFormat::Stl => std::fs::write(path, export::to_stl(doc.scene(), units)).map_err(fail),
        ExportFormat::Dxf => std::fs::write(path, flat::to_dxf(&flat::flat_parts(doc.scene()), units)).map_err(fail),
        ExportFormat::Svg => std::fs::write(path, flat::to_svg(&flat::flat_parts(doc.scene()), units)).map_err(fail),
        ExportFormat::Obj => {
            let mtl_path = path.with_extension("mtl");
            let mtl_name = mtl_path.file_name().map_or_else(|| "materials.mtl".into(), |n| n.to_string_lossy().into_owned());
            let (obj, mtl) = export::to_obj(doc.scene(), units, &mtl_name);
            std::fs::write(path, obj).map_err(fail)?;
            std::fs::write(&mtl_path, mtl).map_err(fail)
        }
    }
}

/// The native dialog for choosing where to export, named after the drawing.
pub fn export_dialog(ctx: &egui::Context, current: Option<&Path>, format: ExportFormat) -> Option<PathBuf> {
    let ext = format.extension();
    let stem = current.and_then(Path::file_stem).map_or_else(|| t!("files-untitled"), |s| s.to_string_lossy().into_owned());
    let label = match format {
        ExportFormat::Obj => "OBJ model",
        ExportFormat::Stl => "STL model",
        ExportFormat::Dxf => "DXF drawing",
        ExportFormat::Svg => "SVG drawing",
    };
    let mut dialog = rfd::FileDialog::new().add_filter(label, &[ext]).set_file_name(format!("{stem}.{ext}"));
    if let Some(dir) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(dir);
    }
    asking(ctx, || dialog.save_file())
}

/// How many drawings File > Open Recent lists.
pub const RECENT_COUNT: usize = 10;

/// Put `path` first in the recent list (once), keeping the newest [`RECENT_COUNT`].
pub fn remember(recent: &mut Vec<PathBuf>, path: &Path) {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    recent.retain(|p| *p != path);
    recent.insert(0, path);
    recent.truncate(RECENT_COUNT);
}

/// SketchUp's file extension.
pub const SKETCHUP: &str = "skp";

/// Whether `path` is a SketchUp model.
pub fn is_sketchup(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(SKETCHUP))
}

/// The native dialog for choosing a SketchUp model to import.
pub fn import_dialog(ctx: &egui::Context, current: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().add_filter(t!("files-filter-sketchup"), &[SKETCHUP]);
    if let Some(dir) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(dir);
    }
    asking(ctx, || dialog.pick_file())
}

/// The pictures a reference image can be read from: what `doc::image` can decode.
pub const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "jpe"];

/// The native dialog for choosing a picture to build over.
pub fn picture_dialog(ctx: &egui::Context, current: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().add_filter(t!("files-filter-picture"), &PICTURES);
    if let Some(dir) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(dir);
    }
    asking(ctx, || dialog.pick_file())
}

/// OBJ's file extension.
pub const OBJ: &str = "obj";

/// Whether `path` is an OBJ model.
pub fn is_obj(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(OBJ))
}

/// The native dialog for the Start page's Import: either kind of model, told apart afterwards by
/// [`is_obj`].
pub fn model_dialog(ctx: &egui::Context, current: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .add_filter(t!("files-filter-models"), &[SKETCHUP, OBJ])
        .add_filter(t!("files-filter-sketchup"), &[SKETCHUP])
        .add_filter(t!("files-filter-obj"), &[OBJ]);
    if let Some(dir) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(dir);
    }
    asking(ctx, || dialog.pick_file())
}

/// The native dialog for choosing an OBJ model to import.
pub const DXF: &str = "dxf";

/// A DXF, and a DWG beside it so somebody choosing one is told why it can't be opened rather than
/// left wondering where their file went: see [`Files::read_dxf`].
pub fn dxf_dialog(ctx: &egui::Context, current: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().add_filter(t!("files-filter-dxf"), &[DXF, "dwg"]);
    if let Some(dir) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(dir);
    }
    asking(ctx, || dialog.pick_file())
}

pub fn obj_dialog(ctx: &egui::Context, current: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().add_filter(t!("files-filter-obj"), &[OBJ]);
    if let Some(dir) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(dir);
    }
    asking(ctx, || dialog.pick_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_drawings_newest_first_once_each() {
        let mut recent = Vec::new();
        for name in ["a.woodsketch", "b.woodsketch", "a.woodsketch"] {
            remember(&mut recent, Path::new(name));
        }
        let names: Vec<_> = recent.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["a.woodsketch", "b.woodsketch"]);
        for i in 0..20 {
            remember(&mut recent, Path::new(&format!("{i}.woodsketch")));
        }
        assert_eq!(recent.len(), RECENT_COUNT);
    }

    #[test]
    fn an_obj_is_told_from_a_sketchup_model_by_its_extension() {
        assert!(is_obj(Path::new("chair.obj")) && is_obj(Path::new("CHAIR.OBJ")));
        assert!(!is_obj(Path::new("chair.skp")) && !is_obj(Path::new("chair.mtl")) && !is_obj(Path::new("obj")));
    }
}
