//! End-to-end tests: drive the real app headlessly with simulated input, as a user would.
//!
//! Set `WOODSKETCH_SNAPSHOT_DIR` to also save rendered PNGs of each scenario.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use woodsketch_tools::ToolId;
use woodsketch_ui_egui::WoodSketchApp;
use woodsketch_view::OrbitCamera;

/// Tests take turns on the GPU. Two full-suite runs died without an assertion failure, which
/// looked like a driver crash while several tests created wgpu devices at once.
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The app under test, holding the GPU turn until dropped (fields drop in order: harness first).
struct App {
    harness: Harness<'static, WoodSketchApp>,
    _gpu: std::sync::MutexGuard<'static, ()>,
}

impl std::ops::Deref for App {
    type Target = Harness<'static, WoodSketchApp>;
    fn deref(&self) -> &Self::Target {
        &self.harness
    }
}

impl std::ops::DerefMut for App {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.harness
    }
}

fn app() -> App {
    // A panicking test poisons the lock; the others should still run.
    let gpu = GPU.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut harness = Harness::builder()
        .with_size([1200.0, 800.0])
        // Real frame timing, so quick successive clicks count as double-clicks.
        .with_step_dt(1.0 / 60.0)
        // The app's own first theme (kittest's is dark).
        .with_theme(egui::Theme::Light)
        .wgpu()
        .build_eframe(|cc| WoodSketchApp::new(cc));
    harness.run();
    App { harness, _gpu: gpu }
}

/// Hold a key down for `steps` frames, which is what walking needs: the press, the text egui
/// sends along with it, then the release.
fn hold(harness: &mut App, key: Key, text: &str, steps: usize) {
    harness.event(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    harness.event(Event::Text(text.into()));
    harness.run_steps(steps);
    harness.event(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
}

fn click(harness: &mut Harness<'_, WoodSketchApp>, pos: egui::Pos2) {
    harness.hover_at(pos);
    harness.run();
    for pressed in [true, false] {
        harness.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        harness.run();
    }
}

/// Tap Ctrl the way Windows reports it: the modifier state changes, and the Control key
/// itself is pressed and released like any other key (egui has `Key::ControlLeft` for it).
fn ctrl_tap(harness: &mut Harness<'_, WoodSketchApp>) {
    harness.event(Event::ModifiersChanged(Modifiers::COMMAND));
    for pressed in [true, false] {
        harness.event(Event::Key { key: Key::ControlLeft, physical_key: Some(Key::ControlLeft), pressed, repeat: false, modifiers: Modifiers::COMMAND });
    }
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
}

fn type_text(harness: &mut Harness<'_, WoodSketchApp>, text: &str) {
    harness.event(Event::Text(text.into()));
    harness.run();
}

fn snapshot(harness: &mut Harness<'_, WoodSketchApp>, name: &str) {
    if let Ok(dir) = std::env::var("WOODSKETCH_SNAPSHOT_DIR") {
        let image = harness.render().expect("render the frame");
        image.save(std::path::Path::new(&dir).join(format!("{name}.png"))).expect("save snapshot");
    }
}

fn size(harness: &Harness<'_, WoodSketchApp>) -> (f64, f64) {
    let (lo, hi) = harness.state().document().bounds().expect("geometry exists");
    ((hi - lo).x, (hi - lo).y)
}

#[test]
fn draw_a_two_by_four_by_typing_its_size() {
    let mut harness = app();
    type_text(&mut harness, "r");
    assert_eq!(harness.state().tools().active(), ToolId::Rectangle);

    click(&mut harness, pos2(600.0, 450.0));
    harness.hover_at(pos2(680.0, 400.0));
    harness.run();
    type_text(&mut harness, "1.5\",3.5\"");
    assert_eq!(harness.state().tools().measurement(), "1.5\",3.5\"");
    harness.key_press(Key::Enter);
    harness.run();

    let model = harness.state().document().view().model();
    assert_eq!(model.faces().count(), 1);
    assert_eq!(model.edges().count(), 4);
    assert_eq!(size(&harness), (1.5, 3.5));
    assert_eq!(harness.state().tools().measurement(), "1 1/2\", 3 1/2\"");

    // Shift+Z frames it, like SketchUp's Zoom Extents.
    type_text(&mut harness, "Z");
    snapshot(&mut harness, "two_by_four");
}

#[test]
fn space_selects_and_ctrl_a_delete_undo_work() {
    let mut harness = app();
    type_text(&mut harness, "r");
    click(&mut harness, pos2(600.0, 450.0));
    harness.hover_at(pos2(700.0, 380.0));
    harness.run();
    type_text(&mut harness, "3.5,1.5");
    harness.key_press(Key::Enter);
    harness.run();

    type_text(&mut harness, " ");
    assert_eq!(harness.state().tools().active(), ToolId::Select);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    assert_eq!(harness.state().document().selection().len(), 5);
    snapshot(&mut harness, "selected");

    harness.key_press(Key::Delete);
    harness.run();
    assert!(harness.state().document().model().is_empty());

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().document().view().model().faces().count(), 1);
}

#[test]
fn clicking_a_face_selects_it() {
    let mut harness = app();
    type_text(&mut harness, "r");
    let corner = pos2(600.0, 450.0);
    click(&mut harness, corner);
    let far = pos2(760.0, 360.0);
    click(&mut harness, far);
    assert_eq!(harness.state().document().view().model().faces().count(), 1);

    type_text(&mut harness, " ");
    // Halfway between the corners is inside the rectangle on screen.
    click(&mut harness, corner.lerp(far, 0.5));
    let selection = harness.state().document().selection();
    assert_eq!(selection.len(), 1);
    assert!(matches!(selection.iter().next(), Some(woodsketch_doc::Entity::Face(_))));
}

#[test]
fn letters_go_to_measurements_once_typing_starts() {
    let mut harness = app();
    type_text(&mut harness, "r");
    click(&mut harness, pos2(600.0, 450.0));
    // "m" would be Move, but after digits it's the start of "mm".
    type_text(&mut harness, "38mm,89mm");
    assert_eq!(harness.state().tools().active(), ToolId::Rectangle);
    harness.key_press(Key::Enter);
    harness.run();
    let (w, h) = size(&harness);
    assert!((w - 38.0 / 25.4).abs() < 1e-9 && (h - 89.0 / 25.4).abs() < 1e-9, "{w} x {h}");
}

#[test]
fn feet_and_inches_say_the_feet_and_keep_the_inches_beside_them() {
    use egui_kittest::kittest::Queryable;
    use woodsketch_doc::units::Units;

    let mut harness = app();
    board(&mut harness);
    assert_eq!(harness.state().tools().measurement(), "96\"", "inches to begin with, as before");

    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label_contains("Units").click();
    harness.run();
    harness.get_by_label("Feet and inches").click();
    harness.run();

    // Eight feet, with the 96 inches still there: a piece is read in feet and a fence is set in
    // inches, and 123" was the complaint -- a number nobody reads as ten feet without dividing.
    assert_eq!(harness.state().tools().measurement(), "8'");
    assert!(harness.query_by_label_contains("8' (96\")").is_some(), "the box says both");
    // It is the drawing's, as the unit has always been, so it is saved with it.
    assert_eq!(harness.state().document().units(), Units::FeetInches);

    // What isn't one length gets nothing said twice. An angle is the easy one to drive; the one
    // that made this a type rather than a look at the text is Scale, which shows a bare `1.50`.
    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label_contains("Field of View").click();
    harness.run();
    type_text(&mut harness, "60");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().tools().measurement(), "60.0°");
    assert!(harness.query_by_label_contains("60.0°").is_some(), "the angle is shown");
    assert!(harness.query_by_label_contains("60.0° (").is_none(), "and said only once");

    // Nor does what somebody is halfway through typing, which isn't a length yet whatever it
    // will turn out to be.
    type_text(&mut harness, "4");
    assert_eq!(harness.state().tools().measurement(), "4");
    assert!(harness.query_by_label_contains("4 (").is_none(), "keystrokes so far are not a length");
    harness.key_press(Key::Escape);
    harness.run();

    // And back, so nobody is stuck in feet.
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label_contains("Units").click();
    harness.run();
    harness.get_by_label("Inches").click();
    harness.run();
    assert_eq!(harness.state().document().units(), Units::Inches);
    type_text(&mut harness, "t");
    harness.run();
    assert!(harness.query_by_label_contains("(96\")").is_none(), "the brackets are gone with the feet");
}

#[test]
fn push_pull_a_profile_into_an_eight_foot_two_by_four() {
    let mut harness = app();
    type_text(&mut harness, "r");
    click(&mut harness, pos2(600.0, 450.0));
    harness.hover_at(pos2(680.0, 400.0));
    harness.run();
    type_text(&mut harness, "1.5,3.5");
    harness.key_press(Key::Enter);
    harness.run();
    type_text(&mut harness, "Z");

    type_text(&mut harness, "p");
    assert_eq!(harness.state().tools().active(), ToolId::PushPull);
    let (lo, hi) = harness.state().document().bounds().unwrap();
    let center = harness.state().to_window((lo + hi) * 0.5).unwrap();
    click(&mut harness, center);
    // Pull upward on screen, then type the length.
    harness.hover_at(center - egui::vec2(0.0, 60.0));
    harness.run();
    type_text(&mut harness, "8'");
    harness.key_press(Key::Enter);
    harness.run();

    let model = harness.state().document().view().model();
    assert_eq!(model.faces().count(), 6);
    let (lo, hi) = model.bounds().unwrap();
    assert_eq!((hi - lo).to_array(), [1.5, 3.5, 96.0]);
    assert_eq!(harness.state().tools().measurement(), "96\"");

    type_text(&mut harness, "Z");
    snapshot(&mut harness, "board");
}

/// An 8' 2x4 standing at the origin, framed.
fn board(harness: &mut App) {
    type_text(harness, "r");
    click(harness, pos2(600.0, 450.0));
    harness.hover_at(pos2(680.0, 400.0));
    harness.run();
    type_text(harness, "1.5,3.5");
    harness.key_press(Key::Enter);
    harness.run();
    type_text(harness, "Z");
    type_text(harness, "p");
    let (lo, hi) = harness.state().document().bounds().unwrap();
    let center = harness.state().to_window((lo + hi) * 0.5).unwrap();
    click(harness, center);
    harness.hover_at(center - egui::vec2(0.0, 60.0));
    harness.run();
    type_text(harness, "96");
    harness.key_press(Key::Enter);
    harness.run();
    type_text(harness, "Z");
}

#[test]
fn ctrl_tapped_after_the_base_point_still_copies() {
    // Issue #5: tapping Ctrl once the move is under way (SketchUp's own order: pick the base
    // point, start moving, then decide to copy) left the original where it was.
    let mut harness = app();
    board(&mut harness);
    type_text(&mut harness, " ");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    let faces_before = harness.state().document().view().model().faces().count();

    type_text(&mut harness, "m");
    let (start, _) = harness.state().document().bounds().unwrap();
    let base = harness.state().to_window(start).unwrap();
    click(&mut harness, base);

    // Now, mid-move, ask for a copy. A real Ctrl tap is what Windows actually sends: the
    // modifiers change AND a physical press of the Control key itself.
    ctrl_tap(&mut harness);
    assert!(harness.state().tools().status().contains("copying"), "{}", harness.state().tools().status());

    harness.key_press(Key::ArrowRight);
    harness.hover_at(base + egui::vec2(120.0, 0.0));
    harness.run();
    type_text(&mut harness, "16");
    harness.key_press(Key::Enter);
    harness.run();

    let model = harness.state().document().view().model();
    assert_eq!(model.faces().count(), faces_before * 2, "the original and its copy");
    let (lo, hi) = model.bounds().unwrap();
    assert_eq!(lo, start, "the original stayed put");
    assert!((hi.x - lo.x - 17.5).abs() < 1e-9, "copy 16 along red: {}", hi.x - lo.x);
}

#[test]
fn copy_a_stud_into_a_wall_with_move_ctrl_and_array() {
    let mut harness = app();
    board(&mut harness);
    type_text(&mut harness, " ");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();

    type_text(&mut harness, "m");
    assert_eq!(harness.state().tools().active(), ToolId::Move);
    // Tap Ctrl on its own to switch to copying.
    ctrl_tap(&mut harness);
    assert!(harness.state().tools().status().contains("copying"), "{}", harness.state().tools().status());

    let (start, _) = harness.state().document().bounds().unwrap();
    let base = harness.state().to_window(start).unwrap();
    click(&mut harness, base);
    harness.key_press(Key::ArrowRight);
    harness.hover_at(base + egui::vec2(120.0, 0.0));
    harness.run();
    snapshot(&mut harness, "move_on_red");
    type_text(&mut harness, "16");
    harness.key_press(Key::Enter);
    harness.run();
    type_text(&mut harness, "4x");
    harness.key_press(Key::Enter);
    harness.run();

    let model = harness.state().document().view().model();
    assert_eq!(model.faces().count(), 30, "five boards");
    let (lo, hi) = model.bounds().unwrap();
    // Original plus four copies, 16" on center, along red only.
    assert_eq!(lo, start);
    assert!((hi.x - lo.x - 65.5).abs() < 1e-9, "{}", hi.x - lo.x);
    assert_eq!(hi.y - lo.y, 3.5);
    type_text(&mut harness, "Z");
    snapshot(&mut harness, "stud_wall");
}

#[test]
fn rotate_a_board_with_a_move_grip() {
    let mut harness = app();
    board(&mut harness);
    type_text(&mut harness, "m");
    let (lo, hi) = harness.state().document().bounds().unwrap();
    let center = (lo + hi) * 0.5;

    // Hover the board's side: grips appear on the visible faces of its bounding box (not on
    // its thin edges, too small on screen to hold four grips apart).
    let side = harness.state().to_window(glam::DVec3::new(center.x, lo.y, center.z)).unwrap();
    harness.hover_at(side);
    harness.run();
    let state = harness.state();
    let grips = state.tools().overlay(state.document()).grips;
    assert!(grips.len() >= 4 && grips.len() < 12, "{}", grips.len());
    snapshot(&mut harness, "grips");

    // Grab a grip on the front (the long face) and lay the stud down.
    let front = grips.iter().map(|(p, _)| *p).find(|p| (p.y - lo.y).abs() < 1e-9).unwrap();
    let grip = harness.state().to_window(front).unwrap();
    click(&mut harness, grip);
    assert_eq!(harness.state().tools().measurement_label(), "Angle");
    let pivot = glam::DVec3::new(center.x, lo.y, center.z);
    let turned = pivot + (front - pivot).cross(glam::DVec3::Y);
    harness.hover_at(harness.state().to_window(turned).unwrap());
    harness.run();
    snapshot(&mut harness, "grip_rotate");
    type_text(&mut harness, "90");
    harness.key_press(Key::Enter);
    harness.run();

    let (new_lo, new_hi) = harness.state().document().bounds().unwrap();
    let size = new_hi - new_lo;
    assert!((size.x - 96.0).abs() < 1e-9 && (size.z - 1.5).abs() < 1e-9, "lying down: {size}");
    assert!(((new_lo + new_hi) * 0.5).abs_diff_eq(center, 1e-9));
    assert_eq!(harness.state().tools().active(), ToolId::Move);
}

#[test]
fn new_boards_are_groups_you_open_by_double_clicking() {
    let mut harness = app();
    board(&mut harness);
    let doc = harness.state().document();
    assert!(doc.model().is_empty(), "the board went into a group");
    assert_eq!(doc.container().instances().count(), 1);
    let (lo, hi) = doc.bounds().unwrap();

    // Clicking the board with Select picks the whole group.
    type_text(&mut harness, " ");
    let side = harness.state().to_window(glam::DVec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5)).unwrap();
    click(&mut harness, side);
    let selection = harness.state().document().selection();
    assert!(matches!(selection.iter().next(), Some(woodsketch_doc::Entity::Instance(_))));
    snapshot(&mut harness, "group_selected");

    // Double-click opens it: now its faces are editable. One button event per frame, well
    // inside the double-click interval.
    for pressed in [true, false, true, false] {
        harness.event(Event::PointerButton { pos: side, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        harness.step();
    }
    harness.run();
    assert_eq!(harness.state().document().path().len(), 1, "double-click opened the group");
    assert_eq!(harness.state().document().model().faces().count(), 6);
    snapshot(&mut harness, "group_open");

    // Esc closes it again (twice: first clears any selection).
    harness.key_press(Key::Escape);
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().document().path().is_empty());
}

#[test]
fn g_makes_a_component_from_loose_geometry() {
    let mut harness = app();
    type_text(&mut harness, "r");
    click(&mut harness, pos2(600.0, 450.0));
    harness.hover_at(pos2(680.0, 400.0));
    harness.run();
    type_text(&mut harness, "1.5,3.5");
    harness.key_press(Key::Enter);
    harness.run();
    type_text(&mut harness, " ");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    type_text(&mut harness, "g");
    let doc = harness.state().document();
    assert!(doc.model().is_empty());
    let (id, _) = doc.container().instances().next().expect("a component");
    assert_eq!(doc.instance_name(id), Some("Component#1"));
}

/// Folding a tag folder sticks. Folding is deliberately not an edit, so nothing marks the
/// drawing changed and nothing asks to save it on the way out -- which used to mean the folders
/// somebody had just set up were open again the next time they opened the file (reported from
/// the app). The shape is written down with the app's settings instead (`folds`), and it is laid
/// over whatever the file itself says.
#[test]
fn the_tag_tree_opens_folded_the_way_it_was_left() {
    use egui_kittest::kittest::Queryable;
    use egui_phosphor::regular as ph;

    let dir = std::env::temp_dir().join(format!("woodsketch-folds-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shelves.woodsketch");

    let mut harness = app();
    board(&mut harness);
    // A folder with a tag in it, saved while the folder is open.
    {
        let doc = harness.state_mut().document_mut();
        let folder = doc.add_tag_folder();
        doc.rename_tag(folder, "Shell");
        let tag = doc.add_tag();
        doc.rename_tag(tag, "Rafters");
        doc.move_tag(tag, Some(folder));
    }
    harness.state_mut().save_to(&path).unwrap();
    harness.run();
    assert!(harness.query_by_label("Rafters").is_some(), "the tag inside the folder is on show");

    // Fold it from the panel. The only caret on screen is this folder's: the Materials panel
    // only grows headings once there are many materials, and Expand/Collapse All are doubles.
    harness.get_all_by_label(ph::CARET_DOWN).last().expect("the folder's fold button").click();
    harness.run();
    assert!(harness.query_by_label("Rafters").is_none(), "folded, so what is in it is out of the way");
    assert!(!harness.state().is_dirty(), "and folding leaves the drawing with nothing to save");

    // Put it away and open it again. On disk the folder is open -- it was saved before being
    // folded -- so the tree can only come back folded from what the app wrote down. Between runs
    // that note travels in the settings; here it is the same note, read in the same way.
    harness.state_mut().new_document();
    harness.run();
    harness.state_mut().open_path(&path).unwrap();
    harness.run();
    let folder = {
        let scene = harness.state().document().scene();
        let (id, tag) = scene.tags().find(|(_, t)| t.name == "Shell").expect("the folder came back");
        assert!(tag.closed, "the tree opens the shape it was left in");
        id
    };
    assert!(harness.query_by_label("Rafters").is_none(), "and the panel shows it folded");
    assert!(!harness.state().is_dirty(), "opening a drawing and folding nothing is not a change to it");

    // Unfolding is remembered just the same, so nothing is one-way.
    harness.get_all_by_label(ph::CARET_RIGHT).last().expect("the folder's unfold button").click();
    harness.run();
    assert!(harness.query_by_label("Rafters").is_some(), "open again");
    harness.state_mut().new_document();
    harness.run();
    harness.state_mut().open_path(&path).unwrap();
    harness.run();
    assert!(!harness.state().document().scene().tag(folder).unwrap().closed, "and it stays open");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn tag_a_board_and_hide_it_from_the_tags_panel() {
    use egui_kittest::kittest::Queryable;
    use egui_phosphor::regular as ph;

    let mut harness = app();
    board(&mut harness);

    // "+" adds a tag and starts renaming it.
    // The last "+" is the Tags panel's (the Materials panel above it has one too).
    harness.get_all_by_label(ph::PLUS).last().expect("Tags + button").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    type_text(&mut harness, "Legs");
    harness.key_press(Key::Enter);
    harness.run();
    let legs = {
        let scene = harness.state().document().scene();
        let (id, tag) = scene.tags().next().expect("a tag was added");
        assert_eq!(tag.name, "Legs");
        id
    };

    // Select the board and tag it from Entity Info.
    type_text(&mut harness, " ");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    // The tag dropdown, showing "Untagged".
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Untagged")).click();
    harness.run();
    snapshot(&mut harness, "tag_dropdown");
    harness.run();
    // The item in the list, asked for as the button it is: the Tags panel row below carries the
    // name as well, so "the last thing called Legs" is whichever of the two egui happens to
    // report second, and that row sits off the bottom of a window this short.
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::Button).label("Legs")).click();
    harness.run();
    assert_eq!(harness.state().document().selection_tag(), Some(Some(legs)));
    snapshot(&mut harness, "tagged");

    // The eye next to Legs hides the board. Entity Info is folded first so the Tags rows are
    // on screen in a window this short, and the eye is found on the Legs row itself: the
    // Outliner's rows carry one too, and so does Untagged, so neither the first nor the last
    // eye on screen is this one.
    harness.get_by_label("Entity Info").click();
    harness.run();
    let tags_top = harness.get_by_label("Tags").rect().min.y;
    let outliner_top = harness.get_by_label("Outliner").rect().min.y;
    let row = harness
        .get_all_by_label("Legs")
        .map(|node| node.rect())
        .find(|rect| (tags_top..outliner_top).contains(&rect.min.y))
        .expect("the Legs row in the Tags panel");
    let eye = harness.get_all_by_label(ph::EYE).find(|node| (node.rect().center().y - row.center().y).abs() < 6.0).expect("Legs's own eye button");
    eye.click();
    harness.run();
    let doc = harness.state().document();
    assert!(!doc.scene().tag(legs).unwrap().visible);
    assert_eq!(doc.view().model().faces().count(), 0);
    assert!(doc.selection().is_empty());
    snapshot(&mut harness, "tag_hidden");
}

#[test]
fn paint_a_board_with_a_new_plywood_material() {
    use egui_kittest::kittest::Queryable;
    use egui_phosphor::regular as ph;

    let mut harness = app();
    board(&mut harness);
    let (lo, hi) = harness.state().document().bounds().unwrap();

    // A new drawing has no materials; the panel says how to add one.
    assert!(harness.query_by_label_contains("No materials yet").is_some());
    // Materials' "+" (above the Tags panel's) opens the library.
    harness.get_all_by_label(ph::PLUS).next().expect("Materials + button").click();
    harness.run();
    harness.get_by_label("Plywood").click();
    harness.run();
    let state = harness.state();
    assert_eq!(state.tools().active(), ToolId::PaintBucket, "picking a material switches to the Paint Bucket");
    let plywood = state.tools().active_material.expect("the new material is active");
    let material = state.document().scene().material(plywood).unwrap();
    assert_eq!(material.name, "Plywood");
    assert_eq!(material.standard.thicknesses, vec![0.25, 0.5, 0.75], "one material, every standard thickness");
    // Its editor shows the stock it comes in.
    assert!(harness.query_by_label("Thicknesses").is_some() && harness.query_by_label("Sheet sizes").is_some());

    // Click the board: the whole group gets the material.
    let side = harness.state().to_window(glam::DVec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5)).unwrap();
    click(&mut harness, side);
    let doc = harness.state().document();
    let (board, _) = doc.container().instances().next().unwrap();
    assert_eq!(doc.material_of(woodsketch_doc::Entity::Instance(board)), Some(plywood));
    type_text(&mut harness, "Z");
    snapshot(&mut harness, "painted");
}

#[test]
fn save_new_and_reopen_a_drawing() {
    let dir = std::env::temp_dir().join(format!("woodsketch-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bench.woodsketch");

    let mut harness = app();
    board(&mut harness);
    assert!(harness.state().is_dirty());
    let bounds = harness.state().document().bounds();
    harness.state_mut().save_to(&path).unwrap();
    harness.run();
    assert!(!harness.state().is_dirty());
    assert_eq!(harness.state().file_path(), Some(path.as_path()));

    harness.state_mut().new_document();
    harness.run();
    assert_eq!(harness.state().document().bounds(), None);

    harness.state_mut().open_path(&path).unwrap();
    harness.run();
    assert_eq!(harness.state().document().bounds(), bounds);
    assert_eq!(harness.state().document().container().instances().count(), 1, "the board is still a group");
    assert!(!harness.state().is_dirty());
    snapshot(&mut harness, "reopened");

    // Editing marks it dirty again.
    type_text(&mut harness, " ");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.key_press(Key::Delete);
    harness.run();
    assert!(harness.state().is_dirty());

    // Opening something that isn't a drawing fails cleanly and keeps the current one.
    let junk = dir.join("junk.woodsketch");
    std::fs::write(&junk, "hello").unwrap();
    let error = harness.state_mut().open_path(&junk).unwrap_err();
    assert!(error.contains("isn't a WoodSketch drawing"), "{error}");
    assert_eq!(harness.state().file_path(), Some(path.as_path()));
    std::fs::remove_dir_all(&dir).ok();
}

/// A drawing is looked at from where it was left, and each drawing keeps its own view.
///
/// Reported from use: moving the camera, saving, opening something else and coming back put the
/// view roughly where it was -- but closing the app lost it, and worse, orbiting in the second
/// drawing moved the view in the first one. Nothing was ever saved: Zoom Extents sets only the
/// target and the distance, so the angle you were last at was the app's, not the drawing's, and
/// it followed you from one drawing into the next.
#[test]
fn a_drawing_opens_looking_at_it_from_where_it_was_left() {
    let dir = std::env::temp_dir().join(format!("woodsketch-view-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bench.woodsketch");

    let mut harness = app();
    board(&mut harness);
    // Stand somewhere nobody would land on by chance, so a default can't pass for a restore.
    {
        let camera = harness.state_mut().camera_mut();
        camera.target = glam::Vec3::new(2.0, -3.0, 1.0);
        camera.distance = 37.5;
        camera.yaw = 2.1;
        camera.pitch = 0.9;
    }
    harness.run();
    let saved_from = harness.state().camera().clone();
    harness.state_mut().save_to(&path).unwrap();
    harness.run();
    assert!(!harness.state().is_dirty());

    // Moving the camera after saving is not a change to the drawing: no `*` in the title, no
    // "Save changes?" on the way out. What it does mean is that this view isn't the saved one.
    harness.state_mut().camera_mut().yaw = -0.7;
    harness.run();
    assert!(!harness.state().is_dirty(), "orbiting is not an unsaved change");

    harness.state_mut().new_document();
    harness.run();
    assert_eq!(harness.state().camera().yaw, OrbitCamera::default().yaw, "a new drawing starts at the standard view");

    harness.state_mut().open_path(&path).unwrap();
    harness.run();
    assert_eq!(harness.state().camera(), &saved_from, "the view the drawing was saved at, not the one on screen when it opened");
    std::fs::remove_dir_all(&dir).ok();
}

/// The other half of the same report: one drawing's view must not follow you into the next.
/// Neither of these files holds a view -- they are what an older WoodSketch wrote -- so both
/// open at the standard view framed on the drawing, however the camera was left before.
#[test]
fn one_drawings_view_doesnt_follow_you_into_the_next() {
    let dir = std::env::temp_dir().join(format!("woodsketch-view-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (first, second) = (dir.join("one.woodsketch"), dir.join("two.woodsketch"));
    written(&first, 1);
    written(&second, 3);

    let mut harness = app();
    harness.state_mut().open_path(&first).unwrap();
    harness.run();
    harness.state_mut().camera_mut().yaw = 2.5;
    harness.state_mut().camera_mut().pitch = 1.1;
    harness.run();

    harness.state_mut().open_path(&second).unwrap();
    harness.run();
    let camera = harness.state().camera();
    assert_eq!(camera.yaw, OrbitCamera::default().yaw, "the angle came with us from the drawing before");
    assert_eq!(camera.pitch, OrbitCamera::default().pitch);
    let (min, max) = harness.state().document().bounds().unwrap();
    let middle = ((min + max) * 0.5).as_vec3();
    assert!(camera.target.abs_diff_eq(middle, 1e-3), "and it is framed on this drawing: {:?} vs {middle:?}", camera.target);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn new_asks_before_discarding_unsaved_work() {
    use egui_kittest::kittest::Queryable;

    let mut harness = app();
    board(&mut harness);
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label_contains("New").click();
    harness.run();
    // The drawing is still there while the question is up.
    assert!(harness.state().document().bounds().is_some());
    snapshot(&mut harness, "save_changes");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.state().document().bounds().is_some());

    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Don't Save").click();
    harness.run();
    assert_eq!(harness.state().document().bounds(), None);
    assert!(!harness.state().is_dirty());
}

/// A board `l` long, `w` wide, `t` thick standing at `at`, auto-grouped.
fn add_board(doc: &mut woodsketch_doc::Document, at: glam::DVec3, l: f64, w: f64, t: f64) -> woodsketch_doc::Entity {
    use glam::DVec3;
    let face = doc.edit(|m| m.add_rectangle(at, DVec3::X * w, DVec3::Y * t, DVec3::Z)).unwrap();
    woodsketch_doc::Entity::Instance(doc.push_pull(face, l, true).unwrap().unwrap())
}

#[test]
fn cut_list_shows_parts_and_cutting_diagrams() {
    use egui_kittest::kittest::Queryable;
    use egui_phosphor::regular as ph;
    use glam::DVec3;
    use woodsketch_doc::MaterialKind;

    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        // A plywood cabinet carcass: 2 sides, top and bottom, a back.
        let ply = doc.add_material(MaterialKind::SheetGood);
        let mut carcass = Vec::new();
        for i in 0..2 {
            carcass.push(add_board(doc, DVec3::X * (25.0 * f64::from(i)), 30.0, 23.25, 0.75));
            carcass.push(add_board(doc, DVec3::new(60.0 + 36.0 * f64::from(i), 0.0, 0.0), 34.5, 23.25, 0.75));
        }
        carcass.push(add_board(doc, DVec3::new(0.0, 40.0, 0.0), 34.5, 30.0, 0.75));
        doc.paint(&carcass, Some(ply));
        // A 2x4 frame: two studs and three short pieces.
        let lumber = doc.add_material(MaterialKind::DimensionalLumber);
        let mut frame = Vec::new();
        for i in 0..2 {
            frame.push(add_board(doc, DVec3::new(-20.0 - 6.0 * f64::from(i), 0.0, 0.0), 92.625, 3.5, 1.5));
        }
        for i in 0..3 {
            frame.push(add_board(doc, DVec3::new(-40.0 - 6.0 * f64::from(i), 0.0, 0.0), 46.0, 3.5, 1.5));
        }
        doc.paint(&frame, Some(lumber));
    }
    harness.run();
    type_text(&mut harness, "Z");

    harness.get_by_label(ph::TABLE).click();
    harness.run();
    for label in ["Plywood", "Lumber", "A", "B", "C", "D", "E"] {
        assert!(harness.query_all_by_label(label).next().is_some(), "{label} is listed");
    }
    snapshot(&mut harness, "cut_list_parts");

    harness.get_by_label("Cutting diagrams").click();
    harness.run();
    assert!(harness.query_all_by_label_contains("× Sheet 96\" x 48\"").next().is_some(), "plywood shopping list");
    assert!(harness.query_all_by_label_contains("× 2x4 x").next().is_some(), "lumber shopping list");
    snapshot(&mut harness, "cut_list_diagrams");
}

#[test]
fn draw_a_line_across_a_boards_top_and_push_down_a_rabbet() {
    use glam::DVec3;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 10.0, DVec3::Y * 4.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 2.0, false).unwrap();
    }
    harness.run();
    type_text(&mut harness, "Z");

    type_text(&mut harness, "l");
    assert_eq!(harness.state().tools().active(), ToolId::Line);
    let front = harness.state().to_window(DVec3::new(8.0, 0.0, 2.0)).unwrap();
    let back = harness.state().to_window(DVec3::new(8.0, 4.0, 2.0)).unwrap();
    click(&mut harness, front);
    harness.hover_at(back);
    harness.run();
    assert_eq!(harness.state().tools().measurement_label(), "Length");
    click(&mut harness, back);
    assert_eq!(harness.state().document().model().faces().count(), 7, "the top is split in two");
    snapshot(&mut harness, "line_split");

    type_text(&mut harness, "p");
    let end = harness.state().to_window(DVec3::new(9.0, 2.0, 2.0)).unwrap();
    click(&mut harness, end);
    harness.hover_at(end + egui::vec2(0.0, 40.0));
    harness.run();
    type_text(&mut harness, "1");
    harness.key_press(Key::Enter);
    harness.run();

    let model = harness.state().document().model();
    assert_eq!(model.faces().count(), 8, "a clean rabbet: no patched holes");
    assert!(model.faces().all(|(_, f)| f.holes.is_empty()));
    let (lo, hi) = model.bounds().unwrap();
    assert_eq!((hi - lo).to_array(), [10.0, 4.0, 2.0]);
    snapshot(&mut harness, "rabbet");
}

#[test]
fn tape_a_guide_off_an_edge_then_draw_from_where_it_crosses() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::Guide;
    let mut harness = app();
    harness.state_mut().document_mut().edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 12.0, DVec3::Z));
    harness.run();
    type_text(&mut harness, "Z");

    type_text(&mut harness, "t");
    assert_eq!(harness.state().tools().active(), ToolId::TapeMeasure);
    let on_edge = harness.state().to_window(DVec3::new(6.0, 0.0, 0.0)).unwrap();
    click(&mut harness, on_edge);
    // Off to the side: the tape still runs straight across from the edge, at the cursor.
    harness.hover_at(harness.state().to_window(DVec3::new(14.0, 4.0, 0.0)).unwrap());
    harness.run();
    snapshot(&mut harness, "tape_measuring");
    type_text(&mut harness, "3 1/2");
    harness.key_press(Key::Enter);
    harness.run();
    let guides: Vec<Guide> = harness.state().document().model().guides().map(|(_, g)| g.clone()).collect();
    let [Guide::Line { point, dir }] = guides[..] else { panic!("{guides:?}") };
    assert!((point.y - 3.5).abs() < 1e-9 && dir.cross(DVec3::X).length() < 1e-9, "{point} {dir}");
    snapshot(&mut harness, "tape_guide");

    // A line from where the guide crosses the left edge splits off a 3 1/2" strip.
    type_text(&mut harness, "l");
    let left = harness.state().to_window(DVec3::new(0.0, 3.5, 0.0)).unwrap();
    click(&mut harness, left + egui::vec2(3.0, 2.0));
    let right = harness.state().to_window(DVec3::new(24.0, 3.5, 0.0)).unwrap();
    click(&mut harness, right + egui::vec2(-3.0, 2.0));
    let model = harness.state().document().model();
    assert_eq!(model.faces().count(), 2);
    assert!(model.vertices().any(|(_, p)| p.abs_diff_eq(DVec3::new(0.0, 3.5, 0.0), 1e-9)));

    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Delete Guides").click();
    harness.run();
    assert_eq!(harness.state().document().model().guides().count(), 0);
}

/// Open Window > Default Tray. Told apart from the tray's own "Default Tray" title by being a
/// button: the title is a label.
fn tray_menu(harness: &mut Harness<'_, WoodSketchApp>) {
    use egui_kittest::kittest::{Queryable, by};
    harness.get_by_label("Window").click();
    // Steps rather than `run`: an open menu animates, so it never stops asking to be repainted.
    harness.run_steps(3);
    harness.get(by().role(egui::accesskit::Role::Button).label_contains("Default Tray")).hover();
    harness.run_steps(3);
}

/// Each tray panel has a header bar naming it and a ✕ of its own; closing one leaves the rest
/// where they were, and the Window menu brings it back.
#[test]
fn a_tray_panel_closes_on_its_own_and_comes_back_from_the_window_menu() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    for panel in ["Entity Info", "Materials", "Tags", "Outliner"] {
        assert!(harness.query_by_label(panel).is_some(), "{panel} has a header of its own");
    }
    snapshot(&mut harness, "tray_panels");

    // Each ✕ is named after its panel, so there is one to aim at.
    harness.get_by_label("Close Materials").click();
    harness.run();
    assert!(harness.query_by_label("Materials").is_none(), "Materials is closed");
    for panel in ["Entity Info", "Tags", "Outliner"] {
        assert!(harness.query_by_label(panel).is_some(), "{panel} stayed");
    }

    tray_menu(&mut harness);
    harness.get_by_label("Materials").click();
    harness.run();
    assert!(harness.query_by_label("Materials").is_some(), "Materials is back in the tray");
}

/// Hide All Panels empties the tray and says how to fill it again; Show All Panels brings every
/// panel whether it has anything to work on or not; Automatic goes back to panels appearing when
/// they apply.
#[test]
fn the_window_menu_hides_and_shows_every_panel_at_once() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    tray_menu(&mut harness);
    harness.get_by_label("Hide All Panels").click();
    harness.run();
    for panel in ["Entity Info", "Materials", "Tags", "Outliner"] {
        assert!(harness.query_by_label(panel).is_none(), "{panel} is closed");
    }
    assert!(harness.query_by_label_contains("Every panel is closed").is_some(), "and the tray says how to get them back");

    tray_menu(&mut harness);
    harness.get_by_label("Show All Panels").click();
    harness.run();
    // Each panel's own ✕ says it is there, including the ones about a selection there isn't.
    for panel in ["Board", "Entity Info", "Joinery", "Sizes", "Edge Profile", "Templates", "Materials", "Tags", "Outliner"] {
        assert!(harness.query_by_label(&format!("Close {panel}")).is_some(), "{panel} is in the tray");
    }
    assert!(harness.query_by_label_contains("Select two parts that touch").is_some(), "Joinery says what it needs");
    snapshot(&mut harness, "tray_all_panels");

    tray_menu(&mut harness);
    harness.get_by_label("Automatic").click();
    harness.run();
    assert!(harness.query_by_label("Outliner").is_some(), "the Outliner always has something to show");
    assert!(harness.query_by_label("Joinery").is_none(), "Joinery waits for two parts again");
}

/// Automatic: a panel about the selection appears when the selection says so, and one closed by
/// hand stays closed even when it applies.
#[test]
fn a_panel_about_the_selection_appears_when_it_applies() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    let mut harness = app();
    let (a, b) = {
        let doc = harness.state_mut().document_mut();
        let a = add_board(doc, DVec3::ZERO, 24.0, 1.5, 3.5);
        let b = add_board(doc, DVec3::new(1.5, 0.0, 0.0), 24.0, 1.5, 3.5);
        (a, b)
    };
    harness.run();
    assert!(harness.query_by_label("Joinery").is_none(), "nothing to joint yet");

    harness.state_mut().document_mut().selection_mut().extend([a, b]);
    harness.run();
    assert!(harness.query_by_label("Joinery").is_some(), "two parts selected: the Joinery panel is there");
    assert!(harness.query_by_label("Edge Profile").is_none(), "but Edge profile wants one part");

    harness.get_by_label("Close Joinery").click();
    harness.run();
    assert!(harness.query_by_label("Joinery").is_none(), "closed stays closed");
    harness.state_mut().document_mut().selection_mut().clear();
    harness.run();
    harness.state_mut().document_mut().selection_mut().extend([a, b]);
    harness.run();
    assert!(harness.query_by_label("Joinery").is_none(), "and it doesn't come back by itself");
}

#[test]
fn the_window_is_laid_out_like_sketchup() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    for menu in ["File", "Edit", "View", "Camera", "Draw", "Tools", "Window", "Help"] {
        assert!(harness.query_by_label(menu).is_some(), "{menu} menu");
    }
    // By their exact names: each panel's header is its name, and its ✕ is "Close <name>", so
    // matching on part of a name would find both.
    for panel in ["Default Tray", "Entity Info", "Materials", "Tags", "Outliner"] {
        assert!(harness.query_by_label(panel).is_some(), "{panel}");
    }
    assert!(harness.query_by_label_contains("Measurements").is_some(), "the Measurements box");
    // Draw > Line activates the Line tool, like its L shortcut.
    harness.get_by_label("Draw").click();
    harness.run();
    harness.get_by_label_contains("Line").click();
    harness.run();
    assert_eq!(harness.state().tools().active(), ToolId::Line);

    // The front view shows the sky above the horizon.
    harness.get_by_label("Front").click();
    harness.run();
    snapshot(&mut harness, "front_view");
}

/// Every tool shortcut, typed at the real window, picks its tool. `ToolId`'s own test holds the
/// letters themselves; this holds the way there -- the whole route from a typed character through
/// `keys.rs`, which is where a letter is swallowed by something it shouldn't be (a value being
/// typed, a note taking words, a field holding focus).
#[test]
fn every_tool_shortcut_picks_its_tool() {
    let mut harness = app();
    for tool in ToolId::ALL {
        let key = tool.shortcut();
        if key == '\0' {
            continue;
        }
        // From Select each time, so one tool's state can never decide the next letter's fate.
        type_text(&mut harness, " ");
        assert_eq!(harness.state().tools().active(), ToolId::Select, "Space is Select");
        type_text(&mut harness, &key.to_string());
        assert_eq!(harness.state().tools().active(), tool, "{key} should pick {}", tool.name());
    }
}

/// A drawing that arrives comes up on Select, however it arrived. Keeping the last tool means the
/// Eraser or the Paint Bucket is live over a drawing the moment it opens, and the first click
/// meant to look around changes it.
#[test]
fn a_drawing_that_opens_comes_up_on_select() {
    let dir = std::env::temp_dir().join(format!("woodsketch-tool-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kids room.woodsketch");
    let mut harness = app();
    board(&mut harness);
    harness.state_mut().save_to(&path).unwrap();
    harness.run();

    // Opening one, with the Eraser in hand.
    type_text(&mut harness, "e");
    assert_eq!(harness.state().tools().active(), ToolId::Eraser);
    harness.state_mut().open_path(&path).unwrap();
    harness.run();
    assert_eq!(harness.state().tools().active(), ToolId::Select, "an opened drawing comes up on Select");

    // And a new one.
    type_text(&mut harness, "b");
    assert_eq!(harness.state().tools().active(), ToolId::PaintBucket);
    harness.state_mut().new_document();
    harness.run();
    assert_eq!(harness.state().tools().active(), ToolId::Select, "a new drawing comes up on Select");

    // The tool the keyboard picks still works right afterwards, which is the whole point of
    // handing it back: T measures.
    type_text(&mut harness, "t");
    assert_eq!(harness.state().tools().active(), ToolId::TapeMeasure);
    std::fs::remove_dir_all(&dir).ok();
}

/// Typing in a tray or Entity Info field takes the keyboard, and clicking back in the drawing
/// gives it back. A field that keeps it after the click swallows every shortcut with nothing on
/// screen to say so, which is what "I press T and nothing happens" looks like.
#[test]
fn clicking_back_in_the_drawing_gives_the_keyboard_back() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    board(&mut harness);
    type_text(&mut harness, " ");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    harness.get_all_by_role(egui::accesskit::Role::TextInput).next().expect("name field").click();
    harness.run();
    type_text(&mut harness, "Left side");
    assert_eq!(harness.state().tools().active(), ToolId::Select, "while the field has it, a letter is a letter");
    // Back to the drawing, without Esc or Tab: a click in the viewport is how anybody leaves a
    // field.
    click(&mut harness, pos2(340.0, 600.0));
    type_text(&mut harness, "t");
    assert_eq!(harness.state().tools().active(), ToolId::TapeMeasure, "T measures again once the drawing has the keyboard");
}

#[test]
fn offset_a_door_into_a_frame_and_recess_the_panel() {
    use glam::DVec3;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 36.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 0.75, false).unwrap();
    }
    harness.run();
    type_text(&mut harness, "Z");

    type_text(&mut harness, "f");
    assert_eq!(harness.state().tools().active(), ToolId::Offset);
    let center = harness.state().to_window(DVec3::new(12.0, 18.0, 0.75)).unwrap();
    click(&mut harness, center);
    harness.hover_at(harness.state().to_window(DVec3::new(4.0, 18.0, 0.75)).unwrap());
    harness.run();
    type_text(&mut harness, "2 1/2");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().tools().measurement(), "2 1/2\"");

    // Push the panel down 1/4" inside its frame.
    type_text(&mut harness, "p");
    click(&mut harness, center);
    harness.hover_at(center + egui::vec2(0.0, 30.0));
    harness.run();
    type_text(&mut harness, "1/4");
    harness.key_press(Key::Enter);
    harness.run();
    let model = harness.state().document().model();
    let floor =
        model.faces().find(|(_, f)| f.normal.z > 0.5 && (model.vertex(f.outer[0]).z - 0.5).abs() < 1e-9).map(|(id, _)| id).expect("a recessed panel at 1/2\"");
    let (lo, hi) = model
        .loop_points(&model.face(floor).unwrap().outer)
        .iter()
        .fold((DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    assert!(lo.abs_diff_eq(DVec3::new(2.5, 2.5, 0.5), 1e-9) && hi.abs_diff_eq(DVec3::new(21.5, 33.5, 0.5), 1e-9));
    type_text(&mut harness, "Z");
    snapshot(&mut harness, "door_panel");
}

#[test]
fn drill_a_dowel_hole_with_circle_and_push_pull() {
    use glam::DVec3;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 6.0, DVec3::Y * 4.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 0.75, false).unwrap();
    }
    harness.run();
    type_text(&mut harness, "Z");

    type_text(&mut harness, "c");
    assert_eq!(harness.state().tools().active(), ToolId::Circle);
    let center = harness.state().to_window(DVec3::new(3.0, 2.0, 0.75)).unwrap();
    click(&mut harness, center);
    harness.hover_at(center + egui::vec2(30.0, 0.0));
    harness.run();
    assert_eq!(harness.state().tools().measurement_label(), "Radius");
    type_text(&mut harness, "3/16");
    harness.key_press(Key::Enter);
    harness.run();

    type_text(&mut harness, "p");
    click(&mut harness, center);
    harness.hover_at(center + egui::vec2(0.0, 30.0));
    harness.run();
    type_text(&mut harness, "3/4");
    harness.key_press(Key::Enter);
    harness.run();

    let model = harness.state().document().model();
    let top = model.faces().find(|(_, f)| f.normal.z > 0.5).unwrap().1;
    let bottom = model.faces().find(|(_, f)| f.normal.z < -0.5).unwrap().1;
    assert_eq!((top.holes.len(), bottom.holes.len()), (1, 1), "a hole right through");
    assert_eq!(model.faces().count(), 6 + 24, "the board and the hole's 24 walls");
    snapshot(&mut harness, "dowel_hole");
}

#[test]
fn export_obj_with_materials_stl_and_flat_parts() {
    use egui_kittest::kittest::Queryable;
    use woodsketch_ui_egui::files::ExportFormat;
    let dir = std::env::temp_dir().join(format!("woodsketch-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = app();
    board(&mut harness);
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label_contains("Export").hover();
    harness.run();
    harness.get_by_label("Millimeters").click();
    harness.run();

    harness.state().export_to(&dir.join("bench.obj"), ExportFormat::Obj).unwrap();
    harness.state().export_to(&dir.join("bench.stl"), ExportFormat::Stl).unwrap();
    // And flat for CNC: the board's outline, in millimeters.
    harness.state().export_to(&dir.join("bench.dxf"), ExportFormat::Dxf).unwrap();
    harness.state().export_to(&dir.join("bench.svg"), ExportFormat::Svg).unwrap();
    let dxf = std::fs::read_to_string(dir.join("bench.dxf")).unwrap();
    assert!(
        dxf.contains(
            "
OUTLINE
"
        ) && dxf.contains(
            "
$INSUNITS
70
4
"
        ),
        "millimeters"
    );
    assert!(std::fs::read_to_string(dir.join("bench.svg")).unwrap().contains(r#"class="outline""#));
    let obj = std::fs::read_to_string(dir.join("bench.obj")).unwrap();
    assert!(obj.contains("mtllib bench.mtl") && obj.contains("units: millimeters"));
    assert!(std::fs::read_to_string(dir.join("bench.mtl")).unwrap().contains("newmtl"));
    let stl = std::fs::read_to_string(dir.join("bench.stl")).unwrap();
    assert_eq!(stl.matches("facet normal").count(), 12, "a board: 6 faces, 12 triangles");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn import_an_obj_beside_the_drawing_in_one_undo_step() {
    use egui_kittest::kittest::Queryable;
    use woodsketch_ui_egui::files::ExportFormat;
    let dir = std::env::temp_dir().join(format!("woodsketch-import-obj-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut harness = app();
    board(&mut harness);
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import OBJ Model...");
    harness.key_press(Key::Escape);
    harness.run();
    harness.state().export_to(&dir.join("board.obj"), ExportFormat::Obj).unwrap();
    let bounds = harness.state().document().bounds().unwrap();

    // The Start page's Import, which tells an .obj from a .skp by its name and reads it as the
    // File menu's Import OBJ Model does.
    harness.state_mut().import_model(&dir.join("board.obj")).unwrap();
    harness.run();
    let doc = harness.state().document();
    assert_eq!(doc.container().instances().count(), 2, "the board, and the board read back");
    let imported = doc.container().instances().last().unwrap().1;
    let model = &doc.scene().definition(imported.definition).unwrap().container.model;
    assert_eq!(model.faces().count(), 12, "a board exported as 12 triangles");
    assert_eq!(model.edges().filter(|(_, e)| !e.hidden).count(), 12, "its 12 edges drawn, the diagonals not");
    let (lo, hi) = doc.bounds().unwrap();
    assert!(lo.abs_diff_eq(bounds.0, 1e-9) && hi.abs_diff_eq(bounds.1, 1e-9), "read back where it was");

    harness.state_mut().document_mut().undo();
    assert_eq!(harness.state().document().container().instances().count(), 1, "one undo takes it out");
    std::fs::remove_dir_all(&dir).ok();
}

/// A plan from a CAD program lands in the drawing as linework that can be built from, one undo
/// step, with a group and a tag per layer. The whole path, from the File menu's own item down to
/// what ends up in the model.
#[test]
fn import_a_cad_plan_as_linework_on_its_own_layers() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("woodsketch-import-dxf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A plan as one arrives: a closed outline on one layer, a door swing on another.
    let plan = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n        0\nLWPOLYLINE\n8\nWALLS\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n48.0\n20\n0.0\n10\n48.0\n20\n24.0\n10\n0.0\n20\n24.0\n        0\nARC\n8\nDOORS\n10\n0.0\n20\n0.0\n40\n12.0\n50\n0.0\n51\n90.0\n        0\nDIMENSION\n8\nDIMS\n10\n0.0\n20\n0.0\n        0\nENDSEC\n0\nEOF\n";
    let path = dir.join("plan.dxf");
    std::fs::write(&path, plan).unwrap();

    let mut harness = app();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import CAD Drawing...");
    harness.key_press(Key::Escape);
    harness.run();

    harness.state_mut().import_dxf(&path).unwrap();
    harness.run();
    let doc = harness.state().document();
    assert_eq!(doc.container().instances().count(), 2, "a group for the walls and one for the doors");
    let tags: Vec<String> = doc.container().instances().filter_map(|(_, i)| i.tag.and_then(|t| doc.scene().tag(t)).map(|t| t.name.clone())).collect();
    assert!(tags.contains(&"WALLS".to_owned()) && tags.contains(&"DOORS".to_owned()), "{tags:?}");

    // The closed outline is a face, which is the thing that makes a plan buildable rather than
    // just visible: it can be pushed into a wall.
    let walls = doc
        .container()
        .instances()
        .find(|(_, i)| doc.scene().definition(i.definition).unwrap().name == "WALLS")
        .map(|(_, i)| &doc.scene().definition(i.definition).unwrap().container.model)
        .expect("the walls layer");
    assert!(walls.faces().next().is_some(), "the outline closed");
    let (lo, hi) = walls.bounds().unwrap();
    assert!((hi - lo - glam::DVec3::new(48.0, 24.0, 0.0)).length() < 1e-9, "read at the file's own units: {lo:?} {hi:?}");

    // The dimension it cannot read is said out loud rather than dropped in silence.
    assert!(harness.state().last_error().is_some_and(|e| e.contains("DIMENSION")), "{:?}", harness.state().last_error());

    harness.state_mut().document_mut().undo();
    assert_eq!(harness.state().document().container().instances().count(), 0, "one undo takes the whole import out");
    std::fs::remove_dir_all(&dir).ok();
}

/// What a real architectural plan is mostly made of: a symbol drawn once and placed everywhere it
/// is needed. Before blocks were read, such a plan came in as its walls and little else, with the
/// loss counted and named -- so the thing to drive through the whole app is that the symbols now
/// arrive, as components standing where the plan puts them, and that nothing is reported missing.
#[test]
fn a_cad_plans_repeated_symbols_arrive_as_components_where_the_plan_puts_them() {
    let dir = std::env::temp_dir().join(format!("woodsketch-import-dxf-blocks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // One door, drawn once in the blocks section and placed twice: once at the front, once turned
    // end for end at the back, which is exactly how a plan writes a pair of doors.
    let plan = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n\
         0\nSECTION\n2\nBLOCKS\n\
         0\nBLOCK\n8\n0\n2\nDOOR\n70\n0\n10\n0.0\n20\n0.0\n30\n0.0\n\
         0\nLWPOLYLINE\n8\n0\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n30.0\n20\n0.0\n10\n30.0\n20\n2.0\n10\n0.0\n20\n2.0\n\
         0\nENDBLK\n8\n0\n0\nENDSEC\n\
         0\nSECTION\n2\nENTITIES\n\
         0\nLWPOLYLINE\n8\nWALLS\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n120.0\n20\n0.0\n10\n120.0\n20\n96.0\n10\n0.0\n20\n96.0\n\
         0\nINSERT\n8\nDOORS\n2\nDOOR\n10\n12.0\n20\n0.0\n30\n0.0\n\
         0\nINSERT\n8\nDOORS\n2\nDOOR\n10\n60.0\n20\n96.0\n30\n0.0\n50\n180.0\n\
         0\nENDSEC\n0\nEOF\n";
    let path = dir.join("plan.dxf");
    std::fs::write(&path, plan).unwrap();

    let mut harness = app();
    harness.state_mut().import_dxf(&path).unwrap();
    harness.run();

    // Nothing is reported left out: the plan came in whole, which is the change itself.
    assert!(harness.state().last_error().is_none(), "{:?}", harness.state().last_error());

    let doc = harness.state().document();
    let doors = doc
        .container()
        .instances()
        .find(|(_, i)| doc.scene().definition(i.definition).unwrap().name == "DOORS")
        .map(|(_, i)| &doc.scene().definition(i.definition).unwrap().container)
        .expect("the doors layer");

    // One definition for the symbol, two placements of it -- not two doors' worth of geometry.
    let of: Vec<_> = doors.instances().map(|(_, i)| i.definition).collect();
    assert_eq!(of.len(), 2, "both doors are placed");
    assert_eq!(of[0], of[1], "and both are the same door");
    let door = doc.scene().definition(of[0]).expect("the door itself");
    assert_eq!(door.name, "DOOR");
    assert_eq!(door.kind, woodsketch_doc::DefinitionKind::Component, "a symbol repeated is a component");
    assert!(door.container.model.faces().next().is_some(), "the door's own outline came with it");

    // And each stands where the plan puts it, the second turned end for end.
    let mut at: Vec<glam::DVec3> = doors.instances().map(|(_, i)| i.transform.translation).collect();
    at.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    assert!((at[0] - glam::DVec3::new(12.0, 0.0, 0.0)).length() < 1e-9, "{at:?}");
    assert!((at[1] - glam::DVec3::new(60.0, 96.0, 0.0)).length() < 1e-9, "{at:?}");
    let turned = doors.instances().find(|(_, i)| i.transform.translation.y > 1.0).map(|(_, i)| i.transform).expect("the far door");
    let corner = turned.transform_point3(glam::DVec3::new(30.0, 0.0, 0.0));
    assert!((corner - glam::DVec3::new(30.0, 96.0, 0.0)).length() < 1e-9, "turned end for end, it reaches back along the wall: {corner:?}");

    harness.state_mut().document_mut().undo();
    assert_eq!(harness.state().document().container().instances().count(), 0, "one undo takes the whole import out, doors and all");
    std::fs::remove_dir_all(&dir).ok();
}

/// A DWG is refused with a reason, because the alternative is a file that opens to nothing. The
/// format is undocumented and every open reader of it is GPL.
#[test]
fn a_dwg_is_refused_with_the_reason_and_the_way_round_it() {
    let dir = std::env::temp_dir().join(format!("woodsketch-import-dwg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("plan.DWG");
    std::fs::write(&path, b"AC1032").unwrap();
    let mut harness = app();
    let refused = harness.state_mut().import_dxf(&path).expect_err("refused");
    assert!(refused.contains(".dxf"), "it says what to do instead: {refused}");
    assert_eq!(harness.state().document().container().instances().count(), 0, "and nothing was imported");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn rename_a_board_in_entity_info_for_the_cut_list() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    board(&mut harness);
    type_text(&mut harness, " ");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    // The Name field: the first text field (the Edge profile panel below has its own).
    harness.get_all_by_role(egui::accesskit::Role::TextInput).next().expect("name field").click();
    harness.run();
    // Replace the default "Group#1" while the field has focus; shortcuts don't fire.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    type_text(&mut harness, "Left side");
    assert_eq!(harness.state().tools().active(), ToolId::Select, "typing a name isn't tool shortcuts");
    let doc = harness.state().document();
    let (board, _) = doc.container().instances().next().unwrap();
    assert_eq!(doc.instance_name(board), Some("Left side"));
    let list = woodsketch_doc::cutlist::cut_list(doc.scene());
    assert_eq!(list.materials[0].parts[0].names, vec!["Left side".to_owned()]);
    // One undo step undoes the whole name.
    harness.key_press(Key::Escape);
    harness.run();
    harness.state_mut().document_mut().undo();
    let doc = harness.state().document();
    assert_eq!(doc.instance_name(board), Some("Group#1"));
}

#[test]
fn erase_a_splitting_line_with_the_eraser() {
    use glam::DVec3;
    let mut harness = app();
    harness.state_mut().document_mut().edit(|m| {
        m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 12.0, DVec3::Z);
        m.add_line(DVec3::new(8.0, 0.0, 0.0), DVec3::new(8.0, 12.0, 0.0));
    });
    harness.run();
    type_text(&mut harness, "Z");
    assert_eq!(harness.state().document().model().faces().count(), 2);

    type_text(&mut harness, "e");
    assert_eq!(harness.state().tools().active(), ToolId::Eraser);
    let on_line = harness.state().to_window(DVec3::new(8.0, 7.0, 0.0)).unwrap();
    click(&mut harness, on_line);
    let model = harness.state().document().model();
    assert_eq!(model.faces().count(), 1, "the two halves merged back into one face");
    assert!(model.edges().all(|(id, _)| !model.edge_faces(id).is_empty()), "the line is gone");
}

#[test]
fn drill_through_a_grouped_board() {
    use glam::DVec3;
    let mut harness = app();
    let board = {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 6.0, DVec3::Y * 4.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 0.75, true).unwrap().unwrap()
    };
    harness.run();
    type_text(&mut harness, "Z");

    type_text(&mut harness, "c");
    let center = harness.state().to_window(DVec3::new(3.0, 2.0, 0.75)).unwrap();
    click(&mut harness, center);
    harness.hover_at(center + egui::vec2(30.0, 0.0));
    harness.run();
    type_text(&mut harness, "3/16");
    harness.key_press(Key::Enter);
    harness.run();

    type_text(&mut harness, "p");
    click(&mut harness, center);
    harness.hover_at(center + egui::vec2(0.0, 30.0));
    harness.run();
    type_text(&mut harness, "3/4");
    harness.key_press(Key::Enter);
    harness.run();

    let doc = harness.state().document();
    let def = doc.scene().definition(doc.scene().root.instance(board).unwrap().definition).unwrap();
    let model = &def.container.model;
    let holes: Vec<usize> = model.faces().filter(|(_, f)| f.normal.z.abs() > 0.5).map(|(_, f)| f.holes.len()).collect();
    assert_eq!(holes, vec![1, 1], "the board's top and bottom both have the hole");
    assert_eq!(doc.scene().root.model.faces().count(), 0, "nothing loose left on top of the board");
}

#[test]
fn square_push_pulled_then_a_hole_dragged_through_it() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    let mut harness = app();
    // A 10" square, pulled up 3/4" into a board (auto-grouped).
    type_text(&mut harness, "r");
    click(&mut harness, pos2(600.0, 450.0));
    harness.hover_at(pos2(700.0, 380.0));
    harness.run();
    type_text(&mut harness, "10,10");
    harness.key_press(Key::Enter);
    harness.run();
    type_text(&mut harness, "Z");
    let (lo, hi) = harness.state().document().bounds().unwrap();
    let middle = (lo + hi) * 0.5;
    type_text(&mut harness, "p");
    let center = harness.state().to_window(middle).unwrap();
    click(&mut harness, center);
    harness.hover_at(center - egui::vec2(0.0, 40.0));
    harness.run();
    type_text(&mut harness, "3/4");
    harness.key_press(Key::Enter);
    harness.run();
    type_text(&mut harness, "Z");

    // A circle in the middle of the top.
    let top_center = harness.state().to_window(middle + DVec3::Z * 0.75).unwrap();
    type_text(&mut harness, "c");
    click(&mut harness, top_center);
    harness.hover_at(top_center + egui::vec2(40.0, 0.0));
    harness.run();
    type_text(&mut harness, "2");
    harness.key_press(Key::Enter);
    harness.run();

    // Push it down by mouse, well past the bottom.
    type_text(&mut harness, "p");
    click(&mut harness, top_center);
    click(&mut harness, top_center + egui::vec2(0.0, 250.0));

    let doc = harness.state().document();
    let all_faces: Vec<_> = doc
        .scene()
        .definitions()
        .flat_map(|(_, d)| d.container.model.faces().map(|(_, f)| f.clone()).collect::<Vec<_>>())
        .chain(doc.scene().root.model.faces().map(|(_, f)| f.clone()))
        .collect();
    let holes: Vec<usize> = all_faces.iter().filter(|f| f.normal.z.abs() > 0.5).map(|f| f.holes.len()).collect();
    assert_eq!(holes, vec![1, 1], "top and bottom both open: you can see through");
    assert_eq!(doc.scene().bounds().unwrap().0.z, 0.0, "nothing pokes out below");

    harness.key_press(Key::Escape);
    harness.run();
    harness.get_by_label("Top").click();
    harness.run();
    snapshot(&mut harness, "hole_top");
}

#[test]
fn an_open_group_is_boxed_and_labeled() {
    use glam::DVec3;
    let mut harness = app();
    let board = {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 6.0, DVec3::Y * 4.0, DVec3::Z)).unwrap();
        let board = doc.push_pull(face, 0.75, true).unwrap().unwrap();
        doc.rename_instance(board, "Shelf");
        board
    };
    harness.run();
    type_text(&mut harness, "Z");
    assert!(harness.state().tools().overlay(harness.state().document()).dashed.is_empty(), "no box at the top level");

    harness.state_mut().document_mut().enter(board);
    harness.run();
    let overlay = harness.state().tools().overlay(harness.state().document());
    assert_eq!(overlay.dashed.len(), 12, "a dashed box around the open group");
    assert_eq!(harness.state().document().path_names(), vec!["Shelf".to_owned()]);
    snapshot(&mut harness, "editing_group");
}

#[test]
fn ctrl_switches_the_tape_between_guides_and_measuring() {
    let mut harness = app();
    type_text(&mut harness, "t");
    harness.hover_at(pos2(600.0, 450.0));
    harness.run();
    assert!(harness.state().tools().status().starts_with("Create Guide Lines"));
    // Taps of Ctrl on its own cycle the modes, as in SketchUp.
    for expected in ["Create Guide Points", "Measure", "Create Guide Lines", "Create Guide Points", "Measure"] {
        ctrl_tap(&mut harness);
        let status = harness.state().tools().status();
        assert!(status.starts_with(expected), "{status}");
    }
    snapshot(&mut harness, "tape_measure_only");
}

#[test]
fn boards_hide_the_guides_behind_them() {
    use glam::DVec3;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 12.0, DVec3::Y * 4.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 12.0, true).unwrap();
        // A guide running behind the block (it's in front of the camera only past the block).
        doc.edit(|m| m.add_guide(woodsketch_doc::Guide::Line { point: DVec3::new(0.0, 7.0, 3.0), dir: DVec3::X }));
        doc.edit(|m| m.add_guide(woodsketch_doc::Guide::Line { point: DVec3::new(6.0, 0.0, 0.0), dir: DVec3::Z }));
    }
    harness.run();
    type_text(&mut harness, "Z");
    snapshot(&mut harness, "guides_behind_board");
}

#[test]
fn line_infers_parallel_to_a_hovered_edge() {
    use glam::DVec3;
    let mut harness = app();
    harness.state_mut().document_mut().edit(|m| {
        m.add_line(DVec3::new(0.0, 0.0, 0.0), DVec3::new(24.0, 12.0, 0.0));
        m.add_line(DVec3::new(0.0, 18.0, 0.0), DVec3::new(2.0, 18.0, 0.0));
    });
    harness.run();
    type_text(&mut harness, "Z");
    type_text(&mut harness, "l");
    // Pass over the slanted edge, then start from the short line's end.
    let on_edge = harness.state().to_window(DVec3::new(12.0, 6.0, 0.0)).unwrap();
    harness.hover_at(on_edge);
    harness.run();
    let start = harness.state().to_window(DVec3::new(0.0, 18.0, 0.0)).unwrap();
    click(&mut harness, start);
    let along = DVec3::new(24.0, 12.0, 0.0).normalize();
    let near = harness.state().to_window(DVec3::new(0.0, 18.0, 0.0) + along * 16.0).unwrap() + egui::vec2(2.0, 1.0);
    harness.hover_at(near);
    harness.run();
    let overlay = harness.state().tools().overlay(harness.state().document());
    assert_eq!(overlay.guide.and_then(|g| g.along), Some(woodsketch_tools::infer::Along::Parallel));
    snapshot(&mut harness, "parallel_inference");
}

#[test]
fn rectangle_on_a_closed_board_opens_and_escapes_with_esc() {
    use glam::DVec3;
    let mut harness = app();
    let board = {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 12.0, DVec3::Y * 8.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 0.75, true).unwrap().unwrap()
    };
    harness.run();
    type_text(&mut harness, "Z");

    // Drawing a rectangle on the closed board's top opens the group as a double-click would.
    type_text(&mut harness, "r");
    let top = harness.state().to_window(DVec3::new(6.0, 4.0, 0.75)).unwrap();
    click(&mut harness, top);
    assert_eq!(harness.state().document().path(), [board], "the board opened");
    // Esc steps out of the auto-opened group, and the drawing continues outside it.
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().document().path().is_empty(), "Esc leaves the group mid-drawing");
    click(&mut harness, top + egui::vec2(70.0, 50.0));
    let doc = harness.state().document();
    assert_eq!(doc.model().faces().count(), 1, "the rectangle finished outside, loose at the top level");
    // Esc again cancels the drawing for good; the rectangle outside stays.
    harness.key_press(Key::Escape);
    harness.run();
    let doc = harness.state().document();
    assert_eq!(doc.model().faces().count(), 1, "the outside rectangle stays");
}

#[test]
fn push_pull_and_offset_open_a_closed_board() {
    use glam::DVec3;
    let mut harness = app();
    let board = {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 12.0, DVec3::Y * 8.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 0.75, true).unwrap().unwrap()
    };
    harness.run();
    type_text(&mut harness, "Z");

    // Pull the closed board's top up to 1 1/2" thick, straight from outside the group.
    type_text(&mut harness, "p");
    let top = harness.state().to_window(DVec3::new(6.0, 4.0, 0.75)).unwrap();
    harness.hover_at(top);
    harness.run();
    assert!(!harness.state().tools().overlay(harness.state().document()).highlight.is_empty(), "the face highlights");
    click(&mut harness, top);
    assert_eq!(harness.state().document().path(), &[board], "the board opened");
    harness.hover_at(top - egui::vec2(0.0, 30.0));
    harness.run();
    type_text(&mut harness, "3/4");
    harness.key_press(Key::Enter);
    harness.run();
    let (lo, hi) = harness.state().document().bounds().unwrap();
    assert!(((hi - lo).z - 1.5).abs() < 1e-9, "{}", hi - lo);

    // Close it, then Offset its top from outside: a 1" frame.
    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().document().path().is_empty());
    type_text(&mut harness, "f");
    let top = harness.state().to_window(DVec3::new(6.0, 4.0, 1.5)).unwrap();
    click(&mut harness, top);
    assert_eq!(harness.state().document().path(), &[board]);
    harness.hover_at(harness.state().to_window(DVec3::new(2.0, 4.0, 1.5)).unwrap());
    harness.run();
    type_text(&mut harness, "1");
    harness.key_press(Key::Enter);
    harness.run();
    let model = harness.state().document().model();
    assert_eq!(model.faces().filter(|(_, f)| f.normal.z > 0.5).count(), 2, "frame and panel on the top");
}

#[test]
fn a_pine_stud_lists_as_a_2x4_and_buys_an_8_foot_board() {
    use egui_kittest::kittest::Queryable;
    use egui_phosphor::regular as ph;
    use glam::DVec3;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
        doc.push_pull(face, 84.0, true).unwrap();
    }
    harness.run();
    type_text(&mut harness, "Z");
    harness.get_all_by_label(ph::PLUS).next().expect("Materials + button").click();
    harness.run();
    harness.get_by_label("Pine Lumber").click();
    harness.run();
    snapshot(&mut harness, "pine_lumber_editor");
    // Paint the stud: any face paints the whole board.
    let side = harness.state().to_window(DVec3::new(0.75, 0.0, 42.0)).unwrap();
    click(&mut harness, side);

    harness.get_by_label(ph::TABLE).click();
    harness.run();
    assert!(harness.query_by_label("2x4").is_some(), "the stud's stock is a 2x4");
    harness.get_by_label("Cutting diagrams").click();
    harness.run();
    assert!(harness.query_all_by_label_contains("1 × 2x4 x 96\"").next().is_some(), "buy one 8' 2x4");
    snapshot(&mut harness, "pine_stud_cut_list");
}

#[test]
fn the_cut_list_calls_out_parts_needing_a_material() {
    use egui_kittest::kittest::Queryable;
    use egui_phosphor::regular as ph;
    use glam::DVec3;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        let top = add_board(doc, DVec3::ZERO, 30.0, 12.0, 0.75);
        doc.paint(&[top], Some(oak));
        add_board(doc, DVec3::X * 20.0, 28.0, 3.5, 0.75);
    }
    harness.run();
    harness.get_by_label(ph::TABLE).click();
    harness.run();
    assert!(harness.query_all_by_label_contains("1 part needs a material").next().is_some());
    assert!(harness.query_by_label("Needs a material").is_some());
    snapshot(&mut harness, "cut_list_needs_material");
    // "Edit material" opens Red Oak's editor in the tray, without the Paint Bucket.
    harness.get_by_label_contains("Edit material").click();
    harness.run();
    assert!(harness.query_by_label("Editing Red Oak").is_some());
    assert_ne!(harness.state().tools().active(), ToolId::PaintBucket);
}

/// Edit > Flip Along > Red Direction on two selected boards, through the real menu.
#[test]
fn edit_flip_along_mirrors_the_selection() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::Entity;
    let mut harness = app();
    let (left, right) = {
        let doc = harness.state_mut().document_mut();
        // Different heights, so the swap is something you can see.
        let mut board = |x: f64, tall: f64| {
            let face = doc.edit(|m| m.add_rectangle(DVec3::new(x, 0.0, 0.0), DVec3::X * 1.5, DVec3::Y * 3.5, DVec3::Z)).unwrap();
            doc.push_pull(face, tall, true).unwrap().unwrap()
        };
        let (left, right) = (board(0.0, 30.0), board(20.0, 12.0));
        doc.selection_mut().extend([Entity::Instance(left), Entity::Instance(right)]);
        (left, right)
    };
    harness.run();
    type_text(&mut harness, "Z");
    let span = |harness: &Harness<'_, WoodSketchApp>, id| {
        let doc = harness.state().document();
        let instance = doc.container().instance(id).unwrap();
        let xs: Vec<f64> = doc.scene().instance_box_corners(instance).iter().map(|p| p.x).collect();
        (xs.iter().copied().fold(f64::INFINITY, f64::min), xs.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    };
    let (before, was_left, was_right) = (harness.state().document().bounds().unwrap(), span(&harness, left), span(&harness, right));

    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label_contains("Flip Along").hover();
    harness.run();
    harness.get_by_label("Red Direction").click();
    harness.run();

    let after = harness.state().document().bounds().unwrap();
    assert!(after.0.abs_diff_eq(before.0, 1e-9) && after.1.abs_diff_eq(before.1, 1e-9), "the pair stays in its box");
    assert_eq!(span(&harness, left), was_right, "the left board has taken the right one's place");
    assert_eq!(span(&harness, right), was_left, "and the right one the left's");
    snapshot(&mut harness, "flipped_along_red");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(span(&harness, left), was_left, "one undo puts them back");
}

#[test]
fn entity_info_shows_a_parts_grain_and_lets_you_turn_it() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    let mut harness = app();
    let door = {
        let doc = harness.state_mut().document_mut();
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        // A 30" wide, 12" tall door standing up.
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 30.0, DVec3::Y * 0.75, DVec3::Z)).unwrap();
        let door = doc.push_pull(face, 12.0, true).unwrap().unwrap();
        doc.paint(&[woodsketch_doc::Entity::Instance(door)], Some(oak));
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(door)]);
        door
    };
    harness.run();
    type_text(&mut harness, "Z");
    assert!(harness.query_by_label("30\" x 12\" x 3/4\"").is_some(), "size, longest side first");
    assert!(harness.query_by_label("Red Oak, 3/4\" board, glued up from 2").is_some(), "12\" is wider than any red oak board");
    assert!(harness.state().tools().overlay(harness.state().document()).grain.is_some(), "a grain arrow");
    snapshot(&mut harness, "part_grain_along_length");
    // Turn the grain to run up the 12" side.
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Along its length")).click();
    harness.run();
    harness.get_by_label("Along the 12\" side").click();
    harness.run();
    assert_eq!(harness.state().document().part_size(door), Some([12.0, 30.0, 0.75]));
    assert!(harness.query_by_label("12\" x 30\" x 3/4\"").is_some());
    snapshot(&mut harness, "part_grain_turned");
}

#[test]
fn board_tool_draws_a_stud_and_a_plywood_shelf_from_stock() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    type_text(&mut harness, "w");
    assert_eq!(harness.state().tools().active(), ToolId::Board);
    assert!(harness.query_by_label("Board").is_some(), "the Board panel shows");

    // A whole board typed: picks a 2x4 (adding Pine Lumber), then click, aim and type the length.
    type_text(&mut harness, "2x4x96");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().tools().board().picked.as_ref().unwrap().name, "2x4");
    click(&mut harness, pos2(600.0, 450.0));
    harness.hover_at(pos2(760.0, 470.0));
    harness.run();
    type_text(&mut harness, "8'");
    harness.key_press(Key::Enter);
    harness.run();
    let doc = harness.state().document();
    let stud = doc.container().instances().next().expect("a board").0;
    assert_eq!(doc.part_size(stud), Some([96.0, 3.5, 1.5]));

    // Plywood from the library, at 3/4", drawn as a rectangle.
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Pine Lumber")).click();
    harness.run();
    // The list is taller than the drop-down, and egui 0.38 puts a row that is scrolled out of
    // sight into the accessibility tree all the same, where a click at its own coordinates lands
    // outside the clip and is rightly ignored. Bring it into view first, as a person would.
    harness.get_by_label("Baltic Birch Plywood").scroll_to_me();
    harness.run();
    harness.get_by_label("Baltic Birch Plywood").click();
    harness.run();
    assert_eq!(harness.state().tools().board().picked.as_ref().unwrap().name, "3/4\" sheet", "sheets start at 3/4\"");
    click(&mut harness, pos2(500.0, 550.0));
    harness.hover_at(pos2(420.0, 600.0));
    harness.run();
    type_text(&mut harness, "30,11 1/4");
    harness.key_press(Key::Enter);
    harness.run();

    let list = woodsketch_doc::cutlist::cut_list(harness.state().document().scene());
    let names: Vec<&str> = list.materials.iter().map(|m| m.name.as_str()).collect();
    assert!(names.contains(&"Pine Lumber") && names.contains(&"Baltic Birch Plywood"), "{names:?}");
    let shelf = list.materials.iter().find(|m| m.name == "Baltic Birch Plywood").unwrap();
    let part = &shelf.parts[0];
    assert_eq!((part.length, part.width, part.thickness), (30.0, 11.25, 0.75));
    type_text(&mut harness, "Z");
    snapshot(&mut harness, "board_tool");
}

#[test]
fn board_panel_switches_material() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    type_text(&mut harness, "w");
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Pick a material")).click();
    harness.run();
    harness.get_by_label("Pine Lumber").click();
    harness.run();
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Pine Lumber")).click();
    harness.run();
    snapshot(&mut harness, "board_material_open");
    let walnut = harness.query_by_label("Walnut");
    assert!(walnut.is_some(), "other woods are offered");
    walnut.unwrap().click();
    harness.run();
    let picked = harness.state().tools().board().picked.clone().unwrap();
    let name = harness.state().document().scene().material(picked.material).unwrap().name.clone();
    assert_eq!(name, "Walnut");
}

#[test]
fn board_panel_adds_a_custom_lumber_size() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    type_text(&mut harness, "w");
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Pick a material")).click();
    harness.run();
    harness.get_by_label("Pine Lumber").click();
    harness.run();
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("2x4 (1 1/2\" x 3 1/2\")")).click();
    harness.run();
    harness.get_by_label("Custom size...").click();
    harness.run();
    let count = harness.get_all_by_role(egui::accesskit::Role::TextInput).count();
    assert!(count >= 2, "thickness and width fields");
    for (index, text) in [(count - 2, "1 1/4"), (count - 1, "2 1/2")] {
        harness.get_all_by_role(egui::accesskit::Role::TextInput).nth(index).unwrap().click();
        harness.run();
        type_text(&mut harness, text);
    }
    snapshot(&mut harness, "board_custom_size");
    harness.get_by_label("Add to Pine Lumber").click();
    harness.run();
    let picked = harness.state().tools().board().picked.clone().unwrap();
    assert_eq!(picked.stock, woodsketch_doc::board::Stock::Section { thickness: 1.25, width: 2.5 });
    assert!(harness.query_by_label("Add to Pine Lumber").is_none(), "the form closes");
}

#[test]
fn joinery_panel_cuts_a_dado_and_makes_a_mortise_and_tenon() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    let (side, shelf, stile, rail) = {
        let doc = harness.state_mut().document_mut();
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        let mut add = |origin: DVec3, length_dir: DVec3, width_dir: DVec3, [length, width, thickness]: [f64; 3]| {
            doc.add_board(&Board { origin, length_dir, width_dir, length, width, thickness }, Some(oak)).unwrap()
        };
        // A side standing up and a shelf reaching 1/4" into it.
        let side = add(DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = add(DVec3::new(-0.25, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        // A stile and a rail butting into it, off to the side.
        let stile = add(DVec3::new(40.0, 0.0, 0.0), DVec3::Z, DVec3::X, [30.0, 3.0, 1.5]);
        let rail = add(DVec3::new(43.0, 0.0, 12.5), DVec3::X, -DVec3::Z, [20.0, 2.5, 1.5]);
        (side, shelf, stile, rail)
    };
    let select = |harness: &mut Harness<'_, WoodSketchApp>, parts: [woodsketch_doc::InstanceId; 2]| {
        let doc = harness.state_mut().document_mut();
        doc.selection_mut().clear();
        doc.selection_mut().extend(parts.map(woodsketch_doc::Entity::Instance));
        harness.run();
    };
    select(&mut harness, [shelf, side]);
    type_text(&mut harness, "Z");
    assert!(harness.query_by_label("Joinery").is_some(), "the Joinery panel shows for two parts");
    harness.get_by_label("Cut Group#2 into Group#1").click();
    harness.run();
    assert_eq!(harness.state().document().joints_of(side).len(), 1);
    assert!(harness.query_by_label("Dado cut in Group#1.").is_some());
    // Joined now: the panel says so, and tucks the picker away.
    assert!(harness.query_by_label("Already joined:").is_some());
    assert!(harness.query_by_label_contains("Dado, 1/4\" deep").is_some());
    assert!(harness.query_by_label("Cut Group#2 into Group#1").is_none(), "no second cut offered");
    assert!(harness.query_by_label("Add another joint").is_some());
    snapshot(&mut harness, "joinery_dado");

    select(&mut harness, [rail, stile]);
    // Butted: a dado or rabbet is offered first; pick mortise and tenon instead.
    assert!(harness.query_by_label("Let Group#4 into Group#3").is_some());
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Dado, groove or rabbet")).click();
    harness.run();
    harness.get_by_label("Mortise and tenon").click();
    harness.run();
    harness.get_by_label("Tenon on Group#4, mortise in Group#3").click();
    harness.run();
    let doc = harness.state().document();
    assert_eq!(doc.joints_of(stile).len(), 1);
    assert!(doc.part_size(rail).unwrap()[0] > 20.0, "the rail is longer by its tenon");
    // Entity Info lists a part's joints.
    harness.state_mut().document_mut().selection_mut().clear();
    harness.state_mut().document_mut().selection_mut().extend([woodsketch_doc::Entity::Instance(side)]);
    harness.run();
    assert!(harness.query_by_label_contains("Dado with Group#2").is_some());
    // Pull the shelf and rail out to see the dado, tenon and mortise.
    let doc = harness.state_mut().document_mut();
    doc.transform_entities(&[woodsketch_doc::Entity::Instance(shelf)], &[glam::DAffine3::from_translation(DVec3::new(6.0, 0.0, 6.0))], false).unwrap();
    doc.transform_entities(&[woodsketch_doc::Entity::Instance(rail)], &[glam::DAffine3::from_translation(DVec3::new(6.0, 0.0, 0.0))], false).unwrap();
    doc.selection_mut().clear();
    harness.run();
    type_text(&mut harness, "Z");
    snapshot(&mut harness, "joinery_apart");
}

#[test]
fn joinery_panel_lets_a_butted_top_into_a_rabbet() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    let (side, top) = {
        let doc = harness.state_mut().document_mut();
        let pine = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Pine").unwrap());
        let mut add = |origin: DVec3, length_dir: DVec3, width_dir: DVec3, [length, width, thickness]: [f64; 3]| {
            doc.add_board(&Board { origin, length_dir, width_dir, length, width, thickness }, Some(pine)).unwrap()
        };
        let side = add(DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        // The top butts the side's inner face, flush with its top.
        let top = add(DVec3::new(0.0, 0.0, 29.25), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        let doc = harness.state_mut().document_mut();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(top), woodsketch_doc::Entity::Instance(side)]);
        (side, top)
    };
    harness.run();
    type_text(&mut harness, "Z");
    // Every joint is listed; the ones that need the parts placed differently say so.
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Dado, groove or rabbet")).click();
    harness.run();
    assert!(harness.query_by_label("Half-lap (place the parts first)").is_some());
    assert!(harness.query_by_label("Box joint").is_some(), "a top flush with the side's end is a corner");
    snapshot(&mut harness, "joinery_picker");
    harness.get_by_label("Dado, groove or rabbet").click();
    harness.run();
    harness.get_by_label("Let Group#2 into Group#1").click();
    harness.run();
    let doc = harness.state().document();
    assert_eq!(doc.joints_of(side)[0].0.kind, woodsketch_doc::joinery::JointKind::Rabbet);
    assert_eq!(doc.part_size(top).unwrap()[0], 20.25, "the top grew into the rabbet");
    assert!(harness.query_by_label_contains("Rabbet cut in Group#1").is_some());
}

/// A drawing with `boards` boards along the x axis, as another program would write it.
fn written(path: &std::path::Path, boards: usize) {
    let mut doc = woodsketch_doc::Document::default();
    for i in 0..boards {
        let at = glam::DVec3::X * (i as f64 * 4.0);
        doc.edit(|m| m.add_rectangle(at, at + glam::DVec3::X * 3.0, at + glam::DVec3::Y * 2.0, glam::DVec3::Z));
    }
    woodsketch_doc::file::save(doc.scene(), path).unwrap();
}

#[test]
fn the_drawing_reloads_when_its_file_changes_outside_and_ctrl_z_goes_back() {
    // Issue #6: an assistant working through `woodsketch-cli` saves the drawing, and the window
    // kept showing the old one. Now the file is watched and read again as one undo step.
    let dir = std::env::temp_dir().join(format!("woodsketch-watch-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kitchen.woodsketch");
    written(&path, 1);

    let mut harness = app();
    harness.state_mut().open_path(&path).unwrap();
    harness.run();
    assert_eq!(harness.state().document().model().faces().count(), 1);
    // Look at it from somewhere particular: a reload must not move the camera.
    type_text(&mut harness, "Z");
    harness.run();
    let view_before = harness.state().to_window(glam::DVec3::ZERO);

    // Something else edits the file (the assistant adding a part).
    written(&path, 3);
    harness.state_mut().check_file_now();
    harness.run();

    assert_eq!(harness.state().document().model().faces().count(), 3, "the new parts are on screen");
    assert!(!harness.state().is_dirty(), "reloading isn't an unsaved change");
    assert_eq!(harness.state().to_window(glam::DVec3::ZERO), view_before, "the camera stayed put");

    // The reload is one undo step, so Ctrl+Z goes back to the drawing as it was.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().document().model().faces().count(), 1, "back to before the reload");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    harness.run();
    assert_eq!(harness.state().document().model().faces().count(), 3, "and forward again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unsaved_changes_are_not_thrown_away_by_a_change_on_disk() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("woodsketch-watch-ask-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("hutch.woodsketch");
    written(&path, 1);

    let mut harness = app();
    harness.state_mut().open_path(&path).unwrap();
    harness.run();
    // Draw something here, so there's unsaved work to lose.
    board(&mut harness);
    assert!(harness.state().is_dirty());
    let mine = harness.state().document().model().faces().count();

    written(&path, 4);
    harness.state_mut().check_file_now();
    harness.run();
    // Asked, not reloaded over the top.
    assert!(harness.query_by_label("The file changed outside WoodSketch").is_some());
    assert_eq!(harness.state().document().model().faces().count(), mine, "nothing lost while asking");
    snapshot(&mut harness, "reload_asks");

    harness.get_by_label("Keep mine").click();
    harness.run();
    assert_eq!(harness.state().document().model().faces().count(), mine, "kept");
    assert!(harness.query_by_label("The file changed outside WoodSketch").is_none());

    // Asked once: it doesn't nag on every check.
    harness.state_mut().check_file_now();
    harness.run();
    assert!(harness.query_by_label("The file changed outside WoodSketch").is_none(), "asked once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_crash_leaves_unsaved_work_to_recover() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("woodsketch-recover-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // What a crashed session left: a drawing with a board, and the file it belonged to.
    let mut doc = woodsketch_doc::Document::default();
    doc.edit(|m| m.add_rectangle(glam::DVec3::ZERO, glam::DVec3::X * 3.0, glam::DVec3::Y * 2.0, glam::DVec3::Z));
    std::fs::write(dir.join("autosave-1.woodsketch"), woodsketch_doc::file::to_string(doc.scene())).unwrap();
    std::fs::write(dir.join("autosave-1.path"), "C:/Shop/Nightstand.woodsketch").unwrap();

    let mut harness = app();
    harness.state_mut().use_autosave_folder(dir.clone());
    harness.run();
    assert!(harness.query_by_label("Recover unsaved work?").is_some());
    assert!(harness.query_by_label_contains("Nightstand").is_some());
    snapshot(&mut harness, "recover");
    harness.get_by_label("Recover").click();
    harness.run();
    assert_eq!(harness.state().document().model().faces().count(), 1, "the work is back");
    assert!(harness.state().is_dirty(), "and not saved yet");
    assert_eq!(harness.state().file_path(), Some(std::path::Path::new("C:/Shop/Nightstand.woodsketch")));
    assert!(harness.query_by_label("Recover unsaved work?").is_none());
    assert!(!dir.join("autosave-1.woodsketch").exists(), "the recovered copy is cleaned up");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Work reaches the disk by itself a few seconds after the editing stops. The unit tests in
/// `autosave` hold the decision with the clock handed to them; this holds the wiring -- that the
/// app really asks, and that the repaint it schedules arrives, so the copy is written while
/// nobody is touching the mouse rather than waiting for the next thing that happens to cause a
/// frame. That is the whole protection against a quiet stop, which runs no panic hook.
#[test]
fn unsaved_work_reaches_the_disk_soon_after_the_editing_stops() {
    let dir = std::env::temp_dir().join(format!("woodsketch-autosave-soon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut harness = app();
    harness.state_mut().use_autosave_folder(dir.clone());
    harness.run();
    let copies = || {
        std::fs::read_dir(&dir).map(|entries| entries.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "woodsketch")).count()).unwrap_or_default()
    };
    assert_eq!(copies(), 0, "nothing to save yet");

    harness.state_mut().document_mut().edit(|m| m.add_rectangle(glam::DVec3::ZERO, glam::DVec3::X * 3.0, glam::DVec3::Y * 2.0, glam::DVec3::Z));
    harness.run();
    assert!(harness.state().is_dirty(), "an edit nobody has saved");

    // Generous: the point is that it happens on its own and soon, not that it happens at five
    // seconds exactly. A machine under load mustn't fail this.
    //
    // Fixed steps rather than `run()`, as the drag helper above does: `run()` keeps stepping
    // until the app stops asking for an immediate repaint and panics if it never does, and over
    // several seconds of real time something in a live app always does. This loop only needs
    // frames to go by so the autosave gets a chance to look at the clock.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while copies() == 0 {
        assert!(std::time::Instant::now() < deadline, "30 seconds after an edit, nothing had been autosaved");
        std::thread::sleep(std::time::Duration::from_millis(100));
        harness.run_steps(2);
    }

    let file = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "woodsketch")).expect("the copy");
    let saved = woodsketch_ui_egui::files::Files::read(&file).expect("the copy opens");
    assert_eq!(saved.model().faces().count(), 1, "the work itself is in it");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_crash_is_offered_for_a_report_at_the_next_start() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("woodsketch-crash-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // What the panic hook saved.
    let crash = woodsketch_doc::feedback::Crash {
        message: "index out of bounds: the len is 3 but the index is 7".into(),
        location: "crates/doc/src/model.rs:120:9".into(),
        frames: vec!["woodsketch_doc::joinery::rebuilt_without (crates/doc/src/joinery.rs:980:17)".into()],
        version: "0.1.47".into(),
    };
    std::fs::write(dir.join("crash.txt"), crash.to_text()).unwrap();

    let mut harness = app();
    harness.state_mut().use_crash_folder(dir.clone());
    harness.run();
    assert!(harness.query_by_label("WoodSketch ran into a problem").is_some());
    snapshot(&mut harness, "crash_offered");
    harness.get_by_label("Report it...").click();
    harness.run();
    assert!(harness.query_by_label("WoodSketch ran into a problem").is_none());
    assert!(harness.query_by_label("Report a Problem").is_some(), "the report form opens");
    assert!(harness.query_by_label_contains("Crashed (in 0.1.47): index out of bounds").is_some(), "with the crash in its details");
    assert!(harness.query_by_label_contains("at crates/doc/src/model.rs:120:9").is_some());
    assert!(harness.query_by_label_contains("from woodsketch_doc::joinery::rebuilt_without").is_some(), "and the calls that led there");
    assert!(!dir.join("crash.txt").exists(), "offered once");
    snapshot(&mut harness, "crash_report");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A run that ended where no Rust code of ours ran again -- a graphics driver taking the process
/// down, running out of memory, a stack overflow -- leaves only the note saying a run was under
/// way. That is offered too, and says plainly that it doesn't know why, rather than promising a
/// fault and a place in the code the way a panic's offer does.
#[test]
fn a_run_that_stopped_without_a_word_is_offered_too() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("woodsketch-quiet-stop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The note the run that died left behind, found still there by the run after it.
    std::fs::write(dir.join("running.txt"), "0.1.80").unwrap();
    woodsketch_ui_egui::crash::running(&dir);

    let mut harness = app();
    harness.state_mut().use_crash_folder(dir.clone());
    harness.run();
    assert!(harness.query_by_label("WoodSketch ran into a problem").is_some());
    assert!(
        harness.query_by_label_contains("left nothing behind to say why").is_some(),
        "it says there is nothing to go on, not that it knows where in the code it was"
    );
    harness.get_by_label("Report it...").click();
    harness.run();
    assert!(harness.query_by_label("Report a Problem").is_some(), "the report form opens");
    assert!(
        harness.query_by_label_contains("Crashed (in 0.1.80): WoodSketch stopped without saying why").is_some(),
        "naming the version that stopped, which came out of the note"
    );
    // This run's own note is left alone: it is still running.
    assert!(dir.join("running.txt").exists(), "this run is still under way");
    assert!(!dir.join("stopped.txt").exists(), "the last run's note is used up");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn outliner_shows_the_whole_tree_and_picks_nested_parts() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    let (assembly, legs) = {
        let doc = harness.state_mut().document_mut();
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        let painted = doc
            .add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::Z, width_dir: DVec3::X, length: 24.0, width: 1.5, thickness: 1.5 }, Some(oak))
            .unwrap();
        let bare = doc
            .add_board(&Board { origin: DVec3::new(10.0, 0.0, 0.0), length_dir: DVec3::Z, width_dir: DVec3::X, length: 24.0, width: 1.5, thickness: 1.5 }, None)
            .unwrap();
        doc.rename_instance(painted, "Front leg");
        doc.rename_instance(bare, "Back leg");
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(painted), woodsketch_doc::Entity::Instance(bare)]);
        let assembly = doc.group_selection(woodsketch_doc::DefinitionKind::Group).unwrap();
        doc.rename_instance(assembly, "Base");
        doc.selection_mut().clear();
        // Open the base once, so its fold in the Outliner is open.
        doc.enter(assembly);
        (assembly, [painted, bare])
    };
    let _ = legs;
    harness.run();
    assert!(harness.query_by_label_contains("Front leg").is_some() && harness.query_by_label_contains("Back leg").is_some(), "nested parts are listed");
    assert_eq!(harness.get_all_by_label(egui_phosphor::regular::WARNING).count(), 1, "only the unpainted leg needs a material");
    harness.state_mut().document_mut().exit();
    harness.run();
    snapshot(&mut harness, "outliner_tree");
    // From the top level, clicking a leg inside the base opens the base and selects the leg.
    harness.get_by_label_contains("Back leg").click();
    harness.run();
    let doc = harness.state().document();
    assert_eq!(doc.path(), &[assembly]);
    assert_eq!(doc.selection().len(), 1);
    let picked = doc.selection().iter().next().unwrap();
    let woodsketch_doc::Entity::Instance(picked) = picked else { panic!("a part") };
    assert_eq!(doc.instance_name(picked), Some("Back leg"));
}

#[test]
fn edge_profile_panel_rounds_over_a_tabletop_and_chamfers_a_leg() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    let (top, leg) = {
        let doc = harness.state_mut().document_mut();
        let cherry = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        let top = doc
            .add_board(
                &Board { origin: DVec3::new(0.0, 0.0, 28.0), length_dir: DVec3::X, width_dir: DVec3::Y, length: 24.0, width: 16.0, thickness: 0.75 },
                Some(cherry),
            )
            .unwrap();
        let leg = doc
            .add_board(
                &Board { origin: DVec3::new(30.0, 0.0, 0.0), length_dir: DVec3::Z, width_dir: DVec3::X, length: 28.0, width: 1.5, thickness: 1.5 },
                Some(cherry),
            )
            .unwrap();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(top)]);
        (top, leg)
    };
    harness.run();
    assert!(harness.query_by_label("Edge Profile").is_some());
    assert!(
        harness.query(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Around the top")).is_some(),
        "a tabletop starts with its top edges"
    );
    harness.get_by_label("Rout the roundover").click();
    harness.run();
    assert_eq!(harness.state().document().profiles_of(top).len(), 1);
    assert!(harness.query_by_label_contains("Roundover, 4 edges").is_some(), "listed in Entity Info");

    let doc = harness.state_mut().document_mut();
    doc.selection_mut().clear();
    doc.selection_mut().extend([woodsketch_doc::Entity::Instance(leg)]);
    harness.run();
    assert!(
        harness.query(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Around the top")).is_none(),
        "a leg starts along its length"
    );
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Roundover")).click();
    harness.run();
    harness.get_by_label("Chamfer").click();
    harness.run();
    harness.get_by_label("Rout the chamfer").click();
    harness.run();
    let doc = harness.state().document();
    assert_eq!(doc.profiles_of(leg)[0].describe(), "1/4\" Chamfer, 4 edges", "a standing leg starts with its four long corners");
    harness.state_mut().document_mut().selection_mut().clear();
    type_text(&mut harness, "Z");
    snapshot(&mut harness, "edge_profiles");
}

#[test]
fn build_sheets_for_a_small_table() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let cherry = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        let mut add = |name: &str, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [length, width, thickness]: [f64; 3]| {
            let id = doc.add_board(&Board { origin, length_dir, width_dir, length, width, thickness }, Some(cherry)).unwrap();
            doc.rename_instance(id, name);
            id
        };
        // A leg and an apron rail butting it, and a top.
        let leg = add("Leg", DVec3::ZERO, DVec3::Z, DVec3::X, [28.0, 1.75, 1.75]);
        let apron = add("Apron", DVec3::new(1.75, 0.25, 27.0), DVec3::X, -DVec3::Z, [18.0, 4.0, 0.75]);
        let top = add("Top", DVec3::new(-1.0, -1.0, 28.0), DVec3::X, DVec3::Y, [24.0, 16.0, 0.75]);
        doc.profile_edges(leg, woodsketch_doc::profile::Profile::Chamfer, 0.125, woodsketch_doc::profile::Edges::Along { axis: 0, corners: [true; 4] })
            .unwrap();
        doc.profile_edges(
            top,
            woodsketch_doc::profile::Profile::Roundover,
            0.25,
            woodsketch_doc::profile::Edges::AroundFace { axis: 2, positive: true, sides: [true; 4] },
        )
        .unwrap();
        let fit = doc.joint_fit(apron, leg).unwrap();
        doc.mortise_and_tenon(apron, leg, fit.tenon).unwrap();
    }
    harness.run();
    let html = harness.state_mut().build_sheets_html();
    assert_eq!(html.matches("<section class=\"sheet\">").count(), 3);
    assert!(html.contains("Cut the mortise for Apron") && html.contains("Cut the tenon that goes into Leg"));
    assert!(html.contains("Rout the edges: 1/4\" Roundover, 4 edges."));
    if let Ok(dir) = std::env::var("WOODSKETCH_SNAPSHOT_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("build_sheets.html"), &html).unwrap();
    }
    // The Cut List window offers it.
    harness.get_by_label(egui_phosphor::regular::TABLE).click();
    harness.run();
    assert!(harness.query_by_label_contains("Print build sheets").is_some());
}

#[test]
fn wood_movement_tab_warns_about_a_top_fixed_to_its_aprons() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let cherry = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        let mut add = |name: &str, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [length, width, thickness]: [f64; 3]| {
            let id = doc.add_board(&Board { origin, length_dir, width_dir, length, width, thickness }, Some(cherry)).unwrap();
            doc.rename_instance(id, name);
        };
        // A 30" x 18" top (grain along X) resting on two side aprons running front to back (Y).
        add("Top", DVec3::new(0.0, 0.0, 28.0), DVec3::X, DVec3::Y, [30.0, 18.0, 0.75]);
        add("Left apron", DVec3::new(1.0, 1.0, 28.0), DVec3::Y, -DVec3::Z, [16.0, 4.0, 0.75]);
        add("Right apron", DVec3::new(28.25, 1.0, 28.0), DVec3::Y, -DVec3::Z, [16.0, 4.0, 0.75]);
    }
    harness.run();
    harness.get_by_label(egui_phosphor::regular::TABLE).click();
    harness.run();
    harness.get_by_label("Wood movement").click();
    harness.run();
    assert_eq!(harness.query_all_by_label_contains("Top moves about").count(), 1, "one warning for both side aprons, held the same way");
    assert!(harness.query_by_label_contains("where it meets Left apron and Right apron, which run the other way").is_some());
    snapshot(&mut harness, "wood_movement");
}

/// A count is a number of pieces, not a length, and the whole Joinery panel has to agree: in
/// millimeters a `2` in Count was read as two millimeters, rounded to no dowels at all, and the
/// joint was refused in faint grey text that read as nothing happening (#43).
#[test]
fn a_joint_count_is_a_number_of_pieces_whatever_the_drawing_is_measured_in() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    let (side, shelf) = {
        let doc = harness.state_mut().document_mut();
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        let side = doc
            .add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::Z, width_dir: DVec3::Y, length: 30.0, width: 11.25, thickness: 0.75 }, Some(oak))
            .unwrap();
        let shelf = doc
            .add_board(
                &Board { origin: DVec3::new(0.0, 0.0, 12.0), length_dir: DVec3::X, width_dir: DVec3::Y, length: 20.0, width: 11.25, thickness: 0.75 },
                Some(oak),
            )
            .unwrap();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(shelf), woodsketch_doc::Entity::Instance(side)]);
        (side, shelf)
    };
    harness.run();
    let _ = shelf;

    // Millimeters, as the report came from.
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label_contains("Units").click();
    harness.run();
    harness.get_by_label("Millimeters").click();
    harness.run();
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Dado, groove or rabbet")).click();
    harness.run();
    harness.get_by_label("Dowels").click();
    harness.run();
    harness.get_by_label("Drill for dowels").click();
    harness.run();

    let doc = harness.state().document();
    assert_eq!(doc.joints_of(side).len(), 1, "the dowels are drilled, as they are in inches");
    assert_eq!(doc.joints_of(side)[0].0.kind, woodsketch_doc::joinery::JointKind::Dowels);
    assert!(harness.query_by_label("Already joined:").is_some(), "so Change and Remove are there to find");
}

#[test]
fn joinery_panel_cuts_biscuits_and_the_cut_list_counts_them() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        let side = doc
            .add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::Z, width_dir: DVec3::Y, length: 30.0, width: 11.25, thickness: 0.75 }, Some(oak))
            .unwrap();
        let shelf = doc
            .add_board(
                &Board { origin: DVec3::new(0.0, 0.0, 12.0), length_dir: DVec3::X, width_dir: DVec3::Y, length: 20.0, width: 11.25, thickness: 0.75 },
                Some(oak),
            )
            .unwrap();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(shelf), woodsketch_doc::Entity::Instance(side)]);
    }
    harness.run();
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Dado, groove or rabbet")).click();
    harness.run();
    harness.get_by_label("Biscuits").click();
    harness.run();
    assert!(harness.query(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("#20")).is_some(), "#20 for a 3/4\" shelf");
    harness.get_by_label("Cut biscuit slots").click();
    harness.run();
    assert!(harness.query_by_label("Already joined:").is_some());
    harness.state_mut().document_mut().selection_mut().clear();
    harness.run();
    harness.get_by_label(egui_phosphor::regular::TABLE).click();
    harness.run();
    assert!(harness.query_by_label_contains("Hardware").is_some());
    assert!(harness.query_by_label("#20 biscuit").is_some());
    snapshot(&mut harness, "hardware_list");
}

#[test]
fn joinery_panel_dovetails_a_drawer_corner_and_changes_and_removes_it() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    let (front, side) = {
        let doc = harness.state_mut().document_mut();
        let maple = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Hard Maple").unwrap());
        // A drawer front and a side butting its back at its left end.
        let front = doc
            .add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Z, length: 16.0, width: 6.0, thickness: 0.75 }, Some(maple))
            .unwrap();
        let side = doc
            .add_board(
                &Board { origin: DVec3::new(0.0, -0.75, 6.0), length_dir: -DVec3::Y, width_dir: -DVec3::Z, length: 14.0, width: 6.0, thickness: 0.5 },
                Some(maple),
            )
            .unwrap();
        doc.rename_instance(front, "Front");
        doc.rename_instance(side, "Side");
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(side), woodsketch_doc::Entity::Instance(front)]);
        (front, side)
    };
    harness.run();
    type_text(&mut harness, "Z");
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Dado, groove or rabbet")).click();
    harness.run();
    harness.get_by_label("Dovetails").click();
    harness.run();
    harness.get_by_label("Half-blind").click();
    harness.run();
    harness.get_by_label("Cut the dovetails").click();
    harness.run();
    assert!(harness.query_by_label_contains("Dovetails, 4 tails, half-blind").is_some(), "listed as joined");
    assert_eq!(harness.state().document().part_size(side).unwrap()[0], 14.5);
    snapshot(&mut harness, "dovetails");

    // Change: it comes out, and the picker is back on dovetails.
    harness.get_by_label("Change").click();
    harness.run();
    assert!(harness.state().document().scene().joints.is_empty());
    assert_eq!(harness.state().document().part_size(side).unwrap()[0], 14.0, "the tails are gone");
    harness.get_by_label("Through").click();
    harness.run();
    harness.get_by_label("Cut the dovetails").click();
    harness.run();
    assert!(harness.query_by_label_contains("4 tails, through").is_some());

    // Remove, from Entity Info with just the front selected.
    let doc = harness.state_mut().document_mut();
    doc.selection_mut().clear();
    doc.selection_mut().extend([woodsketch_doc::Entity::Instance(front)]);
    harness.run();
    harness.get_by_label("Remove").click();
    harness.run();
    assert!(harness.state().document().scene().joints.is_empty());
    assert_eq!(harness.state().document().part_size(side).unwrap()[0], 14.0);
}

#[test]
fn templates_panel_adds_a_drawer_and_changes_its_size() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    harness.get_by_label("Templates").click();
    harness.run();
    harness.get_by_label("Drawer").click();
    harness.run();
    snapshot(&mut harness, "templates_drawer");
    harness.get_by_label("Add the drawer").click();
    harness.run();
    let doc = harness.state().document();
    let (group, _) = doc.container().instances().next().expect("a drawer");
    assert_eq!(doc.instance_name(group), Some("Drawer"));
    assert!(doc.selection().contains(woodsketch_doc::Entity::Instance(group)), "the new drawer is selected");
    // Selected, its sizes show in their own panel: make it 6" tall.
    assert!(harness.query_by_label("Drawer Sizes").is_some());
    let height = harness
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .find(|n| n.value().as_deref() == Some("5\""))
        .expect("the drawer's height (its own panel comes first)");
    height.click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    type_text(&mut harness, "6");
    harness.get_by_label("Change size").click();
    harness.run();
    let (lo, hi) = harness.state().document().bounds().unwrap();
    assert!((hi.z - lo.z - 6.0).abs() < 1e-9, "6\" tall now: {}", hi.z - lo.z);
}

#[test]
fn joinery_panel_takes_the_mortise_depths_a_machine_can_be_set_to() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        let side = doc
            .add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::Z, width_dir: DVec3::Y, length: 30.0, width: 11.25, thickness: 0.75 }, Some(oak))
            .unwrap();
        let shelf = doc
            .add_board(
                &Board { origin: DVec3::new(0.0, 0.0, 12.0), length_dir: DVec3::X, width_dir: DVec3::Y, length: 20.0, width: 11.25, thickness: 0.75 },
                Some(oak),
            )
            .unwrap();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(shelf), woodsketch_doc::Entity::Instance(side)]);
    }
    harness.run();
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Dado, groove or rabbet")).click();
    harness.run();
    harness.get_by_label("Loose tenons (Domino style)").click();
    harness.run();
    // Two boxes for the depths, empty, meaning the ones it would work out (12 and 28 mm here;
    // the hint says so, but a hint is a tooltip and not a label a test can read).
    assert!(harness.query_by_label("Face depth").is_some() && harness.query_by_label("End depth").is_some());
    // 15 and 25 are stops on the same machine: type them into the two empty boxes. Clicking
    // the label beside one wouldn't focus it, so they are found by being the empty ones.
    let fill = |harness: &mut Harness<'_, WoodSketchApp>, text: &str| {
        harness
            .get_all_by_role(egui::accesskit::Role::TextInput)
            .find(|n| n.value().as_deref().unwrap_or_default().is_empty())
            .expect("a depth box still to fill")
            .click();
        harness.run();
        type_text(harness, text);
        harness.run();
    };
    fill(&mut harness, "15mm");
    fill(&mut harness, "25mm");
    harness.get_by_label("Cut loose tenon mortises").click();
    harness.run();
    let joint = harness.state().document().scene().joints[0].clone();
    assert!(joint.detail.contains("15mm deep in the face") && joint.detail.contains("25mm in the end"), "{}", joint.detail);
    // Kept on the joint, so Change comes back to them rather than to what it would have picked.
    assert!(harness.query_by_label_contains("15mm deep in the face").is_some(), "the panel says so too");
}

#[test]
fn a_group_drawn_by_hand_is_given_numbers_and_resized_by_them() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    // Two boards, grouped, as anyone would draw them: no recipe anywhere (#9, stage 4).
    let group = {
        let doc = harness.state_mut().document_mut();
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        for y in [0.0, 4.0] {
            let board = doc
                .add_board(
                    &Board { origin: DVec3::new(0.0, y, 0.0), length_dir: DVec3::X, width_dir: DVec3::Y, length: 24.0, width: 3.5, thickness: 0.75 },
                    Some(oak),
                )
                .unwrap();
            doc.selection_mut().extend([woodsketch_doc::Entity::Instance(board)]);
        }
        let group = doc.group_selection(woodsketch_doc::DefinitionKind::Group).unwrap();
        doc.rename_instance(group, "Frame");
        doc.selection_mut().clear();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(group)]);
        group
    };
    harness.run();
    // Entity Info offers to read it back; the Sizes panel has nothing to say until it has.
    assert!(harness.query_by_label("Close Frame Sizes").is_none(), "no numbers yet");
    harness.get_by_label("Give it sizes you can change").click();
    harness.run();
    assert!(harness.state().document().parametric_of(group).is_some(), "it has a recipe now");
    assert!(harness.query_by_label("Close Frame Sizes").is_some(), "and its own panel");
    // Name a number and set both boards' length to it, then build.
    harness.get_by_label("What it's made of").click();
    harness.run();
    // The first box holding what is wanted, since both boards have the same sizes.
    fn into_box(harness: &mut Harness<'_, WoodSketchApp>, holding: &str, text: &str) {
        harness
            .get_all_by_role(egui::accesskit::Role::TextInput)
            .find(|node| node.value().as_deref() == Some(holding))
            .unwrap_or_else(|| panic!("a box holding {holding:?}"))
            .click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        type_text(harness, text);
        harness.run();
    }
    // Both boards' Along boxes, which hold 24", become the name of a number.
    into_box(&mut harness, "24\"", "length");
    into_box(&mut harness, "24\"", "length");
    // Then the number itself: the two empty boxes are its name and its value.
    into_box(&mut harness, "", "length");
    into_box(&mut harness, "", "36");
    harness.get_by_label("Add").click();
    harness.run();
    harness.get_by_label("Change size").click();
    harness.run();
    let (lo, hi) = harness.state().document().bounds().expect("geometry");
    assert!((hi.x - lo.x - 36.0).abs() < 1e-6, "both boards are 36\" now: {}", hi.x - lo.x);
}

#[test]
fn the_sizes_panel_changes_a_components_own_numbers() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    // A door built from a recipe: its width is a number of its own, and the panel is where it is
    // changed (#9).
    let recipe = woodsketch_doc::recipe::parse(
        r#"{
        "name": "Door",
        "parameters": [
            { "name": "width", "value": 16, "label": "Door width" },
            { "name": "stile", "value": 2.25 },
            { "name": "opening", "value": "width - 2*stile" }
        ],
        "materials": [{ "id": "oak", "library": "White Oak" }],
        "parts": [
            { "name": "Left stile", "called": "Stile", "material": "oak", "size": [24, "stile", 0.75], "at": [0, 0, 0], "length": "z", "width": "x" },
            { "name": "Right stile", "called": "Stile", "material": "oak", "size": [24, "stile", 0.75], "at": ["width - stile", 0, 0], "length": "z", "width": "x" },
            { "name": "Panel", "material": "oak", "size": [24, "opening", 0.25], "at": ["stile", 0.25, 0], "length": "z", "width": "x" }
        ],
        "groups": [{ "name": "Door", "parts": ["Left stile", "Right stile", "Panel"] }]
    }"#,
    )
    .expect("the recipe reads");
    let group = {
        let doc = harness.state_mut().document_mut();
        let group = doc.add_parametric(&recipe).unwrap_or_else(|e| panic!("{e}"));
        doc.selection_mut().clear();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(group)]);
        group
    };
    harness.run();
    // The panel names itself after the component, shows the label a parameter was given, and
    // leaves the one that is worked out alone.
    assert!(harness.query_by_label("Close Door Sizes").is_some(), "the panel is in the tray, titled after the component");
    assert!(harness.query_by_label("Door width").is_some(), "the label, not the name");
    assert!(harness.query_by_label("stile").is_some());
    assert!(harness.query_by_label_contains("width - 2*stile").is_some(), "worked out, not typed");
    let was = {
        let (lo, hi) = harness.state().document().bounds().expect("geometry");
        hi.x - lo.x
    };
    assert!((was - 16.0).abs() < 1e-9, "16\" to start: {was}");
    // Type 30 into the width and build it again.
    harness.get_all_by_role(egui::accesskit::Role::TextInput).find(|n| n.value().as_deref() == Some("16\"")).expect("the width box").click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    type_text(&mut harness, "30");
    harness.get_by_label("Change size").click();
    harness.run();
    let (lo, hi) = harness.state().document().bounds().expect("geometry");
    assert!((hi.x - lo.x - 30.0).abs() < 1e-9, "30\" wide now: {}", hi.x - lo.x);
    // The panel is about whatever is selected, and the component kept its recipe to do it again.
    let doc = harness.state().document();
    let (now, _) = doc.container().instances().next().expect("the component");
    assert!(doc.parametric_of(now).is_some(), "it still remembers");
    assert_eq!(doc.instance_name(now), Some("Door"));
    assert_ne!(now, group, "built again, so it is a new placement");
}

#[test]
fn templates_panel_adds_a_door_on_its_own() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    harness.get_by_label("Templates").click();
    harness.run();
    harness.get_by_label("Door").click();
    harness.run();
    snapshot(&mut harness, "templates_door");
    harness.get_by_label("Add the door").click();
    harness.run();
    let doc = harness.state().document();
    let (group, _) = doc.container().instances().next().expect("a door");
    assert_eq!(doc.instance_name(group), Some("Door"));
    let (lo, hi) = doc.bounds().unwrap();
    assert!((hi.x - lo.x - 16.0).abs() < 1e-9 && (hi.z - lo.z - 24.0).abs() < 1e-9, "16\" x 24\": {lo} {hi}");
    // Four stub tenons holding the rails, and the panel grooved into all four frame pieces.
    assert_eq!(doc.scene().joints.len(), 8);
    assert!(harness.query_by_label("Door Sizes").is_some(), "its sizes show in their own panel");
}

/// The Axes tool through the real app: three clicks on a board built at an angle, and the
/// drawing's red, green and blue follow it -- which is what makes a typed `x,y,z` run along the
/// part rather than along the world. Then Tools > Reset Axes puts them back.
#[test]
fn the_axes_tool_turns_the_drawing_to_suit_an_angled_part() {
    use egui_kittest::kittest::Queryable;
    use glam::{DAffine3, DVec3};

    let mut harness = app();
    let turn = DAffine3::from_rotation_z(30f64.to_radians());
    {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 6.0, DVec3::Z)).unwrap();
        let board = doc.push_pull(face, 1.5, true).unwrap().unwrap();
        doc.transform_entities(&[woodsketch_doc::Entity::Instance(board)], &[turn], false).unwrap();
    }
    harness.run();
    harness.get_by_label("Tools").click();
    harness.run();
    // "Axes " with the space: a menu item carries its shortcut column, and this tool has no
    // key. The exact label is what tells it apart from Reset Axes below it.
    harness.get_by_label("Axes ").click();
    harness.run();
    assert_eq!(harness.state().tools().active(), woodsketch_tools::ToolId::Axes);

    // The near corner of the top face, then along the board, then across it.
    for corner in [DVec3::new(0.0, 0.0, 1.5), DVec3::new(24.0, 0.0, 1.5), DVec3::new(0.0, 6.0, 1.5)] {
        let at = harness.state().to_window(turn.transform_point3(corner)).expect("the corner is on screen");
        click(&mut harness, at);
        harness.run();
    }
    let axes = harness.state().document().axes();
    assert!(!axes.is_world(), "the axes moved: {axes:?}");
    assert!((axes.red - turn.transform_vector3(DVec3::X)).length() < 1e-6, "red runs along the board: {}", axes.red);
    assert!((axes.green - turn.transform_vector3(DVec3::Y)).length() < 1e-6, "green across it: {}", axes.green);
    // Which is the whole point: the app says so for the whole frame, so every inference, arrow
    // lock and typed `x,y,z` from here on is read against the part rather than the world.
    assert_eq!(woodsketch_doc::axes::current(), axes, "the app is reading directions against them");

    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("Reset Axes").click();
    harness.run();
    assert!(harness.state().document().axes().is_world(), "back to the world's own");
}

/// Tools > 3D Text, through the real window: the words, a height, Place, and a click puts the
/// letters down. SketchUp's dialog ends at Place and the Move tool takes over, which is the
/// part worth holding -- a name that lands a foot from where it was wanted is no use.
#[test]
fn three_d_text_builds_letters_and_carries_them_to_where_you_click() {
    use egui_kittest::kittest::Queryable;

    let mut harness = app();
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("3D Text").click();
    harness.run();

    // The window opens with a height already in it; the words are ours. The box has to be
    // focused first -- an unfocused letter is a tool shortcut, not typing -- and the words box
    // is the empty one, since clicking the label beside it would focus nothing.
    harness.get_all_by_role(egui::accesskit::Role::TextInput).find(|n| n.value().as_deref().unwrap_or_default().is_empty()).expect("the words box").click();
    harness.run();
    type_text(&mut harness, "Oak");
    harness.run();
    harness.get_by_label_contains("Place").click();
    harness.run();
    assert_eq!(harness.state().tools().active(), woodsketch_tools::ToolId::Move, "the letters are carried with Move");
    let doc = harness.state().document();
    let (group, _) = doc.container().instances().next().expect("the letters");
    assert_eq!(doc.instance_name(group), Some("Oak"), "named after what it says");
    let (lo, hi) = doc.bounds().expect("some geometry");
    // An inch is the capital's height, which the k's ascender stands a little above.
    assert!(hi.y - lo.y > 0.9 && hi.y - lo.y < 1.2, "about an inch tall, as the window said: {lo} {hi}");
    assert!((hi.z - lo.z - 0.25).abs() < 1e-9 && lo.z.abs() < 1e-9, "a quarter thick, standing up: {lo} {hi}");

    // It follows the cursor until a click puts it down, away from the origin.
    for x in [320.0, 340.0, 360.0] {
        harness.hover_at(egui::pos2(x, 560.0));
        harness.run();
    }
    click(&mut harness, egui::pos2(360.0, 560.0));
    harness.run();
    let doc = harness.state().document();
    assert!(doc.container().instance(group).unwrap().transform.translation.length() > 1.0, "put down where it was clicked");
    // Building it and putting it down is one step back.
    harness.state_mut().document_mut().undo();
    assert_eq!(harness.state().document().container().instances().count(), 0, "the letters came back out");
}

#[test]
fn copy_and_paste_carries_a_board_to_where_you_click() {
    let mut harness = app();
    let board = {
        let doc = harness.state_mut().document_mut();
        let board = add_board(doc, glam::DVec3::ZERO, 24.0, 3.5, 1.5);
        doc.selection_mut().extend([board]);
        board
    };
    harness.event(Event::Copy);
    harness.run();
    harness.event(Event::Paste("WoodSketch".into()));
    harness.run();
    assert_eq!(harness.state().tools().active(), woodsketch_tools::ToolId::Move, "the paste is carried with Move");
    assert_eq!(harness.state().document().container().instances().count(), 2);
    // It follows the cursor; a click puts it down, away from the original.
    for x in [300.0, 320.0, 340.0] {
        harness.hover_at(egui::pos2(x, 600.0));
        harness.run();
    }
    click(&mut harness, egui::pos2(340.0, 600.0));
    let doc = harness.state().document();
    let copy = doc.selection().iter().next().expect("the pasted board is selected");
    assert_ne!(copy, board);
    let woodsketch_doc::Entity::Instance(copy) = copy else { panic!("a group") };
    assert!(doc.container().instance(copy).unwrap().transform.translation.length() > 1.0, "moved off the original");
    // Paste and put down: one undo step.
    harness.state_mut().document_mut().undo();
    assert_eq!(harness.state().document().container().instances().count(), 1);
}

/// Paste in Place is how a part is moved into a group without shifting it, which is what someone
/// coming from SketchUp asks for first (#40), and `Ctrl+Shift+V` is the only way to it from the
/// keyboard. Nothing checked that keystroke: it arrives as the same `Event::Paste` as `Ctrl+V`
/// and is told apart only by the Shift being held, so the menu could have gone on advertising a
/// shortcut that had quietly stopped reaching anything.
#[test]
fn ctrl_shift_v_pastes_in_place_rather_than_carrying_it() {
    let mut harness = app();
    let at = glam::DVec3::new(12.0, 7.0, 0.0);
    {
        let doc = harness.state_mut().document_mut();
        let board = add_board(doc, at, 24.0, 3.5, 1.5);
        doc.selection_mut().extend([board]);
    }
    harness.event(Event::Cut);
    harness.run();
    assert_eq!(harness.state().document().container().instances().count(), 0, "the cut took it out of the drawing");

    // `egui-winit` reports Ctrl+V as a paste whether or not Shift is down (`is_paste_command` is
    // the command key and V, and nothing else), so what tells the two apart here is the modifier
    // state the handler reads -- which is why this goes in as a modifier change and a paste.
    harness.event(Event::ModifiersChanged(Modifiers::COMMAND | Modifiers::SHIFT));
    harness.event(Event::Paste("WoodSketch".into()));
    harness.run();
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();

    assert_ne!(harness.state().tools().active(), woodsketch_tools::ToolId::Move, "put down where it was, not handed to the cursor");
    let doc = harness.state().document();
    assert_eq!(doc.container().instances().count(), 1, "the board came back");
    let (_, back) = doc.container().instances().next().expect("the board");
    assert!((back.transform.translation - at).length() < 1e-9, "back exactly where it was cut from, not at the origin: {:?}", back.transform.translation);
}

#[test]
fn escape_takes_a_carried_paste_back_out_and_duplicate_places_beside() {
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let board = add_board(doc, glam::DVec3::ZERO, 24.0, 3.5, 1.5);
        doc.selection_mut().extend([board]);
    }
    harness.event(Event::Copy);
    harness.run();
    harness.event(Event::Paste("WoodSketch".into()));
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().document().container().instances().count(), 1, "Esc took the paste out");

    let doc = harness.state().document();
    let all: Vec<_> = doc.container().instances().map(|(id, _)| woodsketch_doc::Entity::Instance(id)).collect();
    harness.state_mut().document_mut().selection_mut().extend(all);
    harness.key_press_modifiers(Modifiers::COMMAND, egui::Key::D);
    harness.run();
    let doc = harness.state().document();
    assert_eq!(doc.container().instances().count(), 2);
    let (lo, hi) = doc.bounds().unwrap();
    assert!((hi.x - lo.x - 9.0).abs() < 1e-9, "3.5\" wide, 2\" apart: {}", hi.x - lo.x);
}

/// A real SketchUp model, when one is given: `WOODSKETCH_SKP=path` (with
/// `WOODSKETCH_SNAPSHOT_DIR` to see it).
#[test]
fn opens_a_sketchup_model() {
    let Ok(path) = std::env::var("WOODSKETCH_SKP") else { return };
    let mut harness = app();
    let t = std::time::Instant::now();
    harness.state_mut().open_path(std::path::Path::new(&path)).unwrap();
    println!("open {:?}", t.elapsed());
    for i in 0..3 {
        let t = std::time::Instant::now();
        harness.run();
        println!("frame {i} {:?}", t.elapsed());
    }
    // An edit (a line drawn), then the frame that redraws the drawing.
    harness.state_mut().document_mut().edit(|m| m.add_line(glam::DVec3::new(0.0, -50.0, 0.0), glam::DVec3::new(10.0, -50.0, 0.0)));
    let t = std::time::Instant::now();
    harness.run();
    println!("frame after an edit {:?}", t.elapsed());
    snapshot(&mut harness, "sketchup_model");
    let doc = harness.state().document();
    assert!(doc.container().instances().count() > 0);
    let list = woodsketch_doc::cutlist::cut_list(doc.scene());
    for m in &list.materials {
        println!("== {} ({:?}): {} parts", m.name, m.kind, m.parts.iter().map(|p| p.count).sum::<usize>());
        for p in &m.parts {
            println!("{} {:?} x{} {:.3} x {:.3} x {:.3}", p.label, p.names, p.count, p.length, p.width, p.thickness);
        }
    }
}

#[test]
fn whats_new_shows_the_recent_versions_however_it_was_opened() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    // Updated from one version back, which is the usual case: releases come every few days.
    let all = woodsketch_ui_egui::updates::releases(woodsketch_ui_egui::updates::CHANGES);
    let shown = woodsketch_ui_egui::updates::recent(&all);
    harness.state_mut().came_from_version(&all[1].version);
    harness.run();
    // The status bar says so, and offers the notes.
    assert!(harness.query_by_label_contains("Updated to").is_some());

    harness.get_by_label("What's new").click();
    harness.run();
    assert!(harness.query_by_label_contains("What's New in WoodSketch").is_some());
    // The recent versions, not just the one this update brought: with a release every few days
    // that was a window holding a single note, which said less than the list around it.
    assert!(shown.len() > 1, "there are several recent versions to show");
    assert!(harness.query_by_label_contains("The most recent updates").is_some());
    for release in shown {
        assert!(harness.query_by_label(&release.version).is_some(), "{} is listed", release.version);
    }
    if let Some(older) = all.get(shown.len()) {
        assert!(harness.query_by_label(&older.version).is_none(), "{} is past the recent few", older.version);
    }
    assert!(harness.query_by_label_contains("(this one)").is_some(), "the version you are running is marked");
    // Each note opens with its lead, which is what makes the window skimmable: the `**` around
    // it in the file is markup, so seeing it on screen would mean it never became a lead.
    let note = woodsketch_ui_egui::updates::notes_items(&all[0].notes).remove(0);
    let lead = note.lead.expect("the newest note leads with what it is");
    assert!(harness.query_by_label_contains(&lead).is_some(), "the lead is on screen: {lead}");
    assert!(harness.query_by_label_contains("**").is_none(), "and its asterisks are not");
    snapshot(&mut harness, "whats_new");

    harness.get_by_label("Done").click();
    harness.run();
    harness.run();
    assert!(harness.query_by_label_contains("What's New in WoodSketch").is_none());
    assert!(harness.query_by_label_contains("Updated to").is_none(), "read, so the status bar stops saying it");

    // Help > What's New still opens it, with the recent few, when nothing is new.
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label_contains("What's New").click();
    harness.run();
    assert!(harness.query_by_label_contains("The most recent updates").is_some());
}

#[test]
fn the_status_bar_shows_an_update_downloading_then_ready() {
    use egui_kittest::kittest::Queryable;
    use std::sync::{Arc, Mutex};
    use woodsketch_ui_egui::updates::{UpdateState, Updater};
    let mut harness = app();
    let state = Arc::new(Mutex::new(UpdateState::Downloading("9.9.9".into())));
    let reopens = Arc::new(Mutex::new(None));
    let restart = {
        let reopens = reopens.clone();
        move |open: Option<&std::path::Path>| *reopens.lock().unwrap() = Some(open.map(std::path::Path::to_path_buf))
    };
    harness.state_mut().set_updater(Updater { state: state.clone(), check: Box::new(|| {}), restart: Box::new(restart) });
    // A saved drawing is open.
    let dir = std::env::temp_dir().join(format!("woodsketch-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bench.woodsketch");
    add_board(harness.state_mut().document_mut(), glam::DVec3::ZERO, 24.0, 3.5, 1.5);
    harness.state_mut().save_to(&path).unwrap();
    // The spinner keeps repainting, so step a few frames rather than run until still.
    harness.run_steps(3);
    assert!(harness.query_by_label("Downloading WoodSketch 9.9.9...").is_some());
    *state.lock().unwrap() = UpdateState::Ready("9.9.9".into());
    harness.run();
    snapshot(&mut harness, "update_ready");
    // Restarting hands the new version the drawing to open again.
    harness.get_by_label_contains("Restart to update to 9.9.9").click();
    harness.run();
    assert_eq!(*reopens.lock().unwrap(), Some(Some(path.clone())), "the open drawing reopens after the update");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_start_page_offers_the_restart_too() {
    // The offer lives in the status bar, and the Start page stands in front of the status bar.
    // Left on the Start page -- which is where the app opens -- an update could download and
    // finish, and nothing would ever say so until you happened to open a drawing.
    use egui_kittest::kittest::Queryable;
    use std::sync::{Arc, Mutex};
    use woodsketch_ui_egui::updates::{UpdateState, Updater};
    let mut harness = app();
    let state = Arc::new(Mutex::new(UpdateState::Downloading("9.9.9".into())));
    let reopens = Arc::new(Mutex::new(None));
    let restart = {
        let reopens = reopens.clone();
        move |open: Option<&std::path::Path>| *reopens.lock().unwrap() = Some(open.map(std::path::Path::to_path_buf))
    };
    harness.state_mut().set_updater(Updater { state: state.clone(), check: Box::new(|| {}), restart: Box::new(restart) });
    harness.state_mut().show_start_page();
    // The spinner keeps repainting, so step a few frames rather than run until still.
    harness.run_steps(3);
    harness.get_by_label("Start");
    assert!(harness.query_by_label("Downloading WoodSketch 9.9.9...").is_some(), "the Start page says an update is on its way");

    *state.lock().unwrap() = UpdateState::Ready("9.9.9".into());
    harness.run();
    snapshot(&mut harness, "start_page_update_ready");
    harness.get_by_label_contains("Restart to update to 9.9.9").click();
    harness.run();
    assert_eq!(*reopens.lock().unwrap(), Some(None), "restarts with no drawing to reopen");
}

#[test]
fn the_start_pages_menus_are_the_ones_that_work_there() {
    // Every menu but File and Help acts on the drawing under the page, which nobody can see;
    // and the windows Help opens were drawn after the Start page's early return, so they were
    // never drawn at all. Clicking About did nothing, on the one page every run starts on.
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    harness.state_mut().show_start_page();
    harness.run();

    harness.get_by_label("File");
    harness.get_by_label("Help");
    for gone in ["Edit", "Camera", "Draw", "Tools", "Window"] {
        assert!(harness.query_by_label(gone).is_none(), "{gone} acts on a drawing you can't see from here");
    }

    // The whole bar comes back on leaving the page.
    harness.get_by_label_contains("Back to").click();
    harness.run();
    for back in ["Edit", "Camera", "Draw", "Tools", "Window"] {
        harness.get_by_label(back);
    }

    // Back on the page a second time -- leave it and return, which is what anyone does -- the
    // trimming has to hold rather than being a first-frame effect.
    harness.state_mut().show_start_page();
    harness.run();
    for gone in ["Edit", "Camera", "Draw", "Tools", "Window"] {
        assert!(harness.query_by_label(gone).is_none(), "{gone} came back on returning to the page");
    }

    // Help > About actually opens, rather than setting a flag nothing reads.
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label_contains("About WoodSketch").click();
    harness.run();
    assert!(harness.query_by_label_contains("A lightweight 3D modeler").is_some(), "the About window opens over the Start page");
}

#[test]
fn a_start_page_pick_that_opens_nothing_leaves_the_page_up() {
    // Open and Import put a file dialog up, and the page used to close on the click rather than
    // on a drawing arriving -- so cancelling the dialog dropped you onto the empty drawing
    // behind it, which reads as "it made me a new document".
    //
    // The native dialog can't be driven from a test. A recent drawing whose file has since gone
    // takes the same path and is the part that matters: an action is picked, nothing opens, and
    // the page has to still be there.
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    let dir = std::env::temp_dir().join(format!("woodsketch-gone-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Vanished.woodsketch");
    add_board(harness.state_mut().document_mut(), glam::DVec3::ZERO, 24.0, 3.5, 1.5);
    harness.run();
    harness.state_mut().save_to(&path).expect("save the drawing");
    harness.run();
    // Gone from under it, the way a drawing on a drive that isn't plugged in would be.
    std::fs::remove_file(&path).unwrap();

    harness.state_mut().show_start_page();
    harness.run();
    // "Vanished" also names the "Back to" button, so pick the card: it reads "<name>. <folder>".
    harness.get_all_by_label_contains("Vanished").last().expect("the recent card").click();
    harness.run();
    harness.run();
    harness.get_by_label("Start");
    assert!(harness.state().start_page_open(), "nothing opened, so the page stays");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_update_offer_doesnt_bring_the_other_menus_back() {
    // The banner and the trimmed menu bar are separate changes that land on the same page, so
    // check them together in the state someone actually meets: a drawing open, the Start page
    // over it, and an update waiting to be installed.
    use egui_kittest::kittest::Queryable;
    use std::sync::{Arc, Mutex};
    use woodsketch_ui_egui::updates::{UpdateState, Updater};
    let mut harness = app();
    add_board(harness.state_mut().document_mut(), glam::DVec3::ZERO, 24.0, 3.5, 1.5);
    let state = Arc::new(Mutex::new(UpdateState::Ready("9.9.9".into())));
    harness.state_mut().set_updater(Updater { state, check: Box::new(|| {}), restart: Box::new(|_| {}) });
    harness.state_mut().show_start_page();
    harness.run();

    harness.get_by_label_contains("Restart to update to 9.9.9");
    harness.get_by_label("File");
    harness.get_by_label("Help");
    for gone in ["Edit", "Camera", "Draw", "Tools", "Window"] {
        assert!(harness.query_by_label(gone).is_none(), "{gone} is back with an update waiting");
    }
}

#[test]
fn tags_go_in_folders_and_a_hidden_folder_hides_them() {
    use egui_kittest::kittest::Queryable;
    use egui_phosphor::regular as ph;
    let mut harness = app();
    let joist = {
        let doc = harness.state_mut().document_mut();
        let board = add_board(doc, glam::DVec3::ZERO, 24.0, 3.5, 1.5);
        let joist = doc.edit_scene(|scene, _| scene.add_tag("Joist"));
        doc.selection_mut().extend([board]);
        doc.tag_selection(Some(joist));
        doc.selection_mut().clear();
        joist
    };
    harness.run();
    // The folder button adds a folder and starts renaming it.
    harness.get_by_label(ph::FOLDER_PLUS).click();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    type_text(&mut harness, "Framing");
    harness.key_press(Key::Enter);
    harness.run();
    let framing = harness.state().document().scene().tags().find(|(_, t)| t.folder).map(|(id, t)| (id, t.name.clone())).expect("a folder");
    assert_eq!(framing.1, "Framing");
    // Right-click the tag: Move to > Framing.
    harness.get_by_label("Joist").click_secondary();
    harness.run();
    // The menu item (the folder row in the panel has the name too).
    harness.get_all_by_label(&format!("{} Framing", ph::FOLDER)).last().expect("the Move to item").click();
    harness.run();
    let scene = harness.state().document().scene();
    assert_eq!(scene.tag(joist).unwrap().parent, Some(framing.0));
    assert_eq!(scene.tag_path(joist), "Framing / Joist");
    snapshot(&mut harness, "tag_folder");
    // Hiding the folder (its eye comes first: folders are listed before tags) hides the board.
    harness.get_all_by_label(ph::EYE).nth(1).expect("the folder's eye, after Untagged's").click();
    harness.run();
    assert_eq!(harness.state().document().view().model().faces().count(), 0);
}

/// Right-click at `at`, leaving the menu it opens on screen.
/// SketchUp's Edit > Invert Selection, through the real menu and through its own Ctrl+Shift+I.
#[test]
fn invert_selection_takes_everything_else_from_the_menu_and_the_keyboard() {
    let mut harness = app();
    let (a, b) = {
        let doc = harness.state_mut().document_mut();
        let a = add_board(doc, glam::DVec3::ZERO, 96.0, 3.5, 1.5);
        let b = add_board(doc, glam::DVec3::X * 20.0, 96.0, 3.5, 1.5);
        doc.selection_mut().extend([a]);
        (a, b)
    };
    harness.run();

    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label_contains("Invert Selection").click();
    harness.run();
    let held: Vec<_> = harness.state().document().selection().iter().collect();
    assert_eq!(held, vec![b], "the other board, and not the one that was selected");
    assert!(harness.state().tools().status().contains("Inverted"), "{}", harness.state().tools().status());

    // And the keystroke SketchUp uses, which takes it back to the first board.
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::I);
    harness.run();
    let held: Vec<_> = harness.state().document().selection().iter().collect();
    assert_eq!(held, vec![a], "inverted back");
}

/// SketchUp's right-click Select submenu, with its own gating: Bounding Edges needs a face
/// selected, Connected Faces needs an edge. Each grows the selection rather than replacing it.
#[test]
fn the_select_submenu_grows_the_selection_from_the_right_click_menu() {
    let mut harness = app();
    let top = {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(glam::DVec3::ZERO, glam::DVec3::X * 20.0, glam::DVec3::Y * 20.0, glam::DVec3::Z)).unwrap();
        doc.push_pull(face, 4.0, false).unwrap();
        let top = doc.model().faces().find(|(_, f)| f.normal.z > 0.9).map(|(id, _)| id).unwrap();
        doc.selection_mut().extend([woodsketch_doc::Entity::Face(top)]);
        top
    };
    harness.run();
    let before = harness.state().document().selection().len();
    assert_eq!(before, 1, "one face to start");

    // Over the sky, so the right-click opens the menu on the selection without re-picking.
    let middle = egui::pos2(360.0, 120.0);
    secondary_click(&mut harness, middle);
    harness.run();
    open_select_submenu(&mut harness, middle);
    harness.get_by_label("Bounding Edges").click();
    harness.run();
    let held = harness.state().document().selection();
    assert_eq!(held.len(), 5, "the face and the four edges round it");
    assert!(held.contains(woodsketch_doc::Entity::Face(top)), "the face is kept, not replaced");

    // With edges in hand, Connected Faces appears and takes the sides.
    secondary_click(&mut harness, middle);
    harness.run();
    open_select_submenu(&mut harness, middle);
    harness.get_by_label("Connected Faces").click();
    harness.run();
    let faces = harness.state().document().selection().iter().filter(|e| matches!(e, woodsketch_doc::Entity::Face(_))).count();
    assert_eq!(faces, 5, "the top and the four sides");

    // All Connected takes the whole box.
    harness.state_mut().document_mut().selection_mut().clear();
    harness.state_mut().document_mut().selection_mut().extend([woodsketch_doc::Entity::Face(top)]);
    harness.run();
    secondary_click(&mut harness, middle);
    harness.run();
    open_select_submenu(&mut harness, middle);
    harness.get_by_label("All Connected").click();
    harness.run();
    let faces = harness.state().document().selection().iter().filter(|e| matches!(e, woodsketch_doc::Entity::Face(_))).count();
    assert_eq!(faces, 6, "every face of the box");
}

/// Open the right-click menu's `Select` submenu. Its label alone can't find it: the toolbar's
/// Select *tool* is called that too, and so is the item above it in the menu, so the submenu is
/// the nearest to where the menu was opened once that item is out of the way.
fn open_select_submenu(harness: &mut Harness<'_, WoodSketchApp>, near: egui::Pos2) {
    // `Select All with Same Tag` sits just above it in the menu and answers the same query, so
    // it is taken out by rect -- there being no way to read a node's label back.
    let longer: Vec<egui::Rect> = harness.query_all_by_label_contains("Select All with Same Tag").map(|n| n.rect()).collect();
    let item = harness
        .get_all_by_label_contains("Select")
        .map(|n| n.rect())
        .filter(|rect| !longer.contains(rect))
        .min_by(|a, b| a.center().distance(near).total_cmp(&b.center().distance(near)))
        .expect("a Select item somewhere");
    harness.get_all_by_label_contains("Select").find(|n| n.rect() == item).expect("still there").click();
    harness.run();
}

fn secondary_click(harness: &mut Harness<'_, WoodSketchApp>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.run_steps(2);
    for pressed in [true, false] {
        harness.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        harness.run_steps(2);
    }
}

/// Press on `from`, move in steps to `to`, release there.
fn drag(harness: &mut Harness<'_, WoodSketchApp>, from: egui::Pos2, to: egui::Pos2) {
    // Fixed steps: a hover tooltip keeps asking to repaint.
    harness.hover_at(from);
    harness.run_steps(2);
    harness.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    for i in 1..=6 {
        harness.hover_at(from + (to - from) * (i as f32 / 6.0));
        harness.run_steps(2);
    }
    harness.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
}

#[test]
fn drag_a_tag_into_a_folder_and_back_out() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    let (joist, framing) = {
        let doc = harness.state_mut().document_mut();
        let joist = doc.edit_scene(|scene, _| scene.add_tag("Joist"));
        let framing = doc.edit_scene(|scene, _| scene.add_tag_folder("Framing", None));
        (joist, framing)
    };
    harness.run();
    let from = harness.get_by_label("Joist").rect().center();
    let to = harness.get_by_label_contains("Framing").rect().center();
    drag(&mut harness, from, to);
    assert_eq!(harness.state().document().scene().tag(joist).unwrap().parent, Some(framing), "dropped on the folder");
    // The open hand is over the name, and only there. The whole row still drags -- the second
    // drag below starts beside the name -- but a row is wall-to-wall in the panel, so hinting
    // across all of it meant the pointer showed nothing else the whole time it was over the
    // list. Windows has no open-hand cursor and draws `Grab` as the four-way move arrows, which
    // made a list of buttons read as a drag surface and reaching for the eye or the ✕ feel
    // wrong (reported from the app).
    let name = harness.get_by_label("Joist").rect();
    harness.hover_at(name.center());
    harness.run_steps(2);
    assert_eq!(harness.output().platform_output.cursor_icon, egui::CursorIcon::Grab, "over the name");
    let beside = name.right_center() + egui::vec2(30.0, 0.0);
    harness.hover_at(beside);
    harness.run_steps(2);
    assert_ne!(
        harness.output().platform_output.cursor_icon,
        egui::CursorIcon::Grab,
        "beside the name the row still drags, but nothing should be hinted: that is the whole width of the panel"
    );
    // Now inside the folder; dropped on Untagged, it goes back to the top. Picked up beside its
    // name this time.
    let from = harness.get_by_label("Joist").rect().right_center() + egui::vec2(30.0, 0.0);
    let to = harness.get_by_label("Untagged").rect().center();
    drag(&mut harness, from, to);
    assert_eq!(harness.state().document().scene().tag(joist).unwrap().parent, None, "dropped on Untagged");

    // Clicking and holding the eye must not pick the row up. The drag rect spans the whole row
    // so that the gaps between the buttons still drag, which meant press-and-hold on the eye
    // started a drag and put a floating name under the pointer (reported from the app).
    // The eye sits just left of the name and carries only a glyph, so it is found by where it is.
    let eye = harness.get_by_label("Joist").rect().left_center() - egui::vec2(12.0, 0.0);
    harness.hover_at(eye);
    harness.run_steps(2);
    assert_ne!(harness.output().platform_output.cursor_icon, egui::CursorIcon::Grab, "that is the eye, not the name");
    let to = harness.get_by_label_contains("Framing").rect().center();
    drag(&mut harness, eye, to);
    assert_eq!(harness.state().document().scene().tag(joist).unwrap().parent, None, "the eye is a button, not a handle");
}

/// Tag a run of boards and get them all back again: SketchUp's Select All Tagged, on the Tags
/// panel's own menu, and Select All with Same Tag on the drawing's right-click menu. Asked for
/// from the app -- tagging the rafters is only half a job if there is no way to pick them up
/// again -- and the two routes go through one function, so this checks the pair of them.
#[test]
fn everything_with_a_tag_can_be_selected_again_from_the_panel_or_the_right_click_menu() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;

    let mut harness = app();
    let (rafters, a, b, c) = {
        let doc = harness.state_mut().document_mut();
        let a = add_board(doc, DVec3::ZERO, 96.0, 5.5, 1.5);
        let b = add_board(doc, DVec3::X * 16.0, 96.0, 5.5, 1.5);
        let c = add_board(doc, DVec3::X * 32.0, 96.0, 5.5, 1.5);
        let rafters = doc.add_tag();
        doc.rename_tag(rafters, "Rafter");
        doc.selection_mut().extend([a, b]);
        assert_eq!(doc.tag_selection(Some(rafters)), 2);
        doc.selection_mut().clear();
        (rafters, a, b, c)
    };
    harness.run();

    // The Tags panel: right-click the tag's name, then Select All Tagged.
    let row = harness.get_by_label("Rafter").rect().center();
    secondary_click(&mut harness, row);
    snapshot(&mut harness, "select_all_tagged");
    harness.get_by_label("Select All Tagged").click();
    harness.run();
    assert_eq!(harness.state().document().selection().iter().collect::<Vec<_>>(), vec![a, b], "both rafters, not the third board");
    snapshot(&mut harness, "selected_by_tag");
    assert!(harness.state().tools().status().contains("Selected 2 things tagged Rafter"), "{}", harness.state().tools().status());

    // Shift and Select All Tagged on another tag gathers the two into one selection, a tag at
    // a time (asked for from the app). Shift is read when the item is clicked, so it is held
    // down across the whole menu interaction here.
    let d = {
        let doc = harness.state_mut().document_mut();
        // Its own board, so `c` stays untagged for the Untagged check further down.
        let d = add_board(doc, DVec3::X * 48.0, 96.0, 5.5, 1.5);
        let joists = doc.add_tag();
        doc.rename_tag(joists, "Joist");
        doc.selection_mut().clear();
        doc.selection_mut().extend([d]);
        doc.tag_selection(Some(joists));
        doc.selection_mut().clear();
        doc.selection_mut().extend([a, b]);
        d
    };
    harness.run();
    let row = harness.get_by_label("Joist").rect().center();
    secondary_click(&mut harness, row);
    harness.run();
    let item = harness.get_by_label("Select All Tagged").rect().center();
    // Shift is read from the input state, which `ModifiersChanged` is what sets -- the same
    // event a keyboard sends when the key goes down. Held across the click and let go after.
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.event(Event::PointerButton { pos: item, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::SHIFT });
    harness.event(Event::PointerButton { pos: item, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::SHIFT });
    harness.run();
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
    let mut held: Vec<_> = harness.state().document().selection().iter().collect();
    held.sort_by_key(|e| format!("{e:?}"));
    let mut wanted = vec![a, b, d];
    wanted.sort_by_key(|e| format!("{e:?}"));
    assert_eq!(held, wanted, "both rafters and the joist, gathered a tag at a time");
    assert!(harness.state().tools().status().contains("3 selected"), "{}", harness.state().tools().status());
    harness.state_mut().document_mut().selection_mut().clear();
    harness.run();

    // Untagged is a tag to ask for too: it is how you find what you forgot to tag.
    let row = harness.get_by_label("Untagged").rect().center();
    secondary_click(&mut harness, row);
    harness.get_by_label("Select All Untagged").click();
    harness.run();
    assert_eq!(harness.state().document().selection().iter().collect::<Vec<_>>(), vec![c], "the one board with no tag");

    // The drawing's own right-click menu, with one rafter selected: take its tag mates with it.
    {
        let doc = harness.state_mut().document_mut();
        doc.selection_mut().clear();
        doc.selection_mut().extend([b]);
    }
    harness.run();
    // Over the sky, so the right-click opens the menu without picking something else.
    secondary_click(&mut harness, egui::pos2(360.0, 120.0));
    assert_eq!(harness.state().document().selection().iter().collect::<Vec<_>>(), vec![b], "nothing up there to re-pick");
    harness.get_by_label("Select All with Same Tag").click();
    harness.run();
    assert_eq!(harness.state().document().selection().iter().collect::<Vec<_>>(), vec![a, b]);

    // Hidden, the tag has nothing to give, and says why rather than "nothing has that tag".
    harness.state_mut().document_mut().set_tag_visible(rafters, false);
    harness.run();
    let row = harness.get_by_label("Rafter").rect().center();
    secondary_click(&mut harness, row);
    harness.get_by_label("Select All Tagged").click();
    harness.run();
    assert!(harness.state().document().selection().is_empty());
    assert!(harness.state().tools().status().contains("hidden"), "{}", harness.state().tools().status());
}

/// "Select all the walnut" is the same question as "select all the rafters", and it is asked the
/// same two ways: from the Materials panel's own row, and from the drawing's right-click Select
/// submenu. Shift gathers there too.
#[test]
fn everything_painted_with_one_material_can_be_selected_again_from_the_panel_or_the_right_click_menu() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;

    let mut harness = app();
    let (a, b, c) = {
        let doc = harness.state_mut().document_mut();
        let a = add_board(doc, DVec3::ZERO, 96.0, 5.5, 1.5);
        let b = add_board(doc, DVec3::X * 16.0, 96.0, 5.5, 1.5);
        let c = add_board(doc, DVec3::X * 32.0, 96.0, 5.5, 1.5);
        let walnut = doc.add_material(woodsketch_doc::MaterialKind::SolidWood);
        doc.edit_material(walnut, |m| m.name = "Walnut".to_owned());
        let maple = doc.add_material(woodsketch_doc::MaterialKind::SolidWood);
        doc.edit_material(maple, |m| m.name = "Maple".to_owned());
        assert_eq!(doc.paint(&[a, b], Some(walnut)), 2);
        assert_eq!(doc.paint(&[c], Some(maple)), 1);
        doc.selection_mut().clear();
        (a, b, c)
    };
    harness.run();

    // The Materials panel: right-click the material's name, then Select All with This Material.
    let row = harness.get_by_label("Walnut").rect().center();
    secondary_click(&mut harness, row);
    harness.run();
    harness.get_by_label("Select All with This Material").click();
    harness.run();
    assert_eq!(harness.state().document().selection().iter().collect::<Vec<_>>(), vec![a, b], "both walnut boards, not the maple one");
    assert!(harness.state().tools().status().contains("Selected 2 things painted Walnut"), "{}", harness.state().tools().status());

    // Shift and Select on another material gathers the two into one selection, as it does for
    // tags. Shift is read when the item is clicked, so it is held down across the menu.
    let row = harness.get_by_label("Maple").rect().center();
    secondary_click(&mut harness, row);
    harness.run();
    let item = harness.get_by_label("Select All with This Material").rect().center();
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.event(Event::PointerButton { pos: item, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::SHIFT });
    harness.event(Event::PointerButton { pos: item, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::SHIFT });
    harness.run();
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
    let mut held: Vec<_> = harness.state().document().selection().iter().collect();
    held.sort_by_key(|e| format!("{e:?}"));
    let mut wanted = vec![a, b, c];
    wanted.sort_by_key(|e| format!("{e:?}"));
    assert_eq!(held, wanted, "walnut and maple, gathered a material at a time");
    assert!(harness.state().tools().status().contains("3 selected"), "{}", harness.state().tools().status());

    // The drawing's own right-click menu, with one walnut board selected: take its mates with it.
    {
        let doc = harness.state_mut().document_mut();
        doc.selection_mut().clear();
        doc.selection_mut().extend([b]);
    }
    harness.run();
    // Over the sky, so the right-click opens the menu without picking something else.
    let middle = egui::pos2(360.0, 120.0);
    secondary_click(&mut harness, middle);
    assert_eq!(harness.state().document().selection().iter().collect::<Vec<_>>(), vec![b], "nothing up there to re-pick");
    open_select_submenu(&mut harness, middle);
    harness.get_by_label("All with same Material").click();
    harness.run();
    assert_eq!(harness.state().document().selection().iter().collect::<Vec<_>>(), vec![a, b], "both walnut boards");
}

/// Entity Info's tag and material pickers: with more than a handful of either, type a few
/// letters to find the one you want instead of scrolling the list (asked for from the app), and
/// Enter puts it on. They are one widget, and this holds both ends of it.
#[test]
fn the_tag_and_material_pickers_are_narrowed_by_typing_and_enter_picks() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;

    let mut harness = app();
    let board = {
        let doc = harness.state_mut().document_mut();
        let board = add_board(doc, DVec3::ZERO, 96.0, 5.5, 1.5);
        // Enough tags for the list to be worth narrowing, and two that start alike.
        for name in ["Shelf", "Stile", "Rail", "Ridge", "Rafter", "Rafter tail", "Joist"] {
            let tag = doc.add_tag();
            doc.rename_tag(tag, name);
        }
        doc.selection_mut().extend([board]);
        board
    };
    harness.run();

    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Untagged")).click();
    harness.run();
    // A row of the open list, told from the Tags panel's own row of the same name by its role.
    let listed = |harness: &Harness<'_, WoodSketchApp>, name: &str| {
        harness.query_all(egui_kittest::kittest::by().role(egui::accesskit::Role::Button).label(name)).count() > 0
    };
    assert!(listed(&harness, "Joist"), "the whole list, unfiltered");
    snapshot(&mut harness, "tag_picker_open");

    // The box has the keyboard the moment the list opens: just type.
    type_text(&mut harness, "raf");
    harness.run();
    assert!(!listed(&harness, "Joist"), "filtered out");
    assert!(listed(&harness, "Rafter") && listed(&harness, "Rafter tail"), "both matches stay");
    snapshot(&mut harness, "tag_picker_filtered");

    // Enter takes the first one left standing.
    harness.key_press(Key::Enter);
    harness.run();
    let doc = harness.state().document();
    let tag = doc.selection_tag().expect("one tag").expect("not Untagged");
    assert_eq!(doc.scene().tag(tag).unwrap().name, "Rafter");
    let woodsketch_doc::Entity::Instance(id) = board else { panic!("a group") };
    assert_eq!(doc.container().instance(id).unwrap().tag, Some(tag));

    // Opening it again starts clean rather than still filtered.
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Rafter")).click();
    harness.run();
    assert!(listed(&harness, "Joist"), "what was typed last time is forgotten");
    harness.key_press(Key::Escape);
    harness.run();

    // The material picker above it is the same widget and behaves the same way. (Esc above shut
    // the list and let the board go, so pick it up again.)
    {
        let doc = harness.state_mut().document_mut();
        for name in ["Walnut", "White Oak", "Red Oak", "Maple", "Birch", "Plywood", "Pine"] {
            let id = doc.add_material(woodsketch_doc::MaterialKind::SolidWood);
            doc.edit_material(id, |m| m.name = name.to_owned());
        }
        doc.selection_mut().extend([board]);
    }
    harness.run();
    // The Materials panel names them too, so count instead: a name in the open list is one more
    // than the same name with the list shut.
    let times = |harness: &Harness<'_, WoodSketchApp>, name: &str| harness.query_all(egui_kittest::kittest::by().label(name)).count();
    let (shut_maple, shut_walnut) = (times(&harness, "Maple"), times(&harness, "Walnut"));
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Default")).click();
    harness.run();
    assert_eq!(times(&harness, "Maple"), shut_maple + 1, "the whole list to begin with");
    type_text(&mut harness, "waln");
    harness.run();
    assert_eq!(times(&harness, "Maple"), shut_maple, "Maple is filtered out of the list");
    assert_eq!(times(&harness, "Walnut"), shut_walnut + 1, "the walnut is what's left");
    harness.key_press(Key::Enter);
    harness.run();
    let doc = harness.state().document();
    let painted = doc.selection_material().expect("one material").expect("not the default");
    assert_eq!(doc.scene().material(painted).unwrap().name, "Walnut");
}

#[test]
fn a_cabinet_with_drawers_and_doors() {
    use egui_kittest::kittest::Queryable;
    use woodsketch_doc::template::{Cabinet, DoorStyle, Fill, Template};
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let mut c = Cabinet { width: 30.0, height: 34.0, depth: 22.0, shelves: 2, doors: DoorStyle::FrameAndPanel, ..Default::default() };
        c.fills[0] = Fill::Doors;
        c.fills[1] = Fill::Drawer;
        c.fills[2] = Fill::Drawer;
        // White oak, matching the site's lead picture: the sizes panel names the wood.
        let oak = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "White Oak").unwrap());
        doc.add_template(&Template::Cabinet(c), Some(oak)).unwrap();
    }
    harness.state_mut().zoom_extents();
    for _ in 0..3 {
        harness.run();
    }
    snapshot(&mut harness, "cabinet_drawers_doors");
    // Selected, its panel lists the openings, top first.
    assert!(harness.query_by_label("Top opening").is_some());
    let list = woodsketch_doc::cutlist::cut_list(harness.state().document().scene());
    let hardware = list.hardware(harness.state().document().scene());
    let count = |name: &str| hardware.iter().find(|(n, _)| n == name).map(|(_, c)| *c);
    assert_eq!(count("20\" side-mount drawer slides (pair)"), Some(2), "22\" deep, less the back: 20\" slides: {hardware:?}");
    // Drawers and doors move in the case, and hardware isn't wood: no movement warnings.
    let report = woodsketch_doc::movement::check(harness.state().document().scene(), 4.0);
    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    assert_eq!(count(woodsketch_doc::hardware::HINGE), Some(4), "two doors, two hinges each: {hardware:?}");
}

#[test]
fn an_angled_brace_gets_a_mortise_and_tenon_from_the_joinery_panel() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let post =
            doc.add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::Z, width_dir: DVec3::X, length: 48.0, width: 3.5, thickness: 1.5 }, None).unwrap();
        let brace = doc
            .add_board(
                &Board {
                    origin: DVec3::new(2.5, 1.5, 20.0),
                    length_dir: DVec3::new(1.0, 0.0, 1.0).normalize(),
                    width_dir: DVec3::new(-1.0, 0.0, 1.0).normalize(),
                    length: 20.0,
                    width: 3.5,
                    thickness: 1.5,
                },
                None,
            )
            .unwrap();
        doc.rename_instance(post, "Post");
        doc.rename_instance(brace, "Brace");
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(brace), woodsketch_doc::Entity::Instance(post)]);
    }
    harness.run();
    assert!(harness.query_by_label("They meet at 45°.").is_some());
    harness.get_by_label("Tenon on Brace, mortise in Post").click();
    harness.run();
    let joints = &harness.state().document().scene().joints;
    assert_eq!(joints.len(), 1);
    assert!(joints[0].detail.contains("at an angle"), "{}", joints[0].detail);
}

#[test]
fn change_starts_from_the_joints_own_sizes() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let stile =
            doc.add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::Z, width_dir: DVec3::X, length: 30.0, width: 3.0, thickness: 1.5 }, None).unwrap();
        let rail = doc
            .add_board(
                &Board { origin: DVec3::new(3.0, 0.0, 12.5), length_dir: DVec3::X, width_dir: -DVec3::Z, length: 20.0, width: 2.5, thickness: 1.5 },
                None,
            )
            .unwrap();
        doc.selection_mut().extend([rail, stile].map(woodsketch_doc::Entity::Instance));
    }
    harness.run();
    harness.get(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox).value("Dado, groove or rabbet")).click();
    harness.run();
    harness.get_by_label("Mortise and tenon").click();
    harness.run();
    // A 7/8" tenon with a 1/16" roomier mortise, instead of the suggestions.
    let fields: Vec<_> = harness.get_all_by_role(egui::accesskit::Role::TextInput).collect();
    let (length, fit) = (fields[fields.len() - 4].rect().center(), fields[fields.len() - 1].rect().center());
    for (at, text) in [(length, "7/8"), (fit, "1/16")] {
        click(&mut harness, at);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        type_text(&mut harness, text);
    }
    harness.get_by_label_contains("Tenon on").click();
    harness.run();
    let joint = harness.state().document().scene().joints[0].clone();
    assert!(joint.detail.contains("7/8\" long") && joint.detail.contains("roomier"), "{}", joint.detail);
    // Forget what was typed, as after reopening the drawing: Change must refill it from the joint.
    harness.ctx.memory_mut(|m| m.data.clear());
    harness.run();
    harness.get_by_label("Change").click();
    harness.run();
    let texts: Vec<String> = harness.get_all_by_role(egui::accesskit::Role::TextInput).filter_map(|n| n.value()).collect();
    assert!(texts.iter().any(|t| t == "7/8\""), "{texts:?}");
    assert!(texts.iter().any(|t| t == "1/16\""), "{texts:?}");
}

#[test]
fn right_click_selects_and_offers_make_unique() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    let (first, copy) = {
        let doc = harness.state_mut().document_mut();
        let board = add_board(doc, glam::DVec3::ZERO, 24.0, 12.0, 12.0);
        doc.selection_mut().extend([board]);
        let part = doc.group_selection(woodsketch_doc::DefinitionKind::Component).unwrap();
        let copy =
            doc.transform_entities(&[woodsketch_doc::Entity::Instance(part)], &[glam::DAffine3::from_translation(glam::DVec3::Y * 12.0)], true).unwrap()[0];
        doc.selection_mut().clear();
        (part, copy)
    };
    // The two side by side fill the middle of the view.
    harness.state_mut().document_mut().selection_mut().extend([woodsketch_doc::Entity::Instance(first)]);
    harness.state_mut().zoom_extents();
    harness.run();
    let _ = copy;
    harness.state_mut().document_mut().selection_mut().clear();
    harness.run();
    let middle = egui::pos2(515.0, 420.0);
    harness.hover_at(middle);
    harness.run();
    for pressed in [true, false] {
        harness.event(Event::PointerButton { pos: middle, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        harness.run();
    }
    assert!(!harness.state().document().selection().is_empty(), "right-click selected what's under it");
    snapshot(&mut harness, "context_menu");
    harness.get_by_label("Make Unique").click();
    harness.run();
    let doc = harness.state().document();
    let defs: std::collections::BTreeSet<_> = doc.container().instances().map(|(_, i)| i.definition).collect();
    assert_eq!(defs.len(), 2, "the right-clicked copy has its own definition now");
}

/// Right-click > Flip Along on one lopsided component: it flips along its own axes, in place,
/// and what comes back is the other hand rather than a part turned inside out.
#[test]
fn right_click_flip_along_turns_a_component_into_its_other_hand() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    let mut harness = app();
    let part = {
        let doc = harness.state_mut().document_mut();
        // An upright with a foot out one side, so its two hands are different.
        let post = add_board(doc, DVec3::ZERO, 24.0, 1.5, 3.5);
        let foot = add_board(doc, DVec3::new(1.5, 0.0, 0.0), 1.5, 9.0, 3.5);
        doc.selection_mut().extend([post, foot]);
        doc.group_selection(woodsketch_doc::DefinitionKind::Component).unwrap()
    };
    harness.state_mut().zoom_extents();
    harness.run();
    // Where the upright stands, in red: the geometry tall enough to only be the post.
    let post_at = |harness: &Harness<'_, WoodSketchApp>| {
        let model = harness.state().document().view().model();
        let xs = model.vertices().map(|(_, p)| p).filter(|p| p.z > 20.0).map(|p| p.x);
        xs.fold(f64::INFINITY, f64::min)
    };
    let before = harness.state().document().bounds().unwrap();
    assert!((post_at(&harness) - 0.0).abs() < 1e-9, "the post starts on the red-low side");

    let middle = egui::pos2(515.0, 500.0);
    harness.hover_at(middle);
    harness.run();
    for pressed in [true, false] {
        harness.event(Event::PointerButton { pos: middle, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        harness.run();
    }
    harness.get_by_label_contains("Flip Along").hover();
    harness.run();
    harness.get_by_label("Red Direction").click();
    harness.run();

    let after = harness.state().document().bounds().unwrap();
    assert!(after.0.abs_diff_eq(before.0, 1e-9) && after.1.abs_diff_eq(before.1, 1e-9), "it stays where it stood");
    let transform = harness.state().document().container().instance(part).unwrap().transform;
    assert!(transform.matrix3.determinant() < 0.0, "the placement is mirrored");
    // The post and its foot have swapped ends: 1 1/2" of post, then 9" of foot, the other way.
    assert!((post_at(&harness) - 9.0).abs() < 1e-9, "the post is at the far end now: {}", post_at(&harness));
    snapshot(&mut harness, "flipped_component");
}

#[test]
fn view_units_switches_lengths_to_millimeters() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let board = add_board(doc, glam::DVec3::ZERO, 24.0, 3.5, 1.5);
        doc.selection_mut().extend([board]);
    }
    harness.run();
    assert!(harness.query_by_label_contains("24\" x 3 1/2\" x 1 1/2\"").is_some(), "inches to start");
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label_contains("Units").click();
    harness.run();
    harness.get_by_label("Millimeters").click();
    harness.run();
    assert!(harness.query_by_label_contains("609.6 mm x 88.9 mm x 38.1 mm").is_some(), "Entity Info in millimeters");
    // Back to inches for any test that runs on this thread next.
    woodsketch_doc::units::set_units(woodsketch_doc::units::Units::Inches);
}

#[test]
fn pick_a_boards_reference_face_and_edge_on_the_model() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    use woodsketch_doc::part::{PartAxis, Side};
    let mut harness = app();
    let board = {
        let doc = harness.state_mut().document_mut();
        // Flat: 24" along red, 6" wide along green, 3/4" thick, its top up.
        let board =
            doc.add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Y, length: 24.0, width: 6.0, thickness: 0.75 }, None).unwrap();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(board)]);
        board
    };
    harness.run();
    type_text(&mut harness, "Z");
    // Nothing picked: the panel says so in one line rather than listing three unset marks.
    assert!(harness.query_by_label_contains("Not marked out yet").is_some());
    let info = |harness: &Harness<'_, WoodSketchApp>| harness.state().document().part_info(board).unwrap();

    // Pick, then the top: the reference face.
    harness.get_by_label_contains("Pick").click();
    harness.run();
    assert!(harness.state().tools().status().starts_with("Click the part's reference face"));
    let top = harness.state().to_window(DVec3::new(12.0, 3.0, 0.75)).unwrap();
    click(&mut harness, top);
    assert_eq!(info(&harness).reference_face, Some(Side { axis: PartAxis::Z, positive: true }));
    assert!(harness.query_by_label_contains("Face Top, edge not set").is_some(), "one mark picked: the marks themselves are listed");
    assert!(harness.state().document().selection().contains(woodsketch_doc::Entity::Instance(board)), "still selected");

    // Pick, then the front edge: the reference edge.
    harness.get_by_label_contains("Pick").click();
    harness.run();
    let front = harness.state().to_window(DVec3::new(12.0, 0.0, 0.375)).unwrap();
    click(&mut harness, front);
    assert_eq!(info(&harness).reference_edge, Some(Side { axis: PartAxis::Y, positive: false }));
    assert!(harness.query_by_label_contains("Face Top, edge Front").is_some());
    snapshot(&mut harness, "reference_marks");

    // An end: the reference end.
    harness.get_by_label_contains("Pick").click();
    harness.run();
    let end = harness.state().to_window(DVec3::new(0.0, 3.0, 0.375)).unwrap();
    click(&mut harness, end);
    assert_eq!(info(&harness).reference_end, Some(Side { axis: PartAxis::X, positive: false }));
    assert!(harness.query_by_label_contains("End Left").is_some());
    let state = harness.state();
    assert_eq!(state.tools().overlay(state.document()).reference_symbols.len(), 3, "face mark, edge mark and end line");
}

#[test]
fn report_a_problem_opens_a_github_issue_with_details_and_nothing_private() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let board = add_board(doc, glam::DVec3::ZERO, 24.0, 3.5, 1.5);
        let woodsketch_doc::Entity::Instance(board) = board else { unreachable!() };
        doc.rename_instance(board, "Secret part");
    }
    harness.state_mut().show_error(r"Couldn't open C:\Users\someone\Documents\private.woodsketch: denied".to_owned());
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label("Report a Problem...").click();
    harness.run();
    // The details it sends are shown: version, a count of the drawing, the error without its path.
    assert!(harness.query_by_label_contains(&format!("WoodSketch {}", woodsketch_ui_egui::updates::VERSION)).is_some());
    assert!(harness.query_by_label_contains("1 groups/components").is_some());
    assert!(harness.query_by_label_contains("Couldn't open [path]: denied").is_some());
    let shown = {
        use egui_kittest::kittest::NodeT;
        harness.get_by_label_contains("Graphics:").accesskit_node().label().unwrap_or_default()
    };
    assert!(!shown.contains("Secret part") && !shown.contains("private.woodsketch") && !shown.contains("someone"), "{shown}");
    snapshot(&mut harness, "report_a_problem");

    // The title has focus: type it, Tab to the description (not to the toolbar behind), type
    // what happened, then open it on GitHub.
    type_text(&mut harness, "Board gone");
    harness.key_press(Key::Tab);
    harness.run();
    type_text(&mut harness, "The board vanished");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    harness.run();
    type_text(&mut harness, " again");
    harness.get_by_label_contains("Open on GitHub instead").click();
    harness.step();
    let opened: Vec<String> = harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            _ => None,
        })
        .collect();
    let [url] = &opened[..] else { panic!("one link opened: {opened:?}") };
    assert!(
        url.starts_with(
            "https://github.com/FMastro/woodsketch/issues/new?template=bug.yml&title=Board%20gone%20again&what=The%20board%20vanished&details=WoodSketch%20"
        ),
        "{url}"
    );
    assert!(!url.contains("Secret") && !url.contains("someone"), "{url}");
    harness.run();
    assert!(harness.query_by_label_contains("Open on GitHub instead").is_none(), "the form closes");
}

#[test]
fn send_a_report_without_a_github_account_and_get_its_link() {
    use egui_kittest::kittest::Queryable;
    use std::sync::{Arc, Mutex};
    let mut harness = app();
    // woodsketch.net, stood in for: it takes the report and answers with the issue it made.
    let posted = Arc::new(Mutex::new(Vec::<String>::new()));
    let answer = Arc::new(Mutex::new((201u16, r#"{"number":7,"url":"https://github.com/FMastro/woodsketch/issues/7","emailed":true}"#.to_owned())));
    {
        let (posted, answer) = (posted.clone(), answer.clone());
        harness.state_mut().set_report_post(Arc::new(move |body: &str| {
            posted.lock().unwrap().push(body.to_owned());
            Ok(answer.lock().unwrap().clone())
        }));
    }
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label("Send Feedback...").click();
    harness.run();
    type_text(&mut harness, "Bed template");
    harness.key_press(Key::Tab);
    harness.run();
    type_text(&mut harness, "A queen bed, please");

    // A bad email holds it back; a good one lets it go.
    let email = harness
        .query_all(egui_kittest::kittest::by().role(egui::accesskit::Role::TextInput))
        .find(|n| n.value().is_some_and(|v| v.is_empty()))
        .map(|n| n.rect().center())
        .unwrap();
    click(&mut harness, email);
    type_text(&mut harness, "maker@example");
    assert!(harness.query_by_label_contains("doesn't look right").is_some());
    type_text(&mut harness, ".com");
    harness.get_by_label(&format!("{} Send", egui_phosphor::regular::PAPER_PLANE_TILT)).click();
    for _ in 0..20 {
        harness.step();
        if harness.query_by_label_contains("issue #7").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    harness.run_steps(2);
    assert!(harness.query_by_label_contains("Thank you! It's issue #7").is_some(), "the link to the issue it made");
    assert!(harness.query_by_label_contains("you'll get an email").is_some());
    snapshot(&mut harness, "feedback_sent");
    let body: serde_json::Value = serde_json::from_str(&posted.lock().unwrap()[0]).unwrap();
    assert_eq!(
        (body["kind"].as_str(), body["title"].as_str(), body["what"].as_str(), body["email"].as_str()),
        (Some("idea"), Some("Bed template"), Some("A queen bed, please"), Some("maker@example.com"))
    );
    assert!(body["details"].as_str().unwrap().contains("WoodSketch "));
    harness.get_by_label("Close").click();
    harness.run();
    assert!(harness.query_by_label_contains("issue #7").is_none());

    // Turned away (too many at once): it says why and the form stays to try again.
    *answer.lock().unwrap() = (429, r#"{"error":"That's a lot of reports in a short time; please try again later."}"#.to_owned());
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label("Report a Problem...").click();
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    type_text(&mut harness, "It crashed");
    harness.get_by_label(&format!("{} Send", egui_phosphor::regular::PAPER_PLANE_TILT)).click();
    for _ in 0..20 {
        harness.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    harness.run_steps(2);
    assert!(harness.query_by_label_contains("a lot of reports").is_some());
    assert!(harness.query_by_label_contains("Open on GitHub instead").is_some(), "still there to try another way");
}

#[test]
fn wood_movement_on_the_model_and_a_top_fastened_to_move() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    let top = {
        let doc = harness.state_mut().document_mut();
        let cherry = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        let mut add = |name: &str, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [length, width, thickness]: [f64; 3]| {
            let id = doc.add_board(&Board { origin, length_dir, width_dir, length, width, thickness }, Some(cherry)).unwrap();
            doc.rename_instance(id, name);
            id
        };
        // A 30" x 16" top with a breadboard end across one end.
        let top = add("Top", DVec3::ZERO, DVec3::X, DVec3::Y, [30.0, 16.0, 0.75]);
        add("Breadboard end", DVec3::new(30.0, 0.0, 0.0), DVec3::Y, -DVec3::X, [16.0, 2.5, 0.75]);
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(top)]);
        top
    };
    harness.run();
    type_text(&mut harness, "Z");
    // View > Wood Movement: arrows on the parts (red: the breadboard end holds the top).
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Wood Movement").click();
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    snapshot(&mut harness, "wood_movement_arrows_held");

    // Free to move (Entity Info): the warning becomes "allowed for".
    harness.get_by_label("Free to move").click();
    harness.run();
    assert!(harness.state().document().part_info(top).unwrap().free_to_move);
    snapshot(&mut harness, "wood_movement_arrows_free");
    harness.get_by_label(egui_phosphor::regular::TABLE).click();
    harness.run();
    harness.get_by_label("Wood movement").click();
    harness.run();
    assert!(harness.query_by_label_contains("No parts fight each other's movement").is_some());
    assert!(
        harness.query_by_label_contains("Top moves about").is_some_and(|_| harness.query_by_label_contains("is fastened so it can move").is_some()),
        "listed under Allowed for"
    );
}

#[test]
fn view_theme_switches_to_dark_and_back() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let cherry = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        let board = doc
            .add_board(&Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Y, length: 30.0, width: 16.0, thickness: 0.75 }, Some(cherry))
            .unwrap();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(board)]);
    }
    harness.run();
    type_text(&mut harness, "Z");
    assert_eq!(harness.ctx.theme(), egui::Theme::Light, "light to begin with");
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label_contains("Theme").click();
    harness.run();
    harness.get_by_label("Dark").click();
    harness.run();
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);
    assert!(harness.ctx.style_of(egui::Theme::Dark).visuals.panel_fill.r() < 60, "charcoal panels");
    snapshot(&mut harness, "theme_dark");
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label_contains("Theme").click();
    harness.run();
    harness.get_by_label("Light").click();
    harness.run();
    assert_eq!(harness.ctx.theme(), egui::Theme::Light);
}

/// Zoom Window and Camera > Previous: a box dragged in the viewport becomes the viewport, and
/// Previous is the way back when a zoom lands somewhere nobody meant.
#[test]
fn zoom_window_fills_the_view_and_previous_goes_back() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        add_board(doc, glam::DVec3::ZERO, 48.0, 12.0, 1.5);
    }
    harness.run_steps(2);
    let start = harness.state().camera().clone();

    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label_contains("Zoom Window").click();
    harness.run();
    assert_eq!(harness.state().tools().active(), ToolId::ZoomWindow);

    // A box around a spot on the board, a fifth of the viewport across.
    let spot = glam::DVec3::new(10.0, 3.0, 1.5);
    let nearby = glam::DVec3::new(16.0, 3.0, 1.5);
    let middle = harness.state().to_window(spot).expect("the board is on screen");
    let before = harness.state().to_window(nearby).unwrap().distance(middle);
    // Where the middle of the viewport is on screen, whatever the toolbars and the tray have
    // left of the window: whatever the camera looks at is drawn there.
    let eyeline = harness.state().to_window(harness.state().camera().target.as_dvec3()).expect("the orbit centre");
    drag(&mut harness, middle - egui::vec2(100.0, 70.0), middle + egui::vec2(100.0, 70.0));
    let zoomed = harness.state().camera().clone();
    assert!(zoomed.distance < start.distance * 0.3, "closed right in: {} from {}", zoomed.distance, start.distance);
    // What was in the middle of the box is in the middle of the view, and everything that was
    // in the box with it has spread out around it.
    let now = harness.state().to_window(spot).expect("still in front of the camera");
    assert!(now.distance(eyeline) < 12.0, "what was in the middle of the box is in the middle of the view: {now} vs {eyeline}");
    let after = harness.state().to_window(nearby).unwrap().distance(middle);
    assert!(after > before * 2.0, "six inches covers {after} points now, {before} before");

    // Previous goes back to the view before the zoom, and the drawing is untouched by it.
    let version = harness.state().document().version();
    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label_contains("Previous").click();
    harness.run_steps(2);
    assert_eq!(harness.state().camera().distance, start.distance, "back where it was");
    assert_eq!(harness.state().document().version(), version, "the drawing never moved");

    // And Next forward again.
    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label_contains("Next").click();
    harness.run_steps(2);
    assert_eq!(harness.state().camera().distance, zoomed.distance, "forward to the zoomed view");
}

/// Field of View, Position Camera and Look Around: the same camera placed by hand, for a
/// photograph of the finished piece rather than a walk through it.
#[test]
fn the_camera_is_widened_stood_somewhere_and_turned_in_place() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    {
        // A floor to stand on, 10' square and 1 1/2" thick, its top at zero.
        let doc = harness.state_mut().document_mut();
        add_board(doc, glam::DVec3::new(-60.0, -60.0, -1.5), 1.5, 120.0, 120.0);
    }
    harness.run_steps(2);

    // Field of View: an angle, or a lens, in the Measurements box.
    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label_contains("Field of View").click();
    harness.run();
    assert_eq!(harness.state().tools().measurement_label(), "Field of View");
    type_text(&mut harness, "60");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert!((harness.state().camera().fov_y.to_degrees() - 60.0).abs() < 0.01, "{}", harness.state().camera().fov_y);
    assert_eq!(harness.state().tools().measurement(), "60.0°");
    type_text(&mut harness, "35mm");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    let lens = harness.state().camera().fov_y.to_degrees();
    assert!((lens - 37.8).abs() < 0.2, "a 35mm lens sees about 37.8 degrees up and down: {lens}");

    // Position Camera: click the floor to stand on it, at eye height.
    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label_contains("Position Camera").click();
    harness.run();
    let on = harness.state().to_window(glam::DVec3::new(-20.0, -20.0, 0.0)).expect("the floor is on screen");
    click(&mut harness, on);
    harness.run_steps(2);
    let eye = harness.state().camera().eye();
    assert!((f64::from(eye.z) - 68.0).abs() < 1.0, "a pair of eyes above the floor: {eye}");
    assert!(harness.state().camera().forward().z.abs() < 0.01, "level, as a person looks");
    assert_eq!(harness.state().tools().active(), ToolId::LookAround, "Look Around takes over once you are there");

    // Look Around turns in place: the view swings, the eye doesn't move.
    let yaw = harness.state().camera().yaw;
    drag(&mut harness, egui::pos2(620.0, 400.0), egui::pos2(760.0, 400.0));
    assert_ne!(harness.state().camera().yaw, yaw, "turned");
    assert!(harness.state().camera().eye().abs_diff_eq(eye, 1e-2), "from where it stands: {}", harness.state().camera().eye());

    // A typed eye height, sitting down to look at the piece from a chair.
    type_text(&mut harness, "40");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert!((f64::from(harness.state().camera().eye().z) - 40.0).abs() < 0.01, "{}", harness.state().camera().eye());
    assert_eq!(harness.state().tools().measurement(), woodsketch_doc::units::format_length(40.0));
}

#[test]
fn walk_looks_with_the_mouse_and_walks_with_the_keys() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label_contains("Walk").click();
    harness.run();
    assert_eq!(harness.state().tools().active(), ToolId::Walk);
    assert!(harness.state().tools().status().starts_with("Walking"));
    let (eye, yaw) = (harness.state().camera().eye(), harness.state().camera().yaw);

    // The mouse looks around: the eye stays, the view turns.
    let center = egui::pos2(500.0, 400.0);
    harness.hover_at(center);
    harness.run_steps(2);
    harness.hover_at(center + egui::vec2(120.0, 0.0));
    harness.run_steps(2);
    assert_ne!(harness.state().camera().yaw, yaw, "turned");
    assert!(harness.state().camera().eye().abs_diff_eq(eye, 1e-2), "from where it stands");

    // W walks forward (and isn't the Board tool); the height stays.
    let before = harness.state().camera().eye();
    harness.event(Event::Key { key: Key::W, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    harness.event(Event::Text("w".into()));
    harness.run_steps(20);
    harness.event(Event::Key { key: Key::W, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    let moved = harness.state().camera().eye() - before;
    assert!(moved.length() > 5.0, "walked: {moved}");
    assert!(moved.z.abs() < 1e-3, "on the level");
    assert_eq!(harness.state().tools().active(), ToolId::Walk, "W walks rather than picking the Board tool");

    // E goes up (and isn't the Eraser).
    let before = harness.state().camera().eye();
    harness.event(Event::Key { key: Key::E, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    harness.event(Event::Text("e".into()));
    harness.run_steps(10);
    harness.event(Event::Key { key: Key::E, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    assert!(harness.state().camera().eye().z > before.z + 1.0, "went up");
    assert_eq!(harness.state().tools().active(), ToolId::Walk);

    // A typed eye height: 5'6".
    type_text(&mut harness, "66");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert!((harness.state().camera().eye().z - 66.0).abs() < 1e-2, "eye at 66\": {}", harness.state().camera().eye().z);
    assert_eq!(harness.state().tools().measurement(), woodsketch_doc::units::format_length(66.0));

    // A wall straight ahead doesn't stop it. A drawing is a thing being designed, not a place
    // with rules: being shut out of a room by a door you haven't hung yet helps nobody.
    let (eye, ahead) = (harness.state().camera().eye().as_dvec3(), harness.state().camera().forward().as_dvec3());
    let ahead = glam::DVec3::new(ahead.x, ahead.y, 0.0).normalize();
    let wall = eye + ahead * 30.0;
    let side = ahead.cross(glam::DVec3::Z) * 200.0;
    harness.state_mut().document_mut().edit(|m| {
        m.add_face(&[
            wall - side - glam::DVec3::Z * 66.0,
            wall + side - glam::DVec3::Z * 66.0,
            wall + side + glam::DVec3::Z * 60.0,
            wall - side + glam::DVec3::Z * 60.0,
        ])
    });
    harness.event(Event::Key { key: Key::W, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    harness.event(Event::Text("w".into()));
    harness.run_steps(120);
    harness.event(Event::Key { key: Key::W, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    let gone = (harness.state().camera().eye().as_dvec3() - eye).dot(ahead);
    assert!(gone > 40.0, "walked through the wall, not up to it: {gone}");

    // Esc stops walking.
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().tools().active(), ToolId::Select);
}

/// The floor is the one thing that does hold you up, and it is whatever happens to be under
/// your feet: the ground when there's nothing, a deck when you step onto one, the joists when
/// you're up in the attic. F lets go of it and flies.
#[test]
fn walking_stands_on_whatever_is_underfoot_and_f_flies() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    let mut harness = app();
    // A floor 40" up, big enough that it's underfoot wherever the camera starts.
    let wide = 4000.0;
    harness.state_mut().document_mut().edit(|m| m.add_rectangle(DVec3::new(-wide / 2.0, -wide / 2.0, 40.0), DVec3::X * wide, DVec3::Y * wide, DVec3::Z));
    harness.run();
    harness.get_by_label("Camera").click();
    harness.run();
    harness.get_by_label_contains("Walk").click();
    harness.run_steps(2);
    let eye = |h: &App| h.state().camera().eye().z;
    assert!((eye(&harness) - (40.0 + 68.0)).abs() < 1e-2, "stood on the floor at 5' 8\": {}", eye(&harness));

    // A floor above doesn't reach down and grab you: walking stays on the one underfoot.
    harness.state_mut().document_mut().edit(|m| m.add_rectangle(DVec3::new(-wide / 2.0, -wide / 2.0, 140.0), DVec3::X * wide, DVec3::Y * wide, DVec3::Z));
    harness.run();
    hold(&mut harness, Key::W, "w", 6);
    assert!((eye(&harness) - 108.0).abs() < 1e-2, "still on the lower floor: {}", eye(&harness));

    // E flies up through it, and keeps the height while walking: nothing pulls it back down.
    hold(&mut harness, Key::E, "e", 60);
    let up = eye(&harness);
    assert!(up > 140.0, "flew up past the floor above: {up}");
    hold(&mut harness, Key::W, "w", 6);
    assert!((eye(&harness) - up).abs() < 1e-2, "flying keeps its height: {}", eye(&harness));

    // F lands, on the floor that is now underfoot: the attic, not the one it took off from.
    harness.key_press(Key::F);
    harness.run_steps(2);
    assert!((eye(&harness) - (140.0 + 68.0)).abs() < 1e-2, "landed in the attic at 5' 8\": {}", eye(&harness));
    assert_eq!(harness.state().tools().active(), ToolId::Walk, "F flies rather than picking Offset");
}

/// Arrows belong to the drawing they were worked out for. They are worked out once and kept
/// against the drawing's version counter -- but that counter restarts at zero with every new
/// drawing, so two files opened one after the other both read as version 0 and the cache looked
/// fresh when it was nothing of the sort. The first drawing's arrows stayed on screen, floating
/// in the air over the second one, pointing at wood that wasn't there.
#[test]
fn wood_movement_arrows_dont_outlive_the_drawing_they_belong_to() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let dir = std::env::temp_dir().join(format!("woodsketch-movement-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (wooden, empty) = (dir.join("board.woodsketch"), dir.join("empty.woodsketch"));

    let mut harness = app();
    {
        // Solid wood, so it has movement to draw in the first place.
        let doc = harness.state_mut().document_mut();
        let cherry = doc.add_preset(woodsketch_doc::library::LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        let board = Board { origin: DVec3::ZERO, length_dir: DVec3::X, width_dir: DVec3::Y, length: 30.0, width: 16.0, thickness: 0.75 };
        let id = doc.add_board(&board, Some(cherry)).unwrap();
        doc.rename_instance(id, "Top");
    }
    harness.run();
    harness.state_mut().save_to(&wooden).unwrap();
    harness.run();
    harness.state_mut().new_document();
    harness.run();
    harness.state_mut().save_to(&empty).unwrap();
    harness.run();

    // The drawing with wood in it, with View > Wood Movement switched on.
    harness.state_mut().open_path(&wooden).unwrap();
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label_contains("Wood Movement").click();
    harness.run_steps(2);
    assert!(!harness.state().movement_arrows().is_empty(), "the board's movement is drawn");

    // Now one with nothing in it. Both were loaded from a file, so both are at version 0.
    harness.state_mut().open_path(&empty).unwrap();
    harness.run_steps(2);
    assert_eq!(harness.state().document().bounds(), None, "the second drawing is empty");
    let left = harness.state().movement_arrows().len();
    assert_eq!(left, 0, "{left} arrows left over from the drawing before");
}

#[test]
fn dimension_a_board_and_add_a_note() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;
    use woodsketch_doc::Guide;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let face = doc.edit(|m| m.add_rectangle(DVec3::ZERO, DVec3::X * 24.0, DVec3::Y * 6.0, DVec3::Z)).unwrap();
        doc.push_pull(face, 0.75, false).unwrap();
    }
    harness.run();
    type_text(&mut harness, "Z");
    // Tools > Dimension: the board's front edge, from corner to corner, then out in front.
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label_contains("Dimension").click();
    harness.run();
    assert_eq!(harness.state().tools().active(), ToolId::Dimension);
    let corner = |x: f64| harness.state().to_window(DVec3::new(x, 0.0, 0.75)).unwrap();
    let (left, right) = (corner(0.0), corner(24.0));
    click(&mut harness, left);
    click(&mut harness, right);
    let out = harness.state().to_window(DVec3::new(12.0, -4.0, 0.75)).unwrap();
    harness.hover_at(out);
    harness.run();
    click(&mut harness, out);
    let notes: Vec<Guide> = harness.state().document().model().guides().map(|(_, g)| g.clone()).collect();
    let [Guide::Dimension { a, b, .. }] = notes[..] else { panic!("{notes:?}") };
    assert!((a.distance(b) - 24.0).abs() < 1e-6, "corner to corner: {}", a.distance(b));

    // Tools > Text: a point on the top, then where the words go; type them. The exact label,
    // space and all (a menu item carries its shortcut column, and this tool has no key), since
    // 3D Text is on the same menu.
    harness.get_by_label("Tools").click();
    harness.run();
    harness.get_by_label("Text ").click();
    harness.run();
    let top = harness.state().to_window(DVec3::new(6.0, 3.0, 0.75)).unwrap();
    click(&mut harness, top);
    let words = harness.state().to_window(DVec3::new(6.0, 12.0, 0.75)).unwrap();
    harness.hover_at(words);
    harness.run();
    click(&mut harness, words);
    type_text(&mut harness, "Top: quartersawn white oak");
    harness.key_press(Key::Enter);
    harness.run();
    let text = harness.state().document().model().guides().find_map(|(_, g)| if let Guide::Text { text, .. } = g { Some(text.clone()) } else { None });
    assert_eq!(text.as_deref(), Some("Top: quartersawn white oak"), "letters and spaces went to the note");
    assert_eq!(harness.state().tools().active(), ToolId::Text, "typing didn't switch tools");

    // Select, double-click the note: its words open in Entity Info to change.
    harness.key_press(Key::Escape);
    type_text(&mut harness, " ");
    for pressed in [true, false, true, false] {
        harness.event(Event::PointerButton { pos: words, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        harness.step();
    }
    harness.run();
    assert!(matches!(harness.state().document().selection().iter().next(), Some(woodsketch_doc::Entity::Guide(_))));
    type_text(&mut harness, ", flat");
    let text = harness.state().document().model().guides().find_map(|(_, g)| if let Guide::Text { text, .. } = g { Some(text.clone()) } else { None });
    assert!(text.as_deref().is_some_and(|t| t.contains("flat")), "typed into the note: {text:?}");
    snapshot(&mut harness, "dimension_and_text");
}

/// Click a sample on the Start page and wait for it. Samples are built on a thread (the house
/// takes a couple of seconds), so the drawing arrives some frames after the click, not on it.
fn build_sample(harness: &mut App, name: &str) {
    use egui_kittest::kittest::Queryable;
    harness.get_by_label_contains(name).click();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while harness.state().document().bounds().is_none() {
        assert!(std::time::Instant::now() < deadline, "{name} was never built");
        // One step at a time: `run` stops only once nothing asks to repaint, and the progress
        // bar asks on every frame, so it would run out its step limit before the build lands.
        harness.run_steps(1);
    }
}

/// The Start page: open it, see every sample offered, build one, and come back out. Tests run
/// with no settings storage, so the page starts closed and File > Start Page opens it.
#[test]
fn the_start_page_offers_the_samples_and_builds_one() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    harness.state_mut().show_start_page();
    harness.run();
    snapshot(&mut harness, "start_page");

    // Every sample is on the page, named, with the line saying what it shows.
    for sample in woodsketch_doc::samples::SAMPLES {
        harness.get_by_label_contains(sample.name);
        harness.get_by_label_contains(sample.shows);
    }

    // Each card asks for its picture the first time it's drawn, and a thread builds the sample
    // and draws it. Wait for them: a build and a render each, and the house takes a couple of
    // seconds on its own.
    let wanted: Vec<_> = (0..woodsketch_doc::samples::SAMPLES.len()).map(woodsketch_ui_egui::thumbs::Of::Sample).collect();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
    while !wanted.iter().all(|of| harness.state().thumbnails().has(of)) {
        assert!(std::time::Instant::now() < deadline, "the sample thumbnails were never drawn");
        harness.run();
    }
    snapshot(&mut harness, "start_page_thumbnails");

    // Esc goes back to the drawing that was always there, rather than making one.
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().document().bounds().is_none(), "Esc shouldn't have drawn anything");

    // Building a sample puts it on screen, unsaved so Ctrl+S can't write over what shipped.
    harness.state_mut().show_start_page();
    harness.run();
    build_sample(&mut harness, "Bookshelf");
    let (lo, hi) = harness.state().document().bounds().expect("the bookshelf was built");
    assert!((hi - lo).x > 30.0 && (hi - lo).z > 70.0, "a 32 x 72 bookshelf, got {:?}", hi - lo);
    let list = woodsketch_doc::cutlist::cut_list(harness.state().document().scene());
    let parts: usize = list.materials.iter().flat_map(|m| &m.parts).map(|p| p.count).sum();
    assert_eq!(parts, 8, "the bookshelf's parts");
    snapshot(&mut harness, "start_page_sample");
}

/// The house is the sample that made the thread necessary: about 750 parts and a couple of
/// seconds. Check that the click doesn't build it, that the app keeps drawing frames and says
/// what it's doing meanwhile, and that the whole house lands when it's done.
#[test]
fn the_house_is_built_on_a_thread_and_says_so() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    harness.state_mut().show_start_page();
    harness.run();
    harness.get_by_label_contains("Small house").click();
    harness.run();

    // Nothing on screen yet, a frame still drawn, and a bar saying why.
    assert!(harness.state().document().bounds().is_none(), "the house isn't built on the click");
    harness.get_by_label_contains("Building the small house");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while harness.state().document().bounds().is_none() {
        assert!(std::time::Instant::now() < deadline, "the house was never built");
        // One step at a time: `run` stops only once nothing asks to repaint, and the progress
        // bar asks on every frame, so it would run out its step limit before the build lands.
        harness.run_steps(1);
    }
    let list = woodsketch_doc::cutlist::cut_list(harness.state().document().scene());
    let parts: usize = list.materials.iter().flat_map(|m| &m.parts).map(|p| p.count).sum();
    // Under a thousand because the five doors start hidden, and a hidden part is not cut.
    assert_eq!(parts, 994, "the whole house arrived");
    let (lo, hi) = harness.state().document().bounds().unwrap();
    assert!((hi - lo).x > 400.0 && (hi - lo).z > 190.0, "a 34' house, got {:?}", hi - lo);
    snapshot(&mut harness, "start_page_house");
}

/// A new drawing carries the units it was started in, and the drawing on screen decides what
/// View > Units shows, rather than a setting that outlives it.
#[test]
fn a_new_drawing_keeps_the_units_it_was_started_in() {
    use woodsketch_doc::units::Units;
    let mut harness = app();
    harness.state_mut().new_document_in(Units::Millimeters);
    harness.run();
    assert_eq!(harness.state().document().units(), Units::Millimeters);
    assert_eq!(woodsketch_doc::units::units(), Units::Millimeters);

    // Opening a sample, which is in inches, changes what's shown back without being asked.
    harness.state_mut().show_start_page();
    harness.run();
    build_sample(&mut harness, "Bookshelf");
    assert_eq!(harness.state().document().units(), Units::Inches);
    assert_eq!(woodsketch_doc::units::units(), Units::Inches);
}

/// A drawing that has been saved shows up under Recent with a picture of itself.
#[test]
fn the_start_page_pictures_a_recent_drawing() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        add_board(doc, glam::DVec3::ZERO, 24.0, 3.5, 1.5);
    }
    harness.run();
    let dir = std::env::temp_dir().join(format!("woodsketch-recent-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("A board.woodsketch");
    harness.state_mut().save_to(&path).expect("save the drawing");
    harness.run();
    // The recent list keeps canonical paths (on Windows that means a `\?\` prefix), and the
    // card and its picture are both keyed by what's in the list.
    let path = std::fs::canonicalize(&path).expect("the saved drawing is there");

    harness.state_mut().show_start_page();
    harness.run();
    // The card names the drawing and the folder it's in. (Just "A board" would also match the
    // window title and the Outliner behind the page.)
    let folder = path.parent().unwrap().display().to_string();
    let folder = folder.strip_prefix(r#"\\?\"#).unwrap_or(&folder);
    harness.get_by_label_contains(&format!("A board. {folder}"));

    // Only a card that has been drawn asks for its picture, so waiting for one proves the
    // drawing reached the Recent row, was read back off disk, and drew into something.
    let of = woodsketch_ui_egui::thumbs::Of::Drawing(path.clone());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !harness.state().thumbnails().has(&of) {
        assert!(std::time::Instant::now() < deadline, "the recent drawing was never pictured");
        harness.run();
    }
    snapshot(&mut harness, "start_page_recent");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A drawing can be taken off the Recent list without being opened and without being touched:
/// the ✕ in its card's corner, named after the drawing so ten of them aren't all "✕".
#[test]
fn a_recent_drawing_can_be_taken_off_the_list() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    harness.run();
    let dir = std::env::temp_dir().join(format!("woodsketch-forget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Old sideboard.woodsketch");
    harness.state_mut().save_to(&path).expect("save the drawing");
    harness.run();

    harness.state_mut().show_start_page();
    harness.run();
    harness.get_by_label_contains("Old sideboard. ");
    harness.get_by_label("Remove Old sideboard from the list").click();
    harness.run();

    assert!(harness.query_by_label_contains("Old sideboard. ").is_none(), "off the list");
    // The ✕ sits on the card, so the click was a click on the card too: it must not have
    // opened the drawing on its way off the list.
    assert!(harness.state().start_page_open(), "still on the Start page");
    assert!(path.exists(), "the drawing itself is left alone");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Drawing on a backend that wasn't the first choice is said in the status bar, and can be
/// dismissed. The app is silent about it when nothing went wrong (#13).
#[test]
fn the_status_bar_says_when_a_graphics_backend_was_given_up_on() {
    let mut harness = app();
    harness.run();
    assert!(harness.query_by_label_contains("didn't work on this computer").is_none(), "nothing went wrong, so nothing is said");

    harness.state_mut().fell_back_from("vulkan");
    harness.run();
    // Which one is in use depends on the machine running the test, so only the given-up one is
    // named here. A report from that machine carries both.
    harness.get_by_label_contains("Vulkan didn't work on this computer");
    // And it is in the problem report, where it is the first thing a reader wants to know.
    assert!(harness.state().graphics_line().contains("after Vulkan didn't work"), "{}", harness.state().graphics_line());

    // The ✕ beside it (named "Dismiss" only where the pointer rests, like the one on the
    // just-updated note).
    use egui_phosphor::regular as ph;
    harness.get_by_label(ph::X).click();
    harness.run();
    assert!(harness.query_by_label_contains("didn't work on this computer").is_none(), "dismissed stays dismissed");
}

/// F1 opens the guide at the tool in hand, and the address carries that tool's anchor. Both
/// are an `OpenUrl` the app hands the host, which is what the harness can see, so this checks
/// the keystroke really reaches the browser rather than that a function returns a string.
#[test]
fn f1_opens_the_guide_at_the_tool_in_hand() {
    let mut harness = app();
    // A tool shortcut is a typed letter, not a key press (the keyboard model in CLAUDE.md).
    type_text(&mut harness, "t");
    assert_eq!(harness.state().tools().active(), ToolId::TapeMeasure, "t picks the Tape Measure");
    press_f1(&mut harness);
    assert_eq!(opened_urls(&mut harness), vec![woodsketch_ui_egui::help::for_tool(ToolId::TapeMeasure)], "F1 opens the Tape Measure's page");

    type_text(&mut harness, "l");
    press_f1(&mut harness);
    let line = woodsketch_ui_egui::help::for_tool(ToolId::Line);
    assert!(line.ends_with("#tool-line"), "the address should carry the tool's anchor, not just the page: {line}");
    assert_eq!(opened_urls(&mut harness), vec![line], "and it follows whichever tool is in hand");
}

/// `Harness::key_press` doesn't deliver a function key, so F1 goes in as the event itself --
/// the same way `hold` sends a letter.
fn press_f1(harness: &mut App) {
    harness.event(Event::Key { key: Key::F1, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    harness.step();
}

/// Every url the app handed the host in the frame just drawn.
fn opened_urls(harness: &mut App) -> Vec<String> {
    harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            _ => None,
        })
        .collect()
}

/// Help > User Guide opens the front of the guide. The menu is where somebody looks who
/// doesn't know F1 exists, which is most people the guide is for.
#[test]
fn help_has_a_way_into_the_user_guide() {
    let mut harness = app();
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label_contains("User Guide").click();
    harness.step();
    assert_eq!(opened_urls(&mut harness), vec![woodsketch_ui_egui::help::BASE.to_owned()]);
}

/// The scroll bar never covers the buttons on a tray row.
///
/// egui's own scroll bar floats over the content at the right edge, and the right edge is where
/// every tray row keeps its buttons. So a drawing with enough tags to make the tray scroll was a
/// drawing whose tags could not be deleted: the bar sat on the ✕ and took the click. Reported
/// from the app, with a screenshot of a deck whose tag folders wouldn't go.
///
/// Measured rather than eyeballed: the same button is found with the tray scrolling and without,
/// and it has to move left when the bar appears. A floating bar leaves it exactly where it was,
/// which is the whole fault.
#[test]
fn the_trays_scroll_bar_doesnt_cover_the_buttons_on_a_row() {
    let mut harness = app();
    for _ in 0..2 {
        harness.state_mut().document_mut().add_tag();
    }
    harness.run();
    let roomy = rightmost_trash(&harness);
    assert!(roomy.is_finite(), "no tag rows on screen to measure");

    // Enough tags that the tray has to scroll.
    for _ in 0..40 {
        harness.state_mut().document_mut().add_tag();
    }
    harness.run();
    let scrolling = rightmost_trash(&harness);
    assert!(scrolling.is_finite(), "no tag rows on screen once it scrolls");

    assert!(
        scrolling < roomy - 2.0,
        "the rows didn't move aside for the scroll bar: a tag's ✕ reaches {scrolling} with the tray scrolling and {roomy} without, so the bar is sitting on top of it"
    );
}

/// How far right the furthest tag ✕ reaches.
fn rightmost_trash(harness: &Harness<'static, WoodSketchApp>) -> f32 {
    harness.query_all_by_label(egui_phosphor::regular::TRASH).map(|node| node.rect().max.x).fold(f32::NEG_INFINITY, f32::max)
}

/// A long Outliner is searched rather than scrolled, and a match keeps the groups it is inside.
///
/// Asked for while hunting a part called "Componente#9" through an imported drawing of 886 of
/// them: a tree that long can't be read by eye, and SketchUp's own Outliner has had a search
/// box for years.
#[test]
fn a_long_outliner_can_be_filtered_and_a_match_keeps_its_groups() {
    use glam::DVec3;
    use woodsketch_doc::board::Board;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let board = |doc: &mut woodsketch_doc::Document, n: f64| {
            doc.add_board(
                &Board { origin: DVec3::new(n * 10.0, 0.0, 0.0), length_dir: DVec3::X, width_dir: DVec3::Y, length: 6.0, width: 3.5, thickness: 1.5 },
                None,
            )
            .expect("a board")
        };
        // One buried two groups deep, and plenty of others to lose it among.
        let wanted = board(doc, 0.0);
        doc.rename_instance(wanted, "Componente#9");
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(wanted)]);
        let inner = doc.group_selection(woodsketch_doc::DefinitionKind::Group).expect("grouped");
        doc.rename_instance(inner, "Inner");
        doc.selection_mut().clear();
        doc.selection_mut().extend([woodsketch_doc::Entity::Instance(inner)]);
        let outer = doc.group_selection(woodsketch_doc::DefinitionKind::Group).expect("grouped again");
        doc.rename_instance(outer, "Carcase");
        doc.selection_mut().clear();
        for n in 1..8 {
            let other = board(doc, f64::from(n));
            doc.rename_instance(other, &format!("Decking {n}"));
        }
    }
    harness.run();
    assert_eq!(text_fields(&harness), 1, "a tree this long should bring one box to narrow it with");
    assert!(harness.query_by_label_contains("Decking 3").is_some(), "everything is listed before anything is typed");

    // Focus first: an unfocused letter is a tool shortcut here, not a search.
    filter_box(&harness).focus();
    harness.run();
    filter_box(&harness).type_text("componente");
    harness.run();
    assert!(harness.query_by_label_contains("Componente#9").is_some(), "the match is listed");
    assert!(harness.query_by_label_contains("Carcase").is_some(), "and the group it is inside, or it would be hidden with it");
    assert!(harness.query_by_label_contains("Inner").is_some(), "and the one inside that");
    assert!(harness.query_by_label_contains("Decking 3").is_none(), "what doesn't match is gone");

    // Nothing matched says so, rather than leaving an empty panel.
    filter_box(&harness).focus();
    harness.run();
    filter_box(&harness).type_text("zzz");
    harness.run();
    assert!(harness.query_by_label_contains("Nothing here is called").is_some(), "an empty answer says so");
}

/// A long materials list gets headings and a box to narrow it; a short one is left alone.
///
/// Asked for after a deck drawing turned up with more materials than anyone could read through
/// -- the same complaint tags had before they got folders. This is the half that needs nothing
/// saved in the file: the headings are the types the cut list already sorts by, so they are
/// right on a drawing made before any of this existed.
#[test]
fn a_long_materials_list_is_grouped_and_can_be_filtered() {
    use woodsketch_doc::library::LIBRARY;

    let mut harness = app();
    // Three materials: no headings, no filter box. A heading over two rows says nothing.
    for preset in LIBRARY.iter().take(3) {
        harness.state_mut().document_mut().add_preset(preset);
    }
    harness.run();
    assert!(harness.query_by_label("Solid wood").is_none(), "three materials shouldn't be sorted into groups");
    assert!(text_fields(&harness) == 0, "three materials shouldn't bring a filter box");

    // Enough of them, spanning types, and the panel sorts itself out.
    let presets: Vec<_> = LIBRARY.iter().take(12).collect();
    for preset in presets.iter().skip(3) {
        harness.state_mut().document_mut().add_preset(preset);
    }
    harness.run();
    let heading = harness.query_by_label_contains("Solid wood");
    assert!(heading.is_some(), "a dozen materials should be sorted under headings");
    assert_eq!(text_fields(&harness), 1, "and should bring one box to narrow them with");

    // Every one of them is on screen before anything is typed.
    for preset in &presets {
        assert!(harness.query_by_label(preset.name).is_some(), "{} should be listed", preset.name);
    }

    // Type part of a name: that one stays, the rest go.
    let wanted = presets.iter().find(|p| p.name.contains("Oak")).expect("the library has an oak");
    let other = presets.iter().find(|p| !p.name.contains("Oak")).expect("and something that isn't one");
    // Focus first: kittest's type_text only queues the text, and an unfocused letter is a tool
    // shortcut here, not a search.
    filter_box(&harness).focus();
    harness.run();
    filter_box(&harness).type_text("oak");
    harness.run();
    assert!(harness.query_by_label(wanted.name).is_some(), "{} matches 'oak' and should still be listed", wanted.name);
    assert!(harness.query_by_label(other.name).is_none(), "{} doesn't match 'oak' and should be hidden", other.name);
}

/// How many text fields are on screen. The filter box is the only one in the tray with nothing
/// selected and no material being renamed, so this says whether it is there.
fn text_fields(harness: &Harness<'static, WoodSketchApp>) -> usize {
    // By role rather than by label: the box has a hint rather than a name, and naming
    // `accesskit::Role` here would mean depending on it just to spell one word.
    harness.query_all_by(|node: &egui_kittest::kittest::AccessKitNode<'_>| format!("{:?}", node.role()) == "TextInput").count()
}

fn filter_box<'t>(harness: &'t Harness<'static, WoodSketchApp>) -> egui_kittest::Node<'t> {
    harness.get_by(|node: &egui_kittest::kittest::AccessKitNode<'_>| format!("{:?}", node.role()) == "TextInput")
}

/// Every folder shuts and opens at once.
///
/// Asked for after a deck drawing arrived with more tag folders than fitted on screen: folding
/// them one at a time to find anything is the thing the folders were supposed to save you.
#[test]
fn every_tag_folder_collapses_and_opens_together() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let beams = doc.edit_scene(|scene, _| scene.add_tag_folder("Beams", None));
        let decking = doc.edit_scene(|scene, _| scene.add_tag_folder("Decking", None));
        let joist = doc.edit_scene(|scene, _| scene.add_tag("Joist"));
        let board = doc.edit_scene(|scene, _| scene.add_tag("Deck Board"));
        doc.move_tag(joist, Some(beams));
        doc.move_tag(board, Some(decking));
    }
    harness.run();
    assert!(harness.query_by_label("Joist").is_some(), "the folders open, so what is in them shows");
    assert!(harness.query_by_label("Deck Board").is_some());

    harness.get_by_label(egui_phosphor::regular::CARET_DOUBLE_UP).click();
    harness.run();
    assert!(harness.query_by_label("Joist").is_none(), "collapse all should shut every folder, not just one");
    assert!(harness.query_by_label("Deck Board").is_none());
    assert!(harness.query_by_label_contains("Beams").is_some(), "the folders themselves stay, of course");

    harness.get_by_label(egui_phosphor::regular::CARET_DOUBLE_DOWN).click();
    harness.run();
    assert!(harness.query_by_label("Joist").is_some(), "and open every one again");
    assert!(harness.query_by_label("Deck Board").is_some());
}

/// With no folders there is nothing to fold, so the two buttons stay out of the way.
#[test]
fn collapse_and_open_appear_only_when_there_are_folders() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    harness.state_mut().document_mut().edit_scene(|scene, _| scene.add_tag("Joist"));
    harness.run();
    assert!(harness.query_by_label("Joist").is_some(), "the tag is listed");
    assert!(harness.query_by_label(egui_phosphor::regular::CARET_DOUBLE_UP).is_none(), "nothing to collapse");

    harness.state_mut().document_mut().edit_scene(|scene, _| scene.add_tag_folder("Beams", None));
    harness.run();
    assert!(harness.query_by_label(egui_phosphor::regular::CARET_DOUBLE_UP).is_some(), "a folder brings the buttons");
}

/// Filtering the tags keeps a match where it lives, inside its folder.
///
/// A list that is long enough to need a filter is long enough that a match torn out of its tree
/// would leave you wondering which folder it came from, so the folders above a match are kept
/// and opened.
#[test]
fn the_tags_filter_keeps_a_match_inside_its_folder() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    {
        let doc = harness.state_mut().document_mut();
        let beams = doc.edit_scene(|scene, _| scene.add_tag_folder("Beams", None));
        let decking = doc.edit_scene(|scene, _| scene.add_tag_folder("Decking", None));
        for (name, folder) in [("Joist", beams), ("Blocking", beams), ("Long Board", decking), ("Short Board", decking)] {
            let tag = doc.edit_scene(|scene, _| scene.add_tag(name));
            doc.move_tag(tag, Some(folder));
        }
        doc.edit_scene(|scene, _| scene.add_tag("Railing"));
    }
    harness.run();
    assert!(harness.query_by_label("Joist").is_some(), "everything shows before anything is typed");
    assert!(harness.query_by_label("Railing").is_some());

    filter_box(&harness).focus();
    harness.run();
    filter_box(&harness).type_text("joist");
    harness.run();
    assert!(harness.query_by_label("Joist").is_some(), "the match stays");
    assert!(harness.query_by_label_contains("Beams").is_some(), "and the folder it is in, so you can see where it lives");
    assert!(harness.query_by_label("Blocking").is_none(), "its neighbour in that folder goes");
    assert!(harness.query_by_label_contains("Decking").is_none(), "and so does a folder with nothing matching in it");
    assert!(harness.query_by_label("Railing").is_none());
    assert!(harness.query_by_label("Untagged").is_some(), "Untagged stays: it is where you drop a tag to take it out of a folder");

    // Nothing matching says so, rather than leaving an empty panel that looks broken.
    filter_box(&harness).type_text("zzz");
    harness.run();
    assert!(harness.query_by_label_contains("No tag matches").is_some(), "an empty result should say why it is empty");
}

/// A handful of tags needs no box to search them.
#[test]
fn the_tags_filter_appears_only_once_there_are_enough_tags() {
    use egui_kittest::kittest::Queryable;
    let mut harness = app();
    for name in ["Joist", "Blocking", "Railing"] {
        harness.state_mut().document_mut().edit_scene(|scene, _| scene.add_tag(name));
    }
    harness.run();
    assert!(harness.query_by_label("Joist").is_some(), "the tags are listed");
    assert_eq!(text_fields(&harness), 0, "three tags shouldn't bring a filter box");

    for name in ["Posts", "Pickets", "Stringer", "Tread"] {
        harness.state_mut().document_mut().edit_scene(|scene, _| scene.add_tag(name));
    }
    harness.run();
    assert_eq!(text_fields(&harness), 1, "seven should");
}

/// Quitting is not crashing, and the proof has to live where every way out passes.
///
/// The note that says "a run is under way" was taken away in `main`, after `run_native` returns
/// -- which on macOS it never does: Cmd+Q and Quit go through `applicationWillTerminate`, AppKit
/// ends the process there, and the code after the event loop is never reached. So every normal
/// quit on a Mac left the note behind and the next start offered a crash that hadn't happened
/// (#21, #27, both "stopped without saying why" from Macs).
#[test]
fn quitting_properly_leaves_nothing_for_the_next_start_to_report() {
    use woodsketch_ui_egui::crash;
    let dir = std::env::temp_dir().join(format!("woodsketch-goodbye-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // A run starts, the window opens, and the app is quit the way the window manager quits it.
    crash::running(&dir);
    let mut harness = app();
    harness.state_mut().use_crash_folder(dir.clone());
    harness.run();
    eframe::App::on_exit(harness.state_mut());

    // The next start: nothing to offer.
    crash::running(&dir);
    assert!(crash::stopped(&dir).is_none(), "a normal quit was reported as a crash");

    // And the other way round, so this is testing the goodbye and not the folder: a run that
    // never says it ended is still noticed.
    let gone = std::env::temp_dir().join(format!("woodsketch-no-goodbye-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&gone);
    std::fs::create_dir_all(&gone).unwrap();
    crash::running(&gone);
    crash::running(&gone);
    assert!(crash::stopped(&gone).is_some(), "a run that stopped without a goodbye should still be offered");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&gone);
}

/// Edit > Hide takes one object out of the drawing; View > Hidden Objects brings it back as a
/// ghost to be clicked; the Outliner can put it back with nothing turned on at all. Driven
/// through the real menus, because that is where a SketchUp user goes looking for all three.
#[test]
fn one_object_can_be_hidden_and_got_back_from_the_menu_or_the_outliner() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;

    let mut harness = app();
    let (a, b) = {
        let doc = harness.state_mut().document_mut();
        let a = add_board(doc, DVec3::ZERO, 96.0, 5.5, 1.5);
        let b = add_board(doc, DVec3::X * 16.0, 96.0, 5.5, 1.5);
        doc.selection_mut().extend([a]);
        (a, b)
    };
    harness.run();

    // Edit > Hide.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Hide").click();
    harness.run();
    let shown = |h: &Harness<'_, WoodSketchApp>| {
        let doc = h.state().document();
        doc.scene().root.instances().filter(|(_, i)| doc.scene().is_visible(i)).count()
    };
    assert_eq!(shown(&harness), 1, "one board left in the drawing");
    assert!(harness.state().document().selection().is_empty(), "not still selected with nothing to show it");
    assert!(harness.state().tools().status().contains("Hidden"), "{}", harness.state().tools().status());
    snapshot(&mut harness, "one_object_hidden");

    // View > Hidden Objects: it is drawn again, faded, and can be picked.
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Hidden Objects").click();
    harness.run();
    assert!(harness.state().document().hidden_objects_shown());
    assert!(!harness.state().document().view().vertices_of(&[a]).is_empty(), "back in the view to be clicked");
    assert_eq!(shown(&harness), 1, "but still not really in the drawing");
    snapshot(&mut harness, "one_object_ghosted");

    // Select the ghost and Edit > Unhide, which is what Hide turns into.
    harness.state_mut().document_mut().selection_mut().extend([a]);
    harness.run();
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Unhide").click();
    harness.run();
    assert_eq!(shown(&harness), 2, "both back");

    // And the other route, which needs nothing turned on: hide it again, turn the ghosts off,
    // and put it back by right-clicking its greyed row in the Outliner.
    {
        let doc = harness.state_mut().document_mut();
        doc.selection_mut().clear();
        doc.selection_mut().extend([a]);
        assert_eq!(doc.hide_selection(), 1);
        doc.show_hidden_objects(false);
    }
    harness.run();
    let row = harness.get_by_label_contains("(hidden)").rect().center();
    secondary_click(&mut harness, row);
    harness.run();
    harness.get_by_label("Unhide").click();
    harness.run();
    assert_eq!(shown(&harness), 2, "put back from the Outliner, with no ghosts turned on");
    let _ = b;
}

/// Window > Model Info: the counts, and Purge Unused beside them, where SketchUp keeps it. The
/// counts are the point of that placement -- they are how you see that there is anything to
/// purge, and what it took.
#[test]
fn model_info_counts_the_drawing_and_purges_what_nothing_uses() {
    use egui_kittest::kittest::Queryable;
    use glam::DVec3;

    let mut harness = app();
    let orphan = {
        let doc = harness.state_mut().document_mut();
        let keep = add_board(doc, DVec3::ZERO, 96.0, 5.5, 1.5);
        let spare = add_board(doc, DVec3::X * 16.0, 96.0, 5.5, 1.5);
        // Delete one board's instance, leaving its definition behind with nothing placing it.
        let orphan = doc.container().instance(match spare {
            woodsketch_doc::Entity::Instance(id) => id,
            _ => unreachable!(),
        });
        let orphan = orphan.map(|i| i.definition);
        doc.selection_mut().extend([spare]);
        doc.erase_selection();
        let _ = keep;
        orphan.expect("the spare board had a definition")
    };
    harness.run();
    assert!(harness.state().document().scene().definition(orphan).is_some(), "the definition is still there");

    harness.get_by_label("Window").click();
    harness.run();
    harness.get_by_label("Model Info").click();
    harness.run();
    snapshot(&mut harness, "model_info");

    // The counts are real: two definitions, one of them placed.
    let stats = harness.state().document().scene().statistics();
    assert_eq!((stats.groups, stats.placements), (2, 1), "two definitions, one placed");
    assert!(harness.get_by_label_contains("Group definitions").rect().width() > 0.0);

    harness.get_by_label_contains("Purge Unused").click();
    harness.run();
    assert!(harness.state().document().scene().definition(orphan).is_none(), "the orphan went");
    let stats = harness.state().document().scene().statistics();
    assert_eq!((stats.groups, stats.placements), (1, 1), "only the placed one is left");
    assert!(harness.state().tools().status().contains("Took out"), "{}", harness.state().tools().status());

    // One undo step, since a drawing can lose hundreds at once.
    assert!(harness.state_mut().document_mut().undo());
    harness.run();
    assert!(harness.state().document().scene().definition(orphan).is_some(), "undone as one step");

    // Nothing to take says so, rather than looking like a button that does nothing.
    harness.state_mut().document_mut().purge_unused();
    harness.run();
    harness.get_by_label_contains("Purge Unused").click();
    harness.run();
    assert!(harness.state().tools().status().contains("Nothing to purge"), "{}", harness.state().tools().status());
}

/// A 4 x 2 PNG, half red and half blue, written out byte by byte so the test needs no fixture
/// file and no image library of its own.
const TINY_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 2, 8, 2, 0, 0, 0, 240, 202, 234, 52, 0, 0, 0, 19, 73, 68, 65, 84, 120,
    218, 99, 248, 207, 192, 0, 68, 96, 226, 63, 3, 50, 7, 0, 103, 178, 7, 249, 247, 146, 86, 130, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// File > Import Reference Image: a photo or a plan to build over. It is placed by its two
/// corners as it arrives, SketchUp's way, so a plan whose size is known arrives at that size;
/// and it is drawn as a picture over its own rectangle, which is also what makes it pick, snap
/// and scale like everything else.
#[test]
fn import_a_picture_to_build_over_and_place_it_by_its_corners() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("woodsketch-reference-image-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("floorplan.png");
    std::fs::write(&path, TINY_PNG).unwrap();

    let mut harness = app();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import Reference Image...");
    harness.key_press(Key::Escape);
    harness.run();

    // The dialog is the operating system's, so the test hands the app the file the way the
    // dialog would.
    harness.state_mut().import_reference_image(&path).unwrap();
    harness.run();
    assert_eq!(harness.state().tools().active(), ToolId::Rectangle, "placed by two corners, as SketchUp's image is");
    assert!(harness.state().document().bounds().is_none(), "and nothing is in the drawing until both are clicked");

    // Its first corner a foot along red, then the width: this plan is two feet across, and
    // saying so is the whole reason to place it by its corners rather than scale it afterwards.
    let corner = harness.state().to_window(glam::DVec3::new(12.0, 0.0, 0.0)).unwrap();
    harness.hover_at(corner);
    harness.run();
    click(&mut harness, corner);
    harness.run();
    let far = harness.state().to_window(glam::DVec3::new(24.0, 6.0, 0.0)).unwrap();
    harness.hover_at(far);
    harness.run();
    type_text(&mut harness, "24\"");
    harness.key_press(Key::Enter);
    harness.run();

    let doc = harness.state().document();
    let (id, instance) = doc.container().instances().next().expect("the picture is in the drawing");
    let definition = doc.scene().definition(instance.definition).expect("its group");
    assert_eq!(definition.name, "floorplan", "named after the file, so the Outliner says which picture it is");
    let image = definition.image.expect("the group points at a picture");
    assert!(doc.scene().image(image).expect("the picture is kept with the drawing").shown().is_some(), "with pixels to draw");
    let (lo, hi) = doc.bounds().unwrap();
    assert!((hi.x - lo.x - 24.0).abs() < 1e-9, "the two feet that were typed: {}", hi.x - lo.x);
    assert!((hi.y - lo.y - 12.0).abs() < 1e-9, "and the shape the picture is, which is all one width has to say: {}", hi.y - lo.y);
    assert!(lo.x > 1.0, "its corner where it was clicked, not at the origin: {}", lo.x);

    // What the renderer is handed: one quad over the rectangle, with the picture's top at the
    // high-green edge (a picture's rows run down the page; green runs up it).
    let mut scene = woodsketch_render::Scene::default();
    scene.add_drawing(doc.scene(), &[]);
    assert_eq!(scene.images.len(), 1, "one picture to draw");
    let quad = &scene.images[0];
    assert_eq!(quad.vertices.len(), 6, "two triangles");
    let corner = |u: f32, v: f32| quad.vertices.iter().find(|p| (p[3] - u).abs() < 1e-6 && (p[4] - v).abs() < 1e-6).expect("that corner is drawn");
    assert!((corner(0.0, 1.0)[1] - lo.y as f32).abs() < 1e-3, "the picture's bottom-left sits at the low-green corner");
    assert!((corner(0.0, 0.0)[1] - hi.y as f32).abs() < 1e-3, "and its top-left at the high-green one");
    assert_eq!(quad.picture.size, [4, 2], "the pixels are the file's");

    snapshot(&mut harness, "reference-image");

    // Selectable and erasable like anything else, and bringing it in was one undo step.
    harness.state_mut().document_mut().selection_mut().extend([woodsketch_doc::Entity::Instance(id)]);
    assert_eq!(harness.state().document().selection().len(), 1, "it can be picked");
    harness.state_mut().document_mut().undo();
    assert!(harness.state().document().bounds().is_none(), "one undo takes the picture out");
    std::fs::remove_dir_all(&dir).ok();
}
