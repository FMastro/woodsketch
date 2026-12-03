//! The `.woodsketch` file format: JSON, so it's readable, diffable and easy to recover by hand.
//! Drawings saved before the rename (`.scraft`, format "sketchcraft") still open.
//!
//! ```json
//! { "format": "woodsketch", "version": 1, "units": "inches", "scene": { ... } }
//! ```
//!
//! `camera` is where the view was left when the drawing was saved, so opening it looks at it
//! from where you were rather than from the front. It sits in the header rather than in the
//! scene for the same reason `units` does: it is how the drawing is looked at, not part of what
//! it is made of. A drawing saved before this, or built from a recipe, has none and is framed by
//! Zoom Extents as before.
//!
//! `units` is how the drawing shows and reads lengths (View > Units), not how it stores them:
//! geometry is always inches. The field has been there since the first version, written as
//! "inches" before the unit was the drawing's own to choose, which is what those drawings were
//! made in, so reading it needs no special case.
//!
//! Ids inside the scene are kept as-is (arena slots), so a saved drawing reloads with the same
//! ids it had. Bump [`VERSION`] when the scene's shape changes, and keep reading old versions.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Scene;

/// The file extension, without the dot.
pub const EXTENSION: &str = "woodsketch";
/// The extension drawings had before the app was renamed WoodSketch; still opened.
pub const OLD_EXTENSION: &str = "scraft";
const FORMAT: &str = "woodsketch";
/// The format name before the rename; still read.
const OLD_FORMAT: &str = "sketchcraft";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    /// How the drawing shows and reads lengths; see the module docs. Unknown to a drawing from
    /// elsewhere (a SketchUp model saved straight out), which then follows the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<crate::units::Units>,
    /// Where the camera stood; see the module docs. Unknown to a drawing saved before this one
    /// was kept, and to one built from a recipe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    camera: Option<woodsketch_view::OrbitCamera>,
    scene: Scene,
}

#[derive(Debug)]
pub enum FileError {
    NotWoodSketch,
    /// Written by a newer WoodSketch.
    TooNew(u32),
    Corrupt(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotWoodSketch => f.write_str("That isn't a WoodSketch drawing."),
            Self::TooNew(v) => write!(f, "That drawing was saved by a newer WoodSketch (file version {v})."),
            Self::Corrupt(e) => write!(f, "That drawing couldn't be read: {e}"),
        }
    }
}

impl std::error::Error for FileError {}

/// Write `contents` to `path` without ever leaving it half-written: write a temporary file
/// beside it, then rename it over the top. A reader (WoodSketch watching a drawing another
/// program is editing, a synced folder) then sees either the old file or the new one, never
/// half of one. Takes bytes, since the same care suits a thumbnail as a drawing.
pub fn write_safely(path: &std::path::Path, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = std::path::PathBuf::from(temp);
    std::fs::write(&temp, contents)?;
    std::fs::rename(&temp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// Save `scene` to `path`, whole or not at all.
pub fn save(scene: &Scene, path: &std::path::Path) -> Result<(), String> {
    write_safely(path, to_string(scene)).map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}

pub fn to_string(scene: &Scene) -> String {
    let file = File { format: FORMAT.into(), version: VERSION, units: scene.units, camera: scene.camera.clone(), scene: scene.clone() };
    serde_json::to_string_pretty(&file).expect("scenes always serialize")
}

pub fn from_str(text: &str) -> Result<Scene, FileError> {
    // Check the header first, so other JSON gets a clear message rather than a parse error.
    #[derive(Deserialize)]
    struct Header {
        format: String,
        version: u32,
    }
    let header: Header = serde_json::from_str(text).map_err(|_| FileError::NotWoodSketch)?;
    if header.format != FORMAT && header.format != OLD_FORMAT {
        return Err(FileError::NotWoodSketch);
    }
    if header.version > VERSION {
        return Err(FileError::TooNew(header.version));
    }
    let mut file: File = serde_json::from_str(text).map_err(|e| FileError::Corrupt(e.to_string()))?;
    file.scene.upgrade_materials();
    file.scene.units = file.units;
    // A view out of a file is only taken if it would show something: see `OrbitCamera::is_usable`.
    file.scene.camera = file.camera.filter(woodsketch_view::OrbitCamera::is_usable);
    Ok(file.scene)
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use super::*;
    use crate::{DefinitionKind, Document, Entity, MaterialKind};

    /// A drawing using every feature: groups, a component, a nested group, a face with a hole,
    /// tags (one hidden) and materials on groups and faces.
    fn workshop() -> Document {
        let mut doc = Document::default();
        let a = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        let leg = doc.push_pull(a, 30.0, true).unwrap().unwrap();
        let top = doc.edit(|m| m.add_rectangle(DVec3::new(10.0, 0.0, 0.0), DVec3::X * 24.0, DVec3::Y * 12.0, DVec3::Z)).unwrap();
        doc.edit(|m| m.add_rectangle(DVec3::new(20.0, 4.0, 0.0), DVec3::X * 2.0, DVec3::Y * 2.0, DVec3::Z));
        let top = doc.push_pull(top, 0.75, false).map(|_| top).unwrap();
        let oak = doc.add_material(MaterialKind::SolidWood);
        let ply = doc.add_material(MaterialKind::SheetGood);
        doc.paint(&[Entity::Instance(leg), Entity::Face(top)], Some(oak));
        let legs = doc.add_tag();
        let hidden = doc.add_tag();
        doc.selection_mut().extend([Entity::Instance(leg)]);
        doc.tag_selection(Some(legs));
        let component = doc.group_selection(DefinitionKind::Component).unwrap();
        doc.selection_mut().clear();
        doc.selection_mut().extend([Entity::Instance(component)]);
        doc.group_selection(DefinitionKind::Group);
        doc.set_tag_visible(hidden, false);
        doc.edit_material(ply, |m| m.thickness = Some(0.5));
        doc
    }

    #[test]
    fn a_drawing_survives_a_round_trip() {
        let doc = workshop();
        let text = to_string(doc.scene());
        let loaded = from_str(&text).unwrap();
        // Same content: saving the loaded drawing gives the same file.
        assert_eq!(to_string(&loaded), text);
        let reopened = Document::from_scene(loaded);
        assert_eq!(reopened.bounds(), doc.bounds());
        assert_eq!(reopened.view().model().faces().count(), doc.view().model().faces().count());
        assert_eq!(reopened.scene().materials().count(), 2);
        assert_eq!(reopened.scene().tags().filter(|(_, t)| !t.visible).count(), 1);
    }

    /// The tag tree is the shape it was left in: which folders were folded is saved with the
    /// drawing, not kept in the window, so reopening a file doesn't collapse everything the way
    /// SketchUp does. Asked for from the app. Folding is not an edit, so it leaves no undo step
    /// and no unsaved-changes mark -- it still has to reach the file, which is what this checks.
    #[test]
    fn which_tag_folders_were_folded_is_kept_with_the_drawing() {
        let mut doc = workshop();
        let shell = doc.add_tag_folder();
        let roof = doc.add_tag_folder();
        let before = doc.version();
        doc.set_tag_closed(shell, true);
        assert_eq!(doc.version(), before, "folding a folder is not an edit, so it leaves no * in the title");

        let reopened = Document::from_scene(from_str(&to_string(doc.scene())).unwrap());
        assert!(reopened.scene().tag(shell).unwrap().closed, "folded, as it was left");
        assert!(!reopened.scene().tag(roof).unwrap().closed, "and this one open, as it was left");

        // Collapse All and Expand All reach every folder.
        let mut doc = doc;
        doc.fold_all_tags(true);
        assert_eq!(doc.scene().tags().filter(|(_, t)| t.folder && t.closed).count(), 2);
        doc.fold_all_tags(false);
        assert_eq!(doc.scene().tags().filter(|(_, t)| t.closed).count(), 0);
    }

    #[test]
    fn a_reopened_drawing_can_be_edited_and_undone() {
        let doc = workshop();
        let mut reopened = Document::from_scene(from_str(&to_string(doc.scene())).unwrap());
        assert!(!reopened.undo(), "a freshly opened drawing has no undo history");
        let face = reopened.edit(|m| m.add_rectangle(DVec3::new(0.0, 40.0, 0.0), DVec3::X, DVec3::Y, DVec3::Z)).unwrap();
        assert!(reopened.model().face(face).is_some());
        assert!(reopened.undo());
        assert!(reopened.model().face(face).is_none());
    }

    #[test]
    fn coordinates_reload_bit_for_bit() {
        let mut doc = Document::default();
        let corner = DVec3::new(-1.9075752155031722, -11.711819318919822, 0.1 + 0.2);
        doc.edit(|m| m.add_rectangle(corner, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z));
        let loaded = Document::from_scene(from_str(&to_string(doc.scene())).unwrap());
        assert_eq!(loaded.bounds(), doc.bounds());
    }

    #[test]
    fn the_file_is_readable_json_with_a_header() {
        let text = to_string(Document::new_in(crate::units::Units::Inches).scene());
        assert!(text.contains("\"format\": \"woodsketch\""));
        assert!(text.contains("\"version\": 1"));
        assert!(text.contains("\"units\": \"inches\""));
    }

    #[test]
    fn dimensions_and_notes_are_saved_and_survive_delete_guides() {
        use crate::{Document, Guide};
        let mut doc = Document::default();
        doc.add_note(Guide::Dimension { a: DVec3::ZERO, b: DVec3::X * 24.0, offset: -DVec3::Y * 2.0 });
        doc.add_note(Guide::Text { at: DVec3::ONE, offset: DVec3::Y, text: "Glue only the middle".into() });
        doc.add_guide(Guide::Point(DVec3::Z));
        let scene = from_str(&to_string(doc.scene())).unwrap();
        let notes: Vec<Guide> = scene.root.model.guides().map(|(_, g)| g.clone()).collect();
        assert_eq!(notes.len(), 3);
        assert!(notes.iter().any(|g| matches!(g, Guide::Text { text, .. } if text == "Glue only the middle")));
        let mut model = scene.root.model.clone();
        assert!(model.delete_guides());
        assert_eq!(model.guides().count(), 2, "Delete Guides takes the guide point, not the dimension or the note");
    }

    #[test]
    fn the_view_a_drawing_was_saved_at_comes_back_with_it() {
        let mut doc = workshop();
        let camera =
            woodsketch_view::OrbitCamera { target: glam::Vec3::new(3.0, -12.5, 1.5), distance: 48.25, yaw: 1.2, pitch: 0.4, fov_y: 35_f32.to_radians() };
        doc.set_camera(camera.clone());
        let text = to_string(doc.scene());
        assert!(
            text.contains("\"camera\""),
            "the view is written in the header:
{}",
            &text[..200.min(text.len())]
        );
        let loaded = from_str(&text).unwrap();
        assert_eq!(loaded.camera, Some(camera), "and read back as it was");
        assert_eq!(to_string(&loaded), text, "saving it again writes the same file");
    }

    #[test]
    fn a_drawing_nobody_said_where_to_look_at_has_no_view_and_a_senseless_one_is_ignored() {
        // Nothing has told this drawing where the camera stands (built from a recipe, imported,
        // or saved by a WoodSketch from before views were kept): no view in the file, and
        // opening it frames the drawing as it always did.
        let text = to_string(workshop().scene());
        assert!(!text.contains("\"camera\""));
        assert_eq!(from_str(&text).unwrap().camera, None);

        // The format is JSON so it can be read and mended by hand, which means it can also hold
        // nonsense. A camera standing on its own target shows nothing at all, and there would be
        // no way out of it but Zoom Extents, so it is dropped rather than obeyed.
        let nonsense = text
            .replace("\"scene\":", "\"camera\": { \"target\": [0.0, 0.0, 0.0], \"distance\": 0.0, \"yaw\": 0.0, \"pitch\": 0.0, \"fov_y\": 0.6 }, \"scene\":");
        assert_ne!(nonsense, text, "the test rewrote the file it meant to");
        assert_eq!(from_str(&nonsense).unwrap().camera, None, "a camera on its target is no view");
    }

    #[test]
    fn other_files_are_rejected_clearly() {
        assert!(matches!(from_str("not json"), Err(FileError::NotWoodSketch)));
        assert!(matches!(from_str(r#"{"format":"other","version":1}"#), Err(FileError::NotWoodSketch)));
        assert!(matches!(from_str(r#"{"format":"woodsketch","version":99,"units":"inches","scene":{}}"#), Err(FileError::TooNew(99))));
        assert!(matches!(from_str(r#"{"format":"woodsketch","version":1,"units":"inches","scene":42}"#), Err(FileError::Corrupt(_))));
    }
    #[test]
    fn units_are_the_drawings_own_and_survive_a_save() {
        use crate::units::Units;
        let saved = to_string(Document::new_in(Units::Millimeters).scene());
        assert!(saved.contains(r#""units": "millimeters""#), "the unit goes in the header: {saved}");
        assert_eq!(from_str(&saved).unwrap().units, Some(Units::Millimeters));

        // Drawings saved before the unit was the drawing's own to choose all say "inches", which
        // is what they were drawn in, so they need no special case on the way in.
        let older =
            r#"{"format":"woodsketch","version":1,"units":"inches","scene":%}"#.replace('%', &serde_json::to_string(Document::default().scene()).unwrap());
        assert_eq!(from_str(&older).unwrap().units, Some(Units::Inches));

        // A drawing from somewhere with no unit of its own (a SketchUp model) says nothing, and
        // follows whatever the app is set to rather than being told it's inches.
        assert_eq!(from_str(&to_string(Document::default().scene())).unwrap().units, None);
    }
}
