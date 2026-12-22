//! Does a drawing come back as itself after being read back as a recipe?
//!
//! Every MCP edit rebuilds the whole drawing from [`crate::recipe_of::from_document`] and writes
//! the result over the file, so whatever the read-back can't carry is gone from the drawing
//! without anybody choosing that. The notes `recipe_of` leaves say what it *knows* it dropped,
//! and they are the first guard; this is the second, and the one that doesn't depend on anybody
//! having thought of the loss in advance. It builds the recipe and measures the drawing that
//! comes out against the one that went in.
//!
//! It was written because the first guard was twice not enough. A drawing of a back yard came
//! back 8 5/8" shallower with no note at all -- the wireframe that reached that deep was edges
//! alone, which nothing had thought to mention. Then with that note in place the same drawing
//! reported no losses and still came back white: 1,021,458 of its faces carry paint of their own,
//! and a recipe part carried one material for the whole part, so there was nothing in the recipe
//! for the paint to be in -- and so nothing for a note to be written *from*. A measurement
//! notices both; a list of known gaps notices neither until somebody has lost the drawing once.
//! Both of those are carried now, which is what the measurement was for: it named the work, and
//! it is what says the work is still done.
//!
//! It is affordable only because building stopped being quadratic (see
//! [`crate::Document::start_building`]): rebuilding that 84 MB yard takes about a second now,
//! against the 37 minutes it took before, which is what makes checking on every `open` sane.

use crate::scene::{Container, Scene};
use crate::{Document, units};
use glam::DVec3;

/// How near two sizes count as the same: a sixty-fourth of an inch, which is the finest mark on
/// a rule and the line [`crate::cutlist::FLAT`] already draws. A recipe writes its lengths as
/// numbers and builds them back, so what survives is exact to far better than this; the slack is
/// for joints re-cut at their recorded sizes, not for rounding.
pub const CLOSE: f64 = 1.0 / 64.0;

/// What a drawing measures, in the few numbers a rebuild can quietly change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facts {
    /// Overall size of everything, along red, green and blue.
    pub size: DVec3,
    /// Cut-list parts, counting copies.
    pub parts: usize,
    /// Faces carrying paint of their own, at every placement. A recipe had nowhere to put these
    /// and they all came back bare; it carries them now, and this is what proves it still does.
    pub painted: usize,
    /// Faces, at every placement. The plainest count there is, and the last one added: 154 faces
    /// of an imported deck were not built again and nothing here noticed, because the only face
    /// this measured was a painted one and it took their paint going with them to show it.
    pub faces: usize,
    /// Groups and components carrying paint of their own, at every placement -- the other place
    /// paint can be. Counted because it was the loss this measurement itself was blind to: a
    /// painted group came back bare, no note said so, and no size or count moved.
    pub objects: usize,
    /// Guides, dimensions and text, at every placement ([`Scene::guides_placed`]). A recipe
    /// carries the ones at the top level; the ones inside a group have nowhere to go.
    pub guides: usize,
    /// Lines on no face, at every placement. Counted because the size alone only notices one
    /// that reaches past everything else: the back yard's wireframe was found by 40" of lost
    /// reach, and a setting-out line drawn *through* a board would have gone with no number
    /// moving at all.
    pub lines: usize,
}

/// Measure `doc`, to compare with the same drawing built again (see [`compare`]).
pub fn facts(doc: &Document) -> Facts {
    let scene = doc.scene();
    let size = doc.bounds().map_or(DVec3::ZERO, |(lo, hi)| hi - lo);
    let parts = crate::cutlist::cut_list(scene).materials.iter().map(crate::cutlist::MaterialParts::part_count).sum();
    let mut count = Counted::default();
    count_in(scene, &scene.root, 0, &mut count);
    Facts { size, parts, painted: count.painted, faces: count.faces, objects: count.objects, guides: scene.guides_placed(), lines: count.lines }
}

/// Faces painted one at a time, counted once per placement -- what stands in the drawing, rather
/// than what is written in it, so sharing one definition between two places (which is what
/// [`crate::recipe_of::share_repeated_parts`] does, legitimately) doesn't read as a loss.
/// What one walk of the drawing comes back with. One walk because these three are asked
/// together and have to be counted over the same placements.
#[derive(Default)]
struct Counted {
    faces: usize,
    painted: usize,
    objects: usize,
    lines: usize,
}

fn count_in(scene: &Scene, container: &Container, depth: usize, found: &mut Counted) {
    found.faces += container.model.faces().count();
    found.painted += container.model.faces().filter(|(_, f)| f.material.is_some()).count();
    found.lines += container.model.bare_edges().len();
    // A drawing can't hold a group inside itself, but a hand-edited file could say so, and
    // counting is not worth a stack overflow.
    if depth >= 64 {
        return;
    }
    for (_, instance) in container.instances() {
        if instance.material.is_some() {
            found.objects += 1;
        }
        if let Some(def) = scene.definition(instance.definition) {
            count_in(scene, &def.container, depth + 1, found);
        }
    }
}

/// What the rebuilt drawing is no longer, said from the reader's side: one sentence per thing
/// that changed, empty when the recipe builds the drawing back as it stands.
pub fn compare(before: &Facts, after: &Facts) -> Vec<String> {
    let mut said = Vec::new();
    for (axis, way) in [(0, "red"), (1, "green"), (2, "blue")] {
        let (was, now) = (before.size[axis], after.size[axis]);
        if (was - now).abs() > CLOSE {
            let how = if now < was { "shorter" } else { "longer" };
            said.push(format!(
                "it comes back {} {how} along {way} ({} where the drawing is {})",
                units::format_length((was - now).abs()),
                units::format_length(now),
                units::format_length(was)
            ));
        }
    }
    if before.parts != after.parts {
        said.push(format!("the cut list comes back with {} parts instead of {}", after.parts, before.parts));
    }
    match before.faces.cmp(&after.faces) {
        std::cmp::Ordering::Equal => {}
        std::cmp::Ordering::Greater if before.faces - after.faces == 1 => said.push("one face isn't built again".to_string()),
        std::cmp::Ordering::Greater => said.push(format!("{} faces aren't built again", before.faces - after.faces)),
        std::cmp::Ordering::Less => said.push(format!("{} faces come back that aren't in the drawing now", after.faces - before.faces)),
    }
    match before.painted.cmp(&after.painted) {
        std::cmp::Ordering::Equal => {}
        std::cmp::Ordering::Greater if before.painted - after.painted == 1 => said.push("one face is painted on its own and comes back bare".to_string()),
        std::cmp::Ordering::Greater => said.push(format!("{} faces are painted one at a time and come back bare", before.painted - after.painted)),
        std::cmp::Ordering::Less => said.push(format!("{} faces come back painted that aren't painted now", after.painted - before.painted)),
    }
    match before.objects.cmp(&after.objects) {
        std::cmp::Ordering::Equal => {}
        std::cmp::Ordering::Greater if before.objects - after.objects == 1 => said.push("one group is painted and comes back bare".to_string()),
        std::cmp::Ordering::Greater => said.push(format!("{} groups and components are painted and come back bare", before.objects - after.objects)),
        std::cmp::Ordering::Less => said.push(format!("{} come back painted that aren't painted now", after.objects - before.objects)),
    }
    match before.guides.cmp(&after.guides) {
        std::cmp::Ordering::Equal => {}
        std::cmp::Ordering::Greater if before.guides - after.guides == 1 => said.push("one guide, dimension or piece of text comes back missing".to_string()),
        std::cmp::Ordering::Greater => said.push(format!("{} guides, dimensions and pieces of text come back missing", before.guides - after.guides)),
        std::cmp::Ordering::Less => said.push(format!("{} marks come back that aren't on the drawing now", after.guides - before.guides)),
    }
    match before.lines.cmp(&after.lines) {
        std::cmp::Ordering::Equal => {}
        std::cmp::Ordering::Greater if before.lines - after.lines == 1 => said.push("one line with no face on it comes back missing".to_string()),
        std::cmp::Ordering::Greater => said.push(format!("{} lines with no faces on them come back missing", before.lines - after.lines)),
        std::cmp::Ordering::Less => said.push(format!("{} lines come back that aren't in the drawing now", after.lines - before.lines)),
    }
    said
}

/// A template or component describes its own joinery. Compare the joints and the
/// geometry they cut, since a hand edit can change a joint without changing any
/// of the drawing's counts. Definition ids are assigned afresh on rebuild.
fn built_in_joinery(scene: &Scene) -> Vec<impl Ord + '_> {
    let mut shapes = std::collections::HashMap::new();
    let mut joints = Vec::new();
    let name = |id| scene.definition(id).map(|d| d.name.as_str());
    for (index, owner) in crate::recipe_of::built_in_joints(scene) {
        let joint = &scene.joints[index];
        let shape = *shapes.entry(owner).or_insert_with(|| crate::parametric::fingerprint(scene, owner));
        let sizes = joint.sizes.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        joints.push((shape, joint.kind.name(), name(joint.cut), name(joint.into), sizes));
    }
    joints.sort_unstable();
    joints
}

/// Build `recipe` and say how the drawing that comes out differs from `doc` -- which is what an
/// edit through a recipe would do to it. Empty means the round trip holds.
///
/// This builds the whole drawing, so it costs about what one edit costs.
pub fn differences(doc: &Document, recipe: &crate::recipe::Recipe) -> Vec<String> {
    match crate::recipe::build(recipe) {
        Ok(rebuilt) => {
            let mut differences = compare(&facts(doc), &facts(&rebuilt));
            if built_in_joinery(doc.scene()) != built_in_joinery(rebuilt.scene()) {
                differences.push("a template or component comes back with different joinery".to_owned());
            }
            differences
        }
        // A recipe that won't build at all is the strongest answer there is: an edit would have
        // nothing to write back.
        Err(problems) => vec![format!("building its recipe again doesn't work ({})", problems.join("; "))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::{Entity, Material, MaterialKind};

    fn board_at(doc: &mut Document, x: f64, length: f64) -> crate::scene::InstanceId {
        let board = Board { origin: DVec3::new(x, 0.0, 0.0), length_dir: DVec3::X, width_dir: DVec3::Y, length, width: 3.5, thickness: 0.75 };
        doc.add_board(&board, None).expect("a board")
    }

    #[test]
    fn a_templates_joints_are_verified_on_rebuild() {
        let mut doc = Document::default();
        doc.add_template(&crate::template::Template::Cabinet(Default::default()), None).unwrap();
        let (recipe, notes) = crate::recipe_of::from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        assert!(differences(&doc, &recipe).is_empty());
        // Even a change to the recorded depth alone should prevent an automatic edit.
        doc.edit_scene(|scene, _| scene.joints[0].sizes = vec![0.1]);
        let (recipe, _) = crate::recipe_of::from_document(&doc);
        assert_eq!(differences(&doc, &recipe), ["a template or component comes back with different joinery"]);
    }

    #[test]
    fn a_drawing_of_boards_comes_back_as_itself() {
        let mut doc = Document::default();
        board_at(&mut doc, 0.0, 24.0);
        board_at(&mut doc, 30.0, 18.0);
        let (recipe, notes) = crate::recipe_of::from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        let measured = facts(&doc);
        assert_eq!(measured.parts, 2);
        assert_eq!(measured.painted, 0);
        assert_eq!(differences(&doc, &recipe), Vec::<String>::new());
    }

    /// The loss nothing ever left a note about, because there was nothing in the recipe for the
    /// paint to be in and so nothing for a note to be written *from*: a face painted on its own.
    /// Measuring it is what found it, and a recipe carries it now -- `shape`'s own `material` per
    /// face, or `paint` where every face is alike.
    ///
    /// Painting one face and painting the whole board are different things that look the same, so
    /// what is checked is that each comes back as itself rather than as the other.
    #[test]
    fn paint_on_one_face_comes_back_on_that_face_and_not_on_the_board() {
        let mut doc = Document::default();
        let board = board_at(&mut doc, 0.0, 24.0);
        let walnut = doc.edit_scene(|scene, _| scene.add_material(Material::new("Walnut", [90, 60, 40], MaterialKind::SolidWood, true)));
        assert!(doc.enter(board), "into the board's group");
        let face = doc.container().model.faces().next().expect("a face").0;
        assert_eq!(doc.paint(&[Entity::Face(face)], Some(walnut)), 1);
        doc.exit();
        assert_eq!(facts(&doc).painted, 1, "one face carries paint of its own");

        let (recipe, notes) = crate::recipe_of::from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(recipe.parts[0].material, None, "the board itself is made of nothing in particular");
        assert_eq!(recipe.parts[0].paint, None, "and isn't painted all over");
        let shape = recipe.parts[0].shape.as_ref().expect("its own faces, so each can say what it is painted");
        assert_eq!(shape.faces.iter().filter(|f| f.material.is_some()).count(), 1, "the one painted face");
        assert_eq!(differences(&doc, &recipe), Vec::<String>::new());
    }

    /// The other side of it: a board painted all over keeps its paint on its faces rather than
    /// coming back as a board *made of* walnut, and says it once instead of once per face.
    #[test]
    fn a_board_painted_all_over_says_so_once_and_stays_painted_rather_than_made_of_it() {
        let mut doc = Document::default();
        let board = board_at(&mut doc, 0.0, 24.0);
        let walnut = doc.edit_scene(|scene, _| scene.add_material(Material::new("Walnut", [90, 60, 40], MaterialKind::SolidWood, true)));
        assert!(doc.enter(board), "into the board's group");
        let faces: Vec<Entity> = doc.container().model.faces().map(|(id, _)| Entity::Face(id)).collect();
        assert_eq!(doc.paint(&faces, Some(walnut)), 6);
        doc.exit();
        assert_eq!(facts(&doc).painted, 6);

        let (recipe, _) = crate::recipe_of::from_document(&doc);
        assert_eq!(recipe.parts[0].paint.as_deref(), Some("walnut"), "said once, for all six faces");
        assert_eq!(recipe.parts[0].material, None, "it is painted walnut, not made of walnut");
        assert!(recipe.parts[0].shape.is_none(), "and is still written as a box");
        assert_eq!(differences(&doc, &recipe), Vec::<String>::new());

        // And a board that really is made of walnut comes back that way, not painted.
        let mut made = Document::default();
        let plank = board_at(&mut made, 0.0, 24.0);
        let walnut = made.edit_scene(|scene, _| scene.add_material(Material::new("Walnut", [90, 60, 40], MaterialKind::SolidWood, true)));
        assert_eq!(made.paint(&[Entity::Instance(plank)], Some(walnut)), 1);
        assert_eq!(facts(&made).painted, 0, "nothing is painted face by face");
        let (recipe, _) = crate::recipe_of::from_document(&made);
        assert_eq!(recipe.parts[0].material.as_deref(), Some("walnut"));
        assert_eq!(recipe.parts[0].paint, None);
        assert_eq!(differences(&made, &recipe), Vec::<String>::new());
    }

    /// A line *through* a board, which the size can't see: it reaches past nothing, so the
    /// drawing is exactly as big with it as without, and for want of a count of its own it
    /// would have gone with no number moving. `Componente#9` of an imported deck, a two-light
    /// window, is this: two of its 26 vertices on no face.
    #[test]
    fn a_line_through_a_board_is_counted_because_no_other_number_moves_when_it_goes() {
        let mut doc = Document::default();
        board_at(&mut doc, 0.0, 24.0);
        let board = doc.scene().root.instances().next().expect("a board").0;
        let definition = doc.scene().root.instance(board).expect("placed").definition;
        // Well inside the board's own box, so nothing about its size changes.
        doc.edit_scene(|scene, _| {
            let model = &mut scene.definition_mut(definition).expect("live").container.model;
            let (a, b) = (model.add_vertex(DVec3::new(2.0, 1.0, 0.25)), model.add_vertex(DVec3::new(20.0, 3.0, 0.25)));
            model.add_edge(a, b);
        });
        let before = facts(&doc);
        assert_eq!(before.lines, 1, "the one line");

        let (recipe, notes) = crate::recipe_of::from_document(&doc);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(recipe.parts[0].lines.len(), 1, "written on the part, in the part's own frame");
        assert_eq!(differences(&doc, &recipe), Vec::<String>::new());
        let built = crate::recipe::build(&recipe).expect("it builds");
        assert_eq!(facts(&built).lines, 1, "and it is still there");

        // What the count is for: take it out of the recipe and every other number holds, so
        // only the count says the drawing came back poorer.
        let mut without = recipe.clone();
        without.parts[0].lines.clear();
        let bare = crate::recipe::build(&without).expect("it builds");
        let after = facts(&bare);
        assert_eq!((after.size, after.parts, after.faces), (before.size, before.parts, before.faces), "nothing else moved");
        assert_eq!(compare(&before, &after), ["one line with no face on it comes back missing"]);
    }

    /// The back yard's shape: bare lines reaching past everything with faces. They used to be
    /// left out, and this measured what that cost -- 40" of reach, which is how the loss was
    /// found. They are carried now, so the same drawing has to come back whole.
    #[test]
    fn edges_with_no_faces_come_back_with_the_reach_they_give_the_drawing() {
        let mut doc = Document::default();
        board_at(&mut doc, 0.0, 24.0);
        doc.edit(|m| {
            m.add_line(DVec3::new(30.0, 0.0, 0.0), DVec3::new(30.0, 0.0, -40.0));
        });
        let deep: Vec<Entity> = doc
            .view()
            .model()
            .edges()
            .filter(|(_, e)| doc.view().model().vertex(e.a).z < -1.0 || doc.view().model().vertex(e.b).z < -1.0)
            .map(|(id, _)| Entity::Edge(id))
            .collect();
        assert_eq!(deep.len(), 1, "the one line that goes down");
        doc.selection_mut().extend(deep);
        let group = doc.group_selection(crate::scene::DefinitionKind::Group).expect("grouped");
        doc.rename_instance(group, "Setting out");
        let tall = facts(&doc).size.z;
        assert!(tall > 40.0, "the line is what makes it deep: {tall}");

        let (recipe, notes) = crate::recipe_of::from_document(&doc);
        assert!(notes.is_empty(), "nothing is left behind: {notes:?}");
        // The line reaches out along red as well as down along blue, and both come back: the
        // drawing is measured by every way it could come back smaller, not by its worst.
        assert_eq!(differences(&doc, &recipe), Vec::<String>::new());
        let built = crate::recipe::build(&recipe).expect("it builds");
        assert_eq!(facts(&built).size.z, tall, "the line still reaches as deep");
    }

    #[test]
    fn a_drawing_that_comes_back_shorter_says_by_how_much_and_which_way() {
        let before = Facts { size: DVec3::new(12.0, 377.0, 40.0), parts: 886, painted: 0, faces: 0, objects: 0, guides: 33, lines: 0 };
        let after = Facts { size: DVec3::new(12.0, 377.0 - 8.625, 40.0), parts: 656, painted: 0, faces: 0, objects: 0, guides: 33, lines: 0 };
        let said = compare(&before, &after);
        assert_eq!(said.len(), 2, "{said:?}");
        assert_eq!(said[0], "it comes back 8 5/8\" shorter along green (368 3/8\" where the drawing is 377\")");
        assert_eq!(said[1], "the cut list comes back with 656 parts instead of 886");
    }

    /// Guides change no size and no part count -- the deck's 33 of them are not in its bounds --
    /// so they are counted in their own right or nothing would notice them going.
    #[test]
    fn the_marks_on_a_drawing_are_counted_because_no_other_number_moves_when_they_go() {
        let before = Facts { size: DVec3::new(12.0, 377.0, 40.0), parts: 886, painted: 0, faces: 0, objects: 0, guides: 33, lines: 0 };
        let after = Facts { guides: 0, ..before };
        assert_eq!(compare(&before, &after), ["33 guides, dimensions and pieces of text come back missing"]);
    }

    #[test]
    fn a_sixty_fourth_is_near_enough_to_say_nothing() {
        let before = Facts { size: DVec3::new(12.0, 24.0, 1.0), parts: 1, painted: 0, faces: 0, objects: 0, guides: 0, lines: 0 };
        let after = Facts { size: DVec3::new(12.0, 24.0 + CLOSE / 2.0, 1.0), ..before };
        assert_eq!(compare(&before, &after), Vec::<String>::new());
    }

    #[test]
    fn a_recipe_that_wont_build_is_a_difference_of_its_own() {
        let doc = Document::default();
        let recipe = crate::recipe::Recipe { units: Some("furlongs".into()), ..Default::default() };
        let said = differences(&doc, &recipe);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("building its recipe again doesn't work"), "{said:?}");
    }
}
