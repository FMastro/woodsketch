//! Which tag folders each drawing was left folded, kept with the app's settings.
//!
//! The shape of the tree is kept in the drawing as well (`Tag::closed`), which is what carries it
//! to another machine or another person. What this adds is surviving **without a save**: folding
//! is deliberately not an edit, so nothing marks the drawing changed, nothing asks to save it on
//! the way out, and the folds somebody had just set up were gone the next time they opened a
//! drawing they hadn't otherwise touched -- which is the one thing folding is for (reported from
//! the app). The drawing's own folds are the shape it arrives in and this is laid over them,
//! being the more recent answer.
//!
//! Folders are named by their place in the tree (`Document::closed_folders`) rather than by id,
//! so the note still means the same folders after the file has been edited somewhere else.

use std::path::{Path, PathBuf};

/// How many drawings to remember the shape of. Beyond that the one looked at longest ago is
/// forgotten: it is the shape of a panel, and a list that only ever grew would be settings
/// nobody can clear out.
const MOST: usize = 100;

/// The drawings this machine has folded, the most recently seen first.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Folds(Vec<Drawing>);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Drawing {
    path: PathBuf,
    closed: Vec<String>,
}

impl Folds {
    /// The folders that were folded shut when this drawing was last looked at here, if it was.
    pub fn closed_in(&self, path: &Path) -> Option<Vec<String>> {
        let path = same(path);
        self.0.iter().find(|drawing| drawing.path == path).map(|drawing| drawing.closed.clone())
    }

    /// Write down the shape this drawing's tag tree is in now.
    pub fn remember(&mut self, path: &Path, closed: Vec<String>) {
        let path = same(path);
        self.0.retain(|drawing| drawing.path != path);
        self.0.insert(0, Drawing { path, closed });
        self.0.truncate(MOST);
    }
}

/// One drawing reached two ways is one drawing, as the recent list reckons it.
fn same(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_remembered_by_itself_and_the_newest_answer_wins() {
        let mut folds = Folds::default();
        let table = Path::new("D:/drawings/table.woodsketch");
        let chair = Path::new("D:/drawings/chair.woodsketch");
        assert_eq!(folds.closed_in(table), None, "nothing known about it yet");

        folds.remember(table, vec!["Shell".to_owned(), "Shell / Roof".to_owned()]);
        folds.remember(chair, vec![]);
        assert_eq!(folds.closed_in(table).unwrap(), ["Shell", "Shell / Roof"]);
        assert_eq!(folds.closed_in(chair).unwrap(), [] as [String; 0], "opened every folder, and that is an answer too");

        folds.remember(table, vec!["Shell".to_owned()]);
        assert_eq!(folds.closed_in(table).unwrap(), ["Shell"], "the shape it was left in last");
        assert_eq!(folds.0.len(), 2, "and still one note per drawing");
    }

    #[test]
    fn the_list_forgets_the_drawing_looked_at_longest_ago() {
        let mut folds = Folds::default();
        for i in 0..MOST + 10 {
            folds.remember(&PathBuf::from(format!("D:/drawings/{i}.woodsketch")), vec![format!("Folder {i}")]);
        }
        assert_eq!(folds.0.len(), MOST);
        let newest = PathBuf::from(format!("D:/drawings/{}.woodsketch", MOST + 9));
        assert!(folds.closed_in(&newest).is_some(), "the one just looked at is kept");
        assert!(folds.closed_in(Path::new("D:/drawings/0.woodsketch")).is_none(), "the oldest is forgotten");
    }
}
