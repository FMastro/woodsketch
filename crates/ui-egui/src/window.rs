//! How big the window opens: the size it was left at last time.
//!
//! It is kept in its own small file beside the crash note and the graphics note rather than in
//! the settings eframe writes, because the window's size is needed *before* the app exists --
//! `NativeOptions` is built in `main`, and the settings are only opened when the app is created.
//!
//! **Only the size, and only when the window isn't maximized.** A size goes into the window as
//! it is created and nothing sees it happen; a position or a maximize is applied to the window
//! *after* it exists, and on Windows either of those shows it, which is what made the window
//! flash two or three times before the app appeared (see `WoodSketchApp::ui`). So where the
//! window lands is Windows' business, and nothing here ever maximizes it: that is left to
//! whoever is using it.

use std::path::Path;

/// The file, beside the autosaves.
const FILE: &str = "window.txt";

/// The first run's size, before anything has been left anywhere. Big enough to model in;
/// eframe clamps it to the monitor, so it is never bigger than the screen.
pub const AT_FIRST: [f32; 2] = [1600.0, 1000.0];

/// The smallest window worth reopening at: the window's own minimum, which is what it can
/// legitimately have been left at.
const SMALLEST: [f32; 2] = [640.0, 400.0];
/// Nothing beyond this is a window someone left; it is a garbled file or a monitor that has
/// since gone away.
const BIGGEST: f32 = 16_000.0;

/// How big to open, from the note `dir` holds: the size the window was last left at, or
/// [`AT_FIRST`].
pub fn opening_size(dir: Option<&Path>) -> [f32; 2] {
    dir.and_then(|dir| std::fs::read_to_string(dir.join(FILE)).ok()).and_then(|text| parse(&text)).unwrap_or(AT_FIRST)
}

/// Write down how big the window is now, for the next run.
pub fn remember(dir: Option<&Path>, size: [f32; 2]) {
    let Some(dir) = dir else { return };
    if parse(&written(size)).is_some() {
        let _ = std::fs::write(dir.join(FILE), written(size));
    }
}

fn written(size: [f32; 2]) -> String {
    format!("{} {}\n", size[0].round(), size[1].round())
}

/// `width height`, in points. Anything else, or a size no window could sensibly open at, is
/// read as nothing: the default is a better answer than a window nobody can use.
fn parse(text: &str) -> Option<[f32; 2]> {
    // A byte-order mark, where somebody has edited the file with a Windows editor: it is two
    // numbers in a text file, and `1600` with a mark in front of it is not a number.
    let mut numbers = text.trim_start_matches('\u{feff}').split_whitespace().map(str::parse::<f32>);
    let (w, h) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    let sane = |v: f32, least: f32| v.is_finite() && (least..=BIGGEST).contains(&v);
    (sane(w, SMALLEST[0]) && sane(h, SMALLEST[1])).then_some([w, h])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_opens_at_the_size_it_was_left() {
        let dir = std::env::temp_dir().join(format!("woodsketch-window-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(opening_size(Some(&dir)), AT_FIRST, "nothing written yet: the first run's size");
        remember(Some(&dir), [1234.4, 789.6]);
        assert_eq!(opening_size(Some(&dir)), [1234.0, 790.0], "to the nearest point");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_size_nobody_could_use_is_read_as_nothing() {
        for text in ["", "wide and tall", "1600", "0 0", "320 240", "4e30 4e30", "-1600 -1000", "NaN NaN"] {
            assert_eq!(parse(text), None, "{text:?} is not a window");
        }
        assert_eq!(parse("1600 1000"), Some([1600.0, 1000.0]));
        assert_eq!(parse(" 640 400 \n"), Some([640.0, 400.0]), "the smallest the window itself allows");
        assert_eq!(parse("\u{feff}1600 1000"), Some([1600.0, 1000.0]), "even from an editor that writes a byte-order mark");
    }

    #[test]
    fn nothing_is_written_where_there_is_nowhere_to_write_it() {
        remember(None, [1600.0, 1000.0]);
    }

    #[test]
    fn a_size_that_couldnt_be_read_back_is_never_written() {
        let dir = std::env::temp_dir().join(format!("woodsketch-window-odd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        remember(Some(&dir), [1600.0, 1000.0]);
        remember(Some(&dir), [f32::NAN, 10.0]);
        assert_eq!(opening_size(Some(&dir)), [1600.0, 1000.0], "the last sensible size is still there");
        std::fs::remove_dir_all(&dir).ok();
    }
}
