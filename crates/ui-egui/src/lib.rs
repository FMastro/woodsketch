//! The WoodSketch window: a 3D viewport inside SketchUp-style chrome (`chrome.rs`).

mod autosave;
mod board;
mod building;
mod chrome;
pub mod crash;
mod cutlist;
mod entityinfo;
pub mod feedback;
pub mod files;
mod folds;
pub mod fonts;
mod gpu;
pub mod graphics;
pub mod help;
mod icons;
mod joinery;
mod keys;
mod materials;
mod modelinfo;
pub mod net;
mod outliner;
mod parametric;
mod part;
mod profile;
mod shadows;
pub mod start;
mod tags;
mod template;
mod text3d;
pub mod thumbs;
pub mod tray;
pub mod updates;
mod viewport;
mod watch;
pub mod window;

use std::path::{Path, PathBuf};

use eframe::egui;
use viewport::Viewport;
use woodsketch_doc::Document;
use woodsketch_i18n::t;
use woodsketch_tools::{ToolId, Tools};

/// Where the recent-drawings list is kept in eframe's settings.
const RECENT_KEY: &str = "recent_drawings";
/// Which tag folders each drawing was left folded (see [`folds`]).
const FOLDS_KEY: &str = "tag_folds";
/// Whether to check for updates at startup, in eframe's settings.
const UPDATES_KEY: &str = "check_updates";
/// The version that ran last, to say "Updated to ..." once after an update.
const LAST_VERSION_KEY: &str = "last_version";
/// Inches or millimeters (View > Units).
const UNITS_KEY: &str = "units";
/// Settings key for View > Theme.
const THEME_KEY: &str = "theme";
/// Which tray panels stand in the tray (Window > Default Tray), kept between runs.
const PANELS_KEY: &str = "tray_panels";
/// Which language the interface is in (View > Language). Absent means nobody has chosen, so the
/// computer's own language is followed; once chosen it is kept, because someone who picked English
/// on a Portuguese computer meant it.
const LANGUAGE_KEY: &str = "language";

pub struct WoodSketchApp {
    doc: Document,
    tools: Tools,
    keyboard: keys::Keyboard,
    tags: tags::TagsPanel,
    outliner: outliner::OutlinerPanel,
    materials: materials::MaterialsPanel,
    viewport: Viewport,
    files: files::Files,
    cut_list: cutlist::CutListWindow,
    model_info: modelinfo::ModelInfoWindow,
    text_3d: text3d::TextWindow,
    show_tray: bool,
    /// Which panels stand in the tray, and which somebody closed (Window > Default Tray).
    panels: tray::Tray,
    show_about: bool,
    /// Help > Report a Problem / Send Feedback.
    feedback: feedback::FeedbackWindow,
    /// The graphics card and driver, for a problem report.
    graphics: String,
    /// What the graphics card last complained about, instead of panicking over it.
    gpu: gpu::Trouble,
    /// The note this run leaves about the backend it drew with, so a backend that goes wrong
    /// isn't the one the next run starts on (#13).
    backend: graphics::Record,
    /// A backend given up on, if this run stepped off one: said in the status bar until read,
    /// because a quiet change of backend is a mystery.
    fell_back: Option<String>,
    /// View > Theme, as last seen (saved with the settings).
    theme: egui::ThemePreference,
    /// How big the window is now, written down when it closes so the next run opens at that
    /// size (see [`window`]). `None` while it is maximized: that is a way of looking at the
    /// drawing for a moment, not the size somebody chose.
    window_size: Option<[f32; 2]>,
    /// Units for File > Export.
    export_units: woodsketch_doc::export::ExportUnits,
    /// Drawings opened or saved lately, newest first (File > Open Recent); kept between runs.
    recent: Vec<PathBuf>,
    /// Which tag folders each drawing was left folded, so its tree opens the shape it was left
    /// in even though folding is not an edit and so is never saved on its own (see [`folds`]).
    folds: folds::Folds,
    /// Writes unsaved changes now and then, for recovery after a crash.
    autosave: autosave::Autosave,
    /// Drawings autosaved by a session that crashed, offered back at start.
    leftovers: Vec<autosave::Leftover>,
    /// Where a crash is saved (the settings folder; none in tests), and the one the last session
    /// left, offered for a report at start.
    crash_dir: Option<PathBuf>,
    crash: Option<woodsketch_doc::feedback::Crash>,
    /// Autosave failed once (shown once, not every interval).
    /// The updater the app binary plugs in (none in tests or builds without one).
    updater: Option<updates::Updater>,
    /// Check for updates at startup (a setting, kept between runs).
    check_updates: bool,
    /// This is the first run after an update: the status bar says so, with a link to what's new.
    /// The version that ran before this one, when it was a different one: What's New then shows
    /// everything between it and now, not just this version.
    updated_from: Option<String>,
    /// What's New is open.
    show_changes: bool,
    /// Whether the startup check has run, and whether the user asked for the last one.
    update_started: bool,
    update_asked: bool,
    autosave_failed: bool,
    /// Watches the open drawing's file, so changes made outside WoodSketch show up.
    watch: watch::Watch,
    /// The file changed outside and there are unsaved changes here: waiting on the answer.
    reload_asking: bool,
    /// Reloaded just now, to say so in the status bar for a moment.
    reloaded: Option<std::time::Instant>,
    /// The Start page (New, Open, Recent, Samples), over the drawing at startup.
    start: start::StartPage,
    /// Pictures for the Start page's cards, drawn on a thread of their own.
    thumbs: thumbs::Thumbnails,
    /// A sample being built on a thread, if one is.
    building: Option<building::Building>,
}

impl WoodSketchApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Inches or millimeters, as last chosen.
        if let Some(units) = cc.storage.and_then(|s| eframe::get_value(s, UNITS_KEY)) {
            woodsketch_doc::units::set_units(units);
        }
        let render_state = cc.wgpu_render_state.as_ref().expect("WoodSketch needs eframe's wgpu renderer");
        fonts::install(&cc.egui_ctx);
        // Light and dark looks, and the one last chosen (View > Theme; light at first).
        cc.egui_ctx.set_visuals_of(egui::Theme::Light, chrome::visuals(false));
        cc.egui_ctx.set_visuals_of(egui::Theme::Dark, chrome::visuals(true));
        // Scroll bars that take their own width, not egui's floating ones, which are drawn
        // *over* the content at the right edge -- exactly where a tray row keeps its buttons.
        // The bar sat on top of the ✕ that deletes a tag, so a drawing with enough tags to
        // scroll was a drawing whose tags couldn't be deleted (reported from the app). A solid
        // bar shortens the rows instead of covering them, and it is what a desktop app looks
        // like anyway.
        cc.egui_ctx.all_styles_mut(|style| style.spacing.scroll = egui::style::ScrollStyle::solid());
        let theme = cc.storage.and_then(|s| eframe::get_value::<String>(s, THEME_KEY));
        let theme = chrome::THEMES.iter().find(|(_, key)| Some(*key) == theme.as_deref()).map_or(egui::ThemePreference::Light, |(t, _)| *t);
        cc.egui_ctx.set_theme(theme);
        // The language last chosen, or the computer's own if nobody has chosen yet. A saved
        // language that no longer exists falls back to English rather than to nothing, which is
        // what `set_language` returning false is for.
        match cc.storage.and_then(|s| eframe::get_value::<String>(s, LANGUAGE_KEY)) {
            Some(chosen) => {
                if !woodsketch_i18n::set_language(&chosen) {
                    woodsketch_i18n::set_language(woodsketch_i18n::BASE);
                }
            }
            // Tests have no storage, so they take this path: `system_language` is English unless
            // the machine running them says otherwise, which is why the tests that care about a
            // language set one themselves rather than trusting the default here.
            None => {
                woodsketch_i18n::set_language(woodsketch_i18n::system_language());
            }
        }
        // Autosave only for the real app (tests have no settings storage).
        let dir = cc.storage.is_some().then(|| eframe::storage_dir("WoodSketch")).flatten().map(|d| d.join("autosave"));
        let autosave = autosave::Autosave::new(dir);
        let leftovers = autosave.leftovers();
        let crash_dir = cc.storage.is_some().then(|| eframe::storage_dir("WoodSketch")).flatten();
        // A panic the last run saved, or failing that a run that stopped leaving nothing behind at
        // all: a graphics driver taking the process down, running out of memory, a stack overflow.
        let crash = crash_dir.as_deref().and_then(|dir| crash::left(dir).or_else(|| crash::stopped(dir)));
        // Pictures for the Start page live beside the autosaves and the crash report.
        let thumb_dir = crash_dir.as_deref().map(|d| d.join("thumbnails"));
        // Which backend really started, written down beside them for the next run to read.
        let backend = graphics::Record::new(crash_dir.as_deref(), render_state.adapter.get_info().backend);
        Self {
            // A drawing made here carries the units it's shown in, which `set_units` above took
            // from the settings.
            doc: Document::new_in(woodsketch_doc::units::units()),
            window_size: None,
            tools: Tools::default(),
            keyboard: keys::Keyboard::default(),
            tags: tags::TagsPanel::default(),
            outliner: outliner::OutlinerPanel::default(),
            materials: materials::MaterialsPanel::default(),
            viewport: Viewport::new(render_state),
            files: files::Files::default(),
            cut_list: cutlist::CutListWindow::default(),
            model_info: modelinfo::ModelInfoWindow::default(),
            text_3d: text3d::TextWindow::default(),
            show_tray: true,
            panels: cc.storage.and_then(|s| eframe::get_value(s, PANELS_KEY)).unwrap_or_default(),
            show_about: false,
            feedback: feedback::FeedbackWindow::default(),
            theme,
            graphics: gpu::describe(&render_state.adapter),
            // Takes over from wgpu's handler, which panics: a driver that fails one frame used to
            // close the window (#13). The note goes with it, so a complaint the app doesn't
            // survive still moves the next run onto another backend (#22).
            gpu: gpu::Trouble::watch(&render_state.device, {
                let note = backend.note();
                move |said| note.trouble(said)
            }),
            backend,
            fell_back: None,
            export_units: woodsketch_doc::export::ExportUnits::Inches,
            recent: cc.storage.and_then(|s| eframe::get_value(s, RECENT_KEY)).unwrap_or_default(),
            folds: cc.storage.and_then(|s| eframe::get_value(s, FOLDS_KEY)).unwrap_or_default(),
            autosave,
            leftovers,
            crash_dir,
            crash,
            autosave_failed: false,
            watch: watch::Watch::default(),
            reload_asking: false,
            reloaded: None,
            updater: None,
            check_updates: cc.storage.and_then(|s| eframe::get_value(s, UPDATES_KEY)).unwrap_or(true),
            updated_from: cc.storage.and_then(|s| eframe::get_value::<String>(s, LAST_VERSION_KEY)).filter(|last| last != updates::VERSION),
            show_changes: false,
            update_started: false,
            update_asked: false,
            // Over the drawing at startup for the real app. Tests drive the app with no storage,
            // and would otherwise have to clear the page before every one of them.
            start: start::StartPage { open: cc.storage.is_some() },
            thumbs: thumbs::Thumbnails::new(cc.wgpu_render_state.as_ref(), thumb_dir),
            building: None,
        }
    }

    /// Replace the drawing (New or Open), resetting everything that pointed into the old one.
    fn replace_document(&mut self, doc: Document, path: Option<PathBuf>) {
        // The drawing going off screen: how its tree was folded, before its path is gone.
        self.remember_folds();
        // The drawing on screen decides the units. One saved before they were kept says nothing,
        // and keeps whatever the app is set to rather than being rewritten on open.
        if let Some(units) = doc.scene().units {
            woodsketch_doc::units::set_units(units);
        }
        self.doc = doc;
        // A drawing opens on Select, as a fresh window does. Keeping the last tool means the
        // Eraser or the Paint Bucket is live over somebody else's drawing the moment it appears,
        // and a click meant to look around changes it.
        self.tools.activate(ToolId::Select);
        self.tools.active_material = None;
        self.tags = tags::TagsPanel::default();
        self.outliner = outliner::OutlinerPanel::default();
        self.materials = materials::MaterialsPanel::default();
        self.viewport.document_replaced(&self.doc);
        self.files.path = path;
        self.files.name_hint = None;
        self.files.mark_saved(&self.doc);
        self.autosave.clear();
        self.watch.stamped(self.files.path.as_deref());
        self.reload_asking = false;
        self.reloaded = None;
        self.start.open = false;
        self.fold_as_left();
    }

    /// Write down which tag folders the drawing on screen has folded, so it opens that way next
    /// time. Called where the settings are written and whenever a drawing is put away: folding
    /// is not an edit, so there is no save of the drawing itself to carry it.
    pub fn remember_folds(&mut self) {
        if let Some(path) = self.files.path.clone() {
            self.folds.remember(&path, self.doc.closed_folders());
        }
    }

    /// Fold the drawing's tag tree the way this machine last left this file, if it has seen it.
    fn fold_as_left(&mut self) {
        if let Some(path) = self.files.path.clone()
            && let Some(closed) = self.folds.closed_in(&path)
        {
            self.doc.fold_folders(&closed);
        }
    }

    /// Put the Start page over the drawing (File > Start Page). The drawing is left alone, so
    /// Esc comes straight back to it with nothing lost.
    pub fn show_start_page(&mut self) {
        self.tools.cancel();
        self.start.open = true;
    }

    /// Whether the Start page is up. For tests: that it stays up when a pick opens nothing is
    /// the whole of the behaviour, and no widget says so by itself.
    pub fn start_page_open(&self) -> bool {
        self.start.open
    }

    /// Fit the whole drawing in the view (Zoom Extents).
    pub fn zoom_extents(&mut self) {
        self.viewport.request_zoom_extents();
    }

    /// Start a new, empty drawing (without asking about unsaved changes), in the units last used.
    pub fn new_document(&mut self) {
        self.new_document_in(woodsketch_doc::units::units());
    }

    /// Start a new, empty drawing in `units`, which it then carries (File > New in inches or
    /// millimeters, and the Start page's two New cards).
    pub fn new_document_in(&mut self, units: woodsketch_doc::units::Units) {
        self.replace_document(Document::new_in(units), None);
    }

    /// Open the drawing at `path` (without asking about unsaved changes).
    pub fn open_path(&mut self, path: &Path) -> Result<(), String> {
        if files::is_sketchup(path) {
            // A new, unsaved drawing named after the model; saving asks where.
            let (doc, skipped) = files::Files::read_sketchup(path)?;
            self.replace_document(doc, None);
            self.files.name_hint = path.file_stem().map(|s| s.to_string_lossy().into_owned());
            self.files.mark_unsaved();
            self.viewport.request_zoom_extents();
            files::remember(&mut self.recent, path);
            if skipped > 0 {
                self.files.show_error(t!("app-opened-skipped", "count" => skipped));
            }
            return Ok(());
        }
        let doc = files::Files::read(path)?;
        self.replace_document(doc, Some(path.to_owned()));
        files::remember(&mut self.recent, path);
        Ok(())
    }

    /// Add a SketchUp model to the drawing, where it was in its own file, selected; one undo step.
    pub fn import_sketchup(&mut self, path: &Path) -> Result<(), String> {
        let (imported, skipped) = files::Files::read_sketchup(path)?;
        let clip = woodsketch_doc::clipboard::Clip::from_scene(imported.scene().clone()).ok_or_else(|| t!("app-skp-empty"))?;
        self.paste_imported(&clip, skipped);
        Ok(())
    }

    /// Add an OBJ model to the drawing, where it was in its own file, selected; one undo step.
    pub fn import_obj(&mut self, path: &Path) -> Result<(), String> {
        let (scene, skipped) = files::Files::read_obj(path)?;
        let clip = woodsketch_doc::clipboard::Clip::from_scene(scene).ok_or_else(|| t!("app-obj-empty"))?;
        self.paste_imported(&clip, skipped);
        Ok(())
    }

    /// Add a DXF drawing to this one, where it was in its own file, selected; one undo step.
    /// What the reader had no answer for is named rather than counted: somebody whose plan came
    /// in without its dimensions should be told which part is missing.
    pub fn import_dxf(&mut self, path: &Path) -> Result<(), String> {
        let (scene, skipped) = files::Files::read_dxf(path)?;
        let clip = woodsketch_doc::clipboard::Clip::from_scene(scene).ok_or_else(|| t!("app-dxf-empty"))?;
        self.tools.cancel();
        self.doc.paste(&clip, glam::DVec3::ZERO);
        self.viewport.request_zoom_extents();
        if !skipped.is_empty() {
            let said: Vec<String> = skipped.iter().map(|(kind, count)| format!("{kind} ({count})")).collect();
            self.files.show_error(t!("app-dxf-left-out", "kinds" => said.join(", ")));
        }
        Ok(())
    }

    /// Bring a picture in as a reference image to build over, carried on the cursor until it is
    /// clicked down. The file's own name names the group, so the Outliner says which picture it is.
    pub fn import_reference_image(&mut self, path: &Path) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| t!("app-image-cant-read", "detail" => e.to_string()))?;
        let called = path.file_stem().map_or_else(|| t!("app-image-name"), |n| n.to_string_lossy().into_owned());
        self.tools.place_reference_image(&mut self.doc, bytes, &called).map_err(|detail| t!("app-image-cant-read", "detail" => detail))
    }

    /// Add a SketchUp or OBJ model to the drawing, whichever `path` is by its extension.
    pub fn import_model(&mut self, path: &Path) -> Result<(), String> {
        if files::is_obj(path) { self.import_obj(path) } else { self.import_sketchup(path) }
    }

    /// Paste a model read from another program's file where it was, saying if faces were left out.
    fn paste_imported(&mut self, clip: &woodsketch_doc::clipboard::Clip, skipped: usize) {
        self.tools.cancel();
        self.doc.paste(clip, glam::DVec3::ZERO);
        self.viewport.request_zoom_extents();
        if skipped > 0 {
            self.files.show_error(t!("app-imported-skipped", "count" => skipped));
        }
    }

    /// Keep track of how big the window is, so that [`Self::on_exit`] can write it down and the
    /// next run opens the same size (see [`window`]). Maximized doesn't count: it is a way of
    /// looking at the drawing, and the size underneath it is the one that was chosen.
    fn note_window_size(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            let viewport = i.viewport();
            if viewport.maximized != Some(true)
                && viewport.fullscreen != Some(true)
                && let Some(rect) = viewport.inner_rect
            {
                self.window_size = Some([rect.width(), rect.height()]);
            }
        });
    }

    /// Export the drawing to `path` in the File > Export units.
    pub fn export_to(&self, path: &Path, format: files::ExportFormat) -> Result<(), String> {
        files::export_to(&self.doc, path, format, self.export_units)
    }

    /// Save the drawing to `path`, which becomes its file.
    pub fn save_to(&mut self, path: &Path) -> Result<(), String> {
        self.remember_camera();
        self.files.save_to(&self.doc, path)?;
        self.autosave.clear();
        files::remember(&mut self.recent, path);
        // Our own write, so take it as current: otherwise the next check reads it back as a
        // change from outside.
        self.watch.stamped(Some(path));
        self.reload_asking = false;
        // The drawing on disk is a different drawing now, so its card gets a new picture.
        self.thumbs.changed(path);
        Ok(())
    }

    /// Read the open drawing's file again, as one undo step so Ctrl+Z goes back to what was on
    /// screen. The camera, the selection and the tray stay as they are: the point is to watch a
    /// drawing change while something else edits it, which a Zoom Extents would spoil.
    pub fn reload_from_file(&mut self) {
        let Some(path) = self.files.path.clone() else { return };
        match files::Files::read(&path) {
            Ok(fresh) => {
                self.tools.cancel();
                self.doc.reload_from(&fresh);
                // The tree keeps the shape it was in. The file that arrived may say nothing
                // about folds -- an assistant's edit rebuilds the drawing from its recipe -- and
                // watching a drawing change shouldn't unfold the panel you were working in.
                self.fold_as_left();
                self.files.mark_saved(&self.doc);
                self.viewport.drawing_reloaded();
                self.watch.settled(Some(&path));
                self.reload_asking = false;
                self.reloaded = Some(std::time::Instant::now());
            }
            Err(error) => {
                self.watch.settled(Some(&path));
                self.reload_asking = false;
                self.files.show_error(error);
            }
        }
    }

    /// Keep the drawing in the window and leave the file alone; the file as it now is counts as
    /// seen, so the same change isn't raised again (saving from here still overwrites it, which
    /// is what "Keep mine" means).
    fn keep_mine(&mut self) {
        self.watch.settled(self.files.path.as_deref());
        self.reload_asking = false;
    }

    /// Autosave into `dir` (and offer back what's already there), as the app does with its
    /// settings folder; for tests, which have none.
    /// Pretend this version replaced `version`, as storage says after an update; for tests.
    pub fn came_from_version(&mut self, version: &str) {
        self.updated_from = Some(version.to_owned());
    }

    pub fn use_autosave_folder(&mut self, dir: PathBuf) {
        self.autosave = autosave::Autosave::new(Some(dir));
        self.leftovers = self.autosave.leftovers();
    }

    /// Look for a crash the last session left in `dir` (as the app does in its settings folder);
    /// for tests.
    pub fn use_crash_folder(&mut self, dir: PathBuf) {
        // A panic first, since it says what happened; otherwise a run that stopped leaving nothing
        // behind, which is all there is to go on after a driver crash or running out of memory.
        self.crash = crash::left(&dir).or_else(|| crash::stopped(&dir));
        self.crash_dir = Some(dir);
    }

    /// After a crash (and any unsaved work offered back): offer to report it.
    fn offer_crash_report(&mut self, ctx: &egui::Context) {
        if !self.leftovers.is_empty() {
            return;
        }
        let Some(crash) = self.crash.clone() else { return };
        let (mut report, mut skip) = (false, false);
        egui::Modal::new(egui::Id::new("crash")).show(ctx, |ui| {
            ui.set_max_width(400.0);
            ui.heading(t!("app-crash-title"));
            // A panic names the fault and the place; a run that simply stopped has neither, and
            // saying it does would be promising a reader something the report can't carry.
            if crash.location.is_empty() {
                ui.label(t!("app-crash-note-quiet", "version" => crash.version.as_str()));
            } else {
                ui.label(t!("app-crash-note", "version" => crash.version.as_str()));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                report = ui.button(t!("app-crash-report")).clicked();
                skip = ui.button(t!("app-crash-not-now")).clicked();
            });
        });
        if report || skip {
            if report {
                self.feedback.start_crash(crash);
            }
            self.crash = None;
            if let Some(dir) = &self.crash_dir {
                crash::clear(dir);
            }
        }
    }

    /// Look at the open drawing's file on the next frame instead of waiting out the check
    /// interval (tests, and anywhere a reload is asked for rather than noticed).
    pub fn check_file_now(&mut self) {
        self.watch.check_now();
    }

    /// Just updated, so the status bar says so until it's dismissed or What's New is read.
    pub(crate) fn updated(&self) -> bool {
        self.updated_from.is_some()
    }

    /// The versions to show in What's New: the most recent few, whether it was opened after an
    /// update or from the Help menu. Releases come often enough that "since the version that ran
    /// last" was usually one note, which told you less than the list around it.
    pub(crate) fn changes_to_show(&self) -> Vec<updates::Release> {
        updates::recent(&updates::releases(updates::CHANGES)).to_vec()
    }

    /// Open What's New, and stop saying "Updated to ..." in the status bar: it's been read.
    pub(crate) fn read_the_changes(&mut self) {
        self.show_changes = true;
    }

    /// Whether a reload just happened, for the note in the status bar. It clears itself: while
    /// the file is being watched a repaint is already due every [`watch::INTERVAL`].
    pub(crate) fn reloaded_recently(&self) -> bool {
        self.reloaded.is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(5))
    }

    /// Check whether the open drawing's file changed outside WoodSketch, and reload it (or ask).
    fn watch_the_file(&mut self, ctx: &egui::Context) {
        let dirty = self.is_dirty();
        let (next, found) = self.watch.tick(self.files.path.as_deref(), dirty, std::time::Instant::now());
        if let Some(wait) = next {
            ctx.request_repaint_after(wait);
        }
        match found {
            Some(watch::Found::Reload) => self.reload_from_file(),
            Some(watch::Found::Ask) => self.reload_asking = true,
            None => {}
        }
        if !self.reload_asking {
            return;
        }
        let name = self.files.path.as_deref().and_then(Path::file_name).map_or_else(|| t!("app-the-drawing"), |n| n.to_string_lossy().into_owned());
        let (mut reload, mut keep) = (false, false);
        egui::Modal::new(egui::Id::new("reload")).show(ctx, |ui| {
            ui.set_max_width(400.0);
            ui.heading(t!("app-file-changed-title"));
            ui.label(t!("app-file-changed", "name" => name.as_str()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                reload = ui.button(t!("app-reload")).on_hover_text(t!("app-reload-hint")).clicked();
                keep = ui.button(t!("app-keep-mine")).on_hover_text(t!("app-keep-mine-hint")).clicked();
            });
        });
        if reload {
            self.reload_from_file();
        } else if keep {
            self.keep_mine();
        }
    }

    /// Put where the camera stands into the drawing, so a save writes the view with it. Called
    /// just before each write rather than as the camera moves: the drawing is then never a frame
    /// behind the screen, and nothing has to watch for a camera that moved.
    fn remember_camera(&mut self) {
        self.doc.set_camera(self.viewport.camera.clone());
    }

    /// Write unsaved changes now and then, and offer back drawings a crash left behind.
    fn autosave_and_recover(&mut self, ctx: &egui::Context) {
        self.remember_camera();
        let dirty = self.is_dirty();
        match self.autosave.tick(&self.doc, self.files.path.as_deref(), dirty, std::time::Instant::now()) {
            Ok(Some(wait)) => ctx.request_repaint_after(wait),
            Ok(None) => {}
            Err(error) if !self.autosave_failed => {
                self.autosave_failed = true;
                self.files.show_error(error);
            }
            Err(_) => {}
        }
        if self.leftovers.is_empty() {
            return;
        }
        let mut recover = None;
        let mut discard = false;
        egui::Modal::new(egui::Id::new("recover")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.heading(t!("app-recover-title"));
            ui.label(t!("app-recover-note"));
            for leftover in &self.leftovers {
                let when = match leftover.when.elapsed().map(|d| d.as_secs() / 60) {
                    Ok(0) => ", just now".to_owned(),
                    Ok(1) => ", a minute ago".to_owned(),
                    Ok(m) if m < 120 => t!("app-recover-minutes", "minutes" => m),
                    Ok(m) => t!("app-recover-hours", "hours" => m / 60),
                    Err(_) => String::new(),
                };
                ui.horizontal(|ui| {
                    ui.label(t!("app-recover-line", "name" => leftover.name(), "when" => when.as_str()));
                    if ui.button(t!("app-recover")).clicked() {
                        recover = Some(leftover.clone());
                    }
                });
            }
            ui.add_space(6.0);
            if ui.button(if self.leftovers.len() > 1 { t!("app-discard-all") } else { t!("app-discard") }).clicked() {
                discard = true;
            }
        });
        if let Some(leftover) = recover {
            match files::Files::read(&leftover.file) {
                Ok(doc) => {
                    self.replace_document(doc, leftover.original.clone());
                    // Recovered work isn't saved yet.
                    self.files.mark_unsaved();
                    leftover.discard();
                    self.leftovers.retain(|l| l.file != leftover.file);
                    // Any others wait for the next start.
                    self.leftovers.clear();
                }
                Err(error) => {
                    leftover.discard();
                    self.leftovers.retain(|l| l.file != leftover.file);
                    self.files.show_error(error);
                }
            }
        }
        if discard {
            for leftover in self.leftovers.drain(..) {
                leftover.discard();
            }
        }
    }

    /// The build sheets for the drawing, as a web page (what File > Print build sheets saves).
    pub fn build_sheets_html(&mut self) -> String {
        let title = t!("app-build-sheets-title", "name" => self.files.name());
        self.cut_list.build_sheets(&self.doc, &title)
    }

    /// Whether there are changes since the drawing was opened or last saved.
    pub fn is_dirty(&self) -> bool {
        self.files.is_dirty(&self.doc)
    }

    pub fn file_path(&self) -> Option<&Path> {
        self.files.path.as_deref()
    }

    /// Plug in the updater (the app binary does, with Velopack).
    pub fn set_updater(&mut self, updater: updates::Updater) {
        self.updater = Some(updater);
    }

    /// Send problem reports with `post` instead of to woodsketch.net (tests).
    pub fn set_report_post(&mut self, post: feedback::Post) {
        self.feedback.set_post(post);
    }

    /// The quiet check at startup (when it's on), and the result of one the user asked for.
    fn keep_up_to_date(&mut self) {
        let Some(updater) = &self.updater else { return };
        if !self.update_started && self.check_updates {
            self.update_started = true;
            (updater.check)();
        }
        if self.update_asked {
            let state = updater.state();
            if !matches!(state, updates::UpdateState::Checking | updates::UpdateState::Idle) {
                self.update_asked = false;
                if !matches!(state, updates::UpdateState::Ready(_)) {
                    self.files.show_error(updates::describe(&state));
                }
            }
        }
    }

    /// Help > Check for Updates: check now, and say what happened.
    pub(crate) fn check_for_updates(&mut self) {
        match &self.updater {
            Some(updater) => {
                self.update_asked = true;
                self.update_started = true;
                (updater.check)();
            }
            None => self.files.show_error(updates::describe(&updates::UpdateState::NotInstalled)),
        }
    }

    /// "Restart to update": after any unsaved changes are dealt with.
    pub(crate) fn restart_to_update(&mut self, ctx: &egui::Context) {
        self.request(ctx, files::Discard::RestartToUpdate);
    }

    /// The update state for the status bar, if there's an updater.
    pub(crate) fn update_state(&self) -> Option<updates::UpdateState> {
        self.updater.as_ref().map(updates::Updater::state)
    }

    pub fn show_error(&mut self, error: String) {
        self.files.show_error(error);
    }

    /// The last thing that went wrong, as the window would say it. The twin of [`Self::show_error`]:
    /// a message worth showing somebody is a message a test can be held to.
    pub fn last_error(&self) -> Option<&str> {
        self.files.last_error.as_deref()
    }

    /// This run is drawing on another backend because `failed` didn't work on this computer
    /// (#13). Said in the status bar, and written into a problem report, where it is the first
    /// thing anyone reading one would want to know.
    pub fn fell_back_from(&mut self, failed: &str) {
        self.graphics = format!("{}, after {} didn't work", self.graphics, woodsketch_doc::graphics::said(failed));
        self.fell_back = Some(failed.to_owned());
    }

    /// The backend given up on, and the one being drawn with instead, for the status bar.
    pub(crate) fn fell_back(&self) -> Option<(&str, &str)> {
        let failed = self.fell_back.as_deref()?;
        Some((woodsketch_doc::graphics::said(self.backend.backend()), woodsketch_doc::graphics::said(failed)))
    }

    /// Save to the drawing's file, asking where if it has none. Returns whether it saved.
    fn save(&mut self, ctx: &egui::Context, choose: bool) -> bool {
        let path = match (&self.files.path, choose) {
            (Some(path), false) => path.clone(),
            _ => match files::save_dialog(ctx, self.files.path.as_deref()) {
                Some(path) => path,
                None => return false,
            },
        };
        match self.save_to(&path) {
            Ok(()) => true,
            Err(error) => {
                self.files.show_error(error);
                false
            }
        }
    }

    /// Take delivery of a sample built on a thread, or say how far along it is.
    fn collect_building(&mut self, ctx: &egui::Context) {
        let Some(building) = self.building.take() else { return };
        let Some(built) = building.ready() else {
            building.show(ctx);
            self.building = Some(building);
            return;
        };
        match built {
            // No path: a sample is a starting point, so saving asks where to put it, and Ctrl+S
            // can't write over what shipped with the app.
            Ok(doc) => {
                self.replace_document(*doc, None);
                self.files.name_hint = Some(building.name.to_owned());
                self.files.mark_unsaved();
                self.viewport.request_zoom_extents();
            }
            Err(error) => self.files.show_error(error),
        }
    }

    /// New, Open or Close, after any unsaved changes are dealt with.
    fn carry_out(&mut self, ctx: &egui::Context, action: files::Discard) {
        match action {
            files::Discard::New => self.new_document(),
            files::Discard::NewIn(units) => self.new_document_in(units),
            files::Discard::Sample(i) => {
                // Built on a thread: the furniture takes about 200 ms and the house a couple of
                // seconds, and a window that stops answering for that long reads as a crash.
                if let Some(sample) = woodsketch_doc::samples::SAMPLES.get(i) {
                    self.building = Some(building::Building::start(sample, ctx));
                }
            }
            files::Discard::Open => {
                if let Some(path) = files::open_dialog(ctx, self.files.path.as_deref())
                    && let Err(error) = self.open_path(&path)
                {
                    self.files.show_error(error);
                }
            }
            files::Discard::OpenRecent(i) => {
                if let Some(path) = self.recent.get(i).cloned()
                    && let Err(error) = self.open_path(&path)
                {
                    // Gone or unreadable: drop it from the list.
                    self.recent.retain(|p| *p != path);
                    self.files.show_error(error);
                }
            }
            files::Discard::Close => self.files.close(ctx),
            files::Discard::RestartToUpdate => {
                self.autosave.clear();
                if let Some(updater) = &self.updater {
                    // The drawing open now (saved, or left as it was on disk) opens again after.
                    (updater.restart)(self.files.path.as_deref());
                }
            }
        }
    }

    /// New, Open or Close, asking "save changes?" first if needed.
    fn request(&mut self, ctx: &egui::Context, action: files::Discard) {
        if self.files.request(&self.doc, action) {
            self.carry_out(ctx, action);
        }
    }

    /// The File menu's shortcuts and dialogs, and the window title.
    fn handle_files(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            self.files.on_close_requested(ctx, &self.doc);
        }
        let command = egui::Modifiers::COMMAND;
        let (save_as, save, open, new) = ctx.input_mut(|i| {
            (
                i.consume_key(command | egui::Modifiers::SHIFT, egui::Key::S),
                i.consume_key(command, egui::Key::S),
                i.consume_key(command, egui::Key::O),
                i.consume_key(command, egui::Key::N),
            )
        });
        if save_as {
            self.save(ctx, true);
        } else if save {
            self.save(ctx, false);
        }
        if open {
            self.request(ctx, files::Discard::Open);
        }
        if new {
            self.request(ctx, files::Discard::New);
        }
        match self.files.dialogs(ctx) {
            Some(files::FileAction::SaveThen(action)) => {
                if self.save(ctx, false) {
                    self.carry_out(ctx, action);
                }
            }
            Some(files::FileAction::Discard(action)) => self.carry_out(ctx, action),
            None => {}
        }
        self.files.update_title(ctx, &self.doc);
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// The drawing, for building test scenes directly.
    pub fn document_mut(&mut self) -> &mut Document {
        &mut self.doc
    }

    /// The Start page's pictures, for tests that wait for one to be drawn.
    pub fn thumbnails(&self) -> &thumbs::Thumbnails {
        &self.thumbs
    }

    /// The card, backend and driver as a problem report will carry them.
    pub fn graphics_line(&self) -> &str {
        &self.graphics
    }

    pub fn tools(&self) -> &Tools {
        &self.tools
    }

    /// The viewport's camera. For tests.
    pub fn camera(&self) -> &woodsketch_view::OrbitCamera {
        &self.viewport.camera
    }

    /// The wood-movement arrows on screen (View > Wood Movement). For tests.
    pub fn movement_arrows(&self) -> &[woodsketch_doc::movement::Arrow] {
        self.viewport.movement_arrows()
    }

    /// The camera to turn, and View > Wood Movement to switch: for tests and the screenshots
    /// they make.
    pub fn camera_mut(&mut self) -> &mut woodsketch_view::OrbitCamera {
        &mut self.viewport.camera
    }

    pub fn show_wood_movement(&mut self, show: bool) {
        self.viewport.show_movement = show;
    }

    /// Where a model point (inches) appears in the window. For tests that click on geometry.
    pub fn to_window(&self, point: glam::DVec3) -> Option<egui::Pos2> {
        self.viewport.to_window(point)
    }
}

impl eframe::App for WoodSketchApp {
    fn on_exit(&mut self) {
        // Closed properly (saved, or the changes declined): nothing to recover.
        self.autosave.clear();
        // And this run said goodbye, so it isn't a stop for the next start to report. Here as
        // well as in `main`, because on macOS `main` never gets to: Cmd+Q and Quit go through
        // `applicationWillTerminate`, where AppKit ends the process, and `run_native` never
        // returns. Every normal quit on a Mac therefore left the note behind and the next start
        // offered a crash that hadn't happened (#21, #27). This is the one place both ways out
        // reach, and taking the note away twice costs nothing.
        if let Some(dir) = &self.crash_dir {
            crash::ended(dir);
        }
        if let Some(size) = self.window_size {
            window::remember(self.crash_dir.as_deref(), size);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.remember_folds();
        eframe::set_value(storage, RECENT_KEY, &self.recent);
        eframe::set_value(storage, FOLDS_KEY, &self.folds);
        eframe::set_value(storage, UPDATES_KEY, &self.check_updates);
        eframe::set_value(storage, LAST_VERSION_KEY, &updates::VERSION.to_owned());
        eframe::set_value(storage, UNITS_KEY, &woodsketch_doc::units::units());
        let theme = self.theme;
        if let Some((_, key)) = chrome::THEMES.iter().find(|(t, _)| *t == theme) {
            eframe::set_value(storage, THEME_KEY, &key.to_string());
        }
        eframe::set_value(storage, LANGUAGE_KEY, &woodsketch_i18n::language());
        eframe::set_value(storage, PANELS_KEY, &self.panels);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.theme = ctx.options(|o| o.theme_preference);
        // Every direction and typed coordinate is read against the drawing's own axes (the Axes
        // tool). Said here, once, at the top of the frame, because undo, a reload and opening
        // another drawing all change them without passing through the tool that sets them.
        woodsketch_doc::axes::follow(self.doc.axes());
        self.note_window_size(&ctx);
        self.handle_files(&ctx);
        self.watch_the_file(&ctx);
        self.autosave_and_recover(&ctx);
        self.offer_crash_report(&ctx);
        self.keep_up_to_date();
        self.collect_building(&ctx);
        // Enough frames to call this backend one that works, for the next run to read.
        self.backend.drew();
        // Said where a failed save is said, and kept for a problem report, since a reader who
        // sees a drawing go strange needs the card's own words to send on. It also goes in the
        // note the next run reads: a card that complains has said what it does, and the next run
        // starts on another backend (#13).
        if let Some(trouble) = self.gpu.taken() {
            self.backend.trouble(&trouble);
            self.files.show_error(gpu::Trouble::said(&trouble));
        }
        if !self.files.is_asking() && self.leftovers.is_empty() && self.crash.is_none() && !self.reload_asking && !self.start.open && self.building.is_none() {
            self.keyboard.handle(&ctx, &mut self.doc, &mut self.tools, &mut self.viewport);
        }

        // Panels claim space in order: bars across the top and bottom, then the sides.
        self.menu_bar(ui);
        if self.start.open {
            // The page stands in for the toolbars, tray and viewport; the menu bar stays, so
            // File and Help work from here. The drawing underneath is untouched.
            // The status bar goes with them, so anything it would have said about an update is
            // said across the top instead.
            self.start_update_banner(ui);
            let drawing = self.files.name();
            self.thumbs.collect(&ctx);
            match self.start.show(ui, &drawing, &self.recent, &mut self.thumbs) {
                Some(start::Picked::Instead(action)) => self.request(&ctx, action),
                Some(start::Picked::Forget(i)) if i < self.recent.len() => {
                    self.recent.remove(i);
                }
                Some(start::Picked::Forget(_)) => {}
                Some(start::Picked::Import) => {
                    // Importing pastes into the drawing underneath rather than replacing it, so
                    // nothing else closes the page: it closes here, and only once a model has
                    // actually been read. Cancelling the dialog leaves you where you were.
                    if let Some(path) = files::model_dialog(&ctx, self.files.path.as_deref()) {
                        match self.import_model(&path) {
                            Ok(()) => self.start.open = false,
                            Err(error) => self.files.show_error(error),
                        }
                    }
                }
                None => {}
            }
            // The floating windows, which are drawn below for a drawing and were not drawn at
            // all here: the menu item set its flag, this function had already returned, and
            // nothing appeared. Help's items looked broken from the one page every run starts
            // on. They are areas, so they float above the page rather than behind it.
            self.about_window(&ctx);
            self.changes_window(&ctx);
            self.feedback.show(&ctx, &self.doc, &self.graphics, self.files.last_error.as_deref(), self.crash_dir.as_deref());
            // A Cut List left open stays open: it is about the drawing underneath, which is
            // still there, and having it vanish on opening the Start page would be its own
            // small mystery.
            self.model_info.show(&ctx, &mut self.doc, &mut self.tools);
            self.text_3d.show(&ctx, &mut self.doc, &mut self.tools);
            self.text_3d.show(&ctx, &mut self.doc, &mut self.tools);
            if let Some(material) = self.cut_list.show(&ctx, &mut self.doc) {
                self.materials.editing = Some(material);
                self.show_tray = true;
            }
            // `handle_files` draws "save changes?" at the top of the next frame.
            return;
        }
        self.toolbar(ui);
        self.status_bar(ui);
        self.tool_set(ui);
        self.tray(ui);

        self.model_info.show(&ctx, &mut self.doc, &mut self.tools);
        self.text_3d.show(&ctx, &mut self.doc, &mut self.tools);
        // "Edit material" in the Cut List opens it in the tray.
        if let Some(material) = self.cut_list.show(&ctx, &mut self.doc) {
            self.materials.editing = Some(material);
            self.show_tray = true;
        }
        self.about_window(&ctx);
        self.changes_window(&ctx);
        self.feedback.show(&ctx, &self.doc, &self.graphics, self.files.last_error.as_deref(), self.crash_dir.as_deref());

        egui::CentralPanel::no_frame().show(ui, |ui| self.viewport.show(ui, frame, &mut self.doc, &mut self.tools));
    }
}
