//! The log the app leaves behind, and the part of it a problem report can carry.
//!
//! A release build on Windows is `windows_subsystem = "windows"` and has no console, so
//! `env_logger`'s stderr goes nowhere at all. Everything written with `log::` was therefore
//! thrown away the moment it was written -- including the one line that says what actually went
//! wrong. `gpu::Trouble` logs the whole of what the card said and keeps only its first line for
//! the screen, so a report of a graphics fault read `Last error shown: ... Validation Error` and
//! stopped there, with the backend detail under it gone (#32). This is the third thing lost that
//! way, after the graphics line that said `(Vulkan, ? ?)` (#13) and the `.pdb` that `vpk pack`
//! excluded, which made every backtrace frame `<unknown>`. The rule each of them teaches is the
//! same: **what survives is only what reached the disk.**
//!
//! So the log goes to a file beside the crash note and the graphics note, and is rolled over the
//! way those are: `log.txt` is the run under way and `log-before.txt` the one before it, because
//! the run that has something worth reading is usually the run that has already ended.
//!
//! A report carries the warnings and errors out of it, never the whole thing. A report is
//! published -- the relay opens a public issue -- and `info` from wgpu, winit and egui names
//! files, adapters and window geometry that nobody asked to share. What is carried is scrubbed
//! by [`crate::feedback::scrub`] like everything else in a report.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The run under way.
pub const FILE: &str = "log.txt";

/// The run before it, kept because a run that ends badly cannot write its own report.
pub const BEFORE: &str = "log-before.txt";

/// How much of a log to keep. Enough to hold a session's warnings and the lines around a fault,
/// small enough that nobody's settings folder grows without end: these are plain text and a
/// chatty frame loop can write a great deal of it.
pub const MOST: usize = 256 * 1024;

/// How many lines of warning a report carries. A fault usually says what it is in one or two;
/// past this it is a driver repeating itself every frame, which says nothing more.
pub const LINES: usize = 40;

/// Where the two files live.
pub fn paths(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join(FILE), dir.join(BEFORE))
}

/// Put the last run's log aside and begin a new one. Called once, before anything is logged.
///
/// A failure here is not worth saying anything about: it is the log, and an app that won't start
/// because it couldn't move its log would be a poor trade for what the log is worth.
pub fn roll(dir: &Path) {
    let (now, before) = paths(dir);
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::remove_file(&before);
    let _ = std::fs::rename(&now, &before);
}

/// `text` cut to its last `most` bytes, on a line boundary, so a long run keeps its recent
/// history rather than its oldest. The cut is marked, because a log that silently begins in the
/// middle of a sentence reads like a corrupt file.
pub fn trim_to(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    let from = text.len() - most;
    let start = text[from..].find('\n').map_or(text.len(), |i| from + i + 1);
    format!("[earlier lines dropped]\n{}", &text[start..])
}

/// The level `line` was logged at, where it says. Read by looking for the word rather than by
/// counting fields: `env_logger` writes `[<time> ERROR <target>] ...` and the time is the first
/// thing on the line, so taking the first field is taking the timestamp -- which is what this
/// did at first, and it answered "not a warning" for every line in the file.
fn level_of(line: &str) -> Option<&str> {
    line.split(|c: char| !c.is_ascii_alphabetic()).find(|w| matches!(*w, "ERROR" | "WARN" | "INFO" | "DEBUG" | "TRACE"))
}

/// Whether a line is one a report should carry: a warning or an error, and the indented lines
/// under one -- a wgpu validation error runs to several, and its first line is the part that was
/// never the problem.
fn worth_keeping(line: &str, under_one: bool) -> bool {
    match level_of(line) {
        Some("ERROR" | "WARN") => true,
        Some(_) => false,
        // No level of its own: a continuation, kept only while the line above it was kept.
        None => under_one && line.starts_with(char::is_whitespace),
    }
}

/// The warnings and errors in `text`, newest last, at most [`LINES`] of them.
pub fn worth_reporting(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut under_one = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            under_one = false;
            continue;
        }
        if worth_keeping(line, under_one) {
            under_one = true;
            out.push(line.trim_end().to_owned());
        } else {
            under_one = false;
        }
    }
    if out.len() > LINES {
        let cut = out.len() - LINES;
        out = out.split_off(cut);
        out.insert(0, format!("[{cut} earlier warnings dropped]"));
    }
    out
}

/// The part of a run's log that a report carries, already scrubbed. `which` picks the run: the
/// one under way, or the one before it where a crash is being reported at the next start.
pub fn for_report(dir: &Path, previous: bool, home: Option<&str>, user: Option<&str>) -> Option<String> {
    let (now, before) = paths(dir);
    let text = std::fs::read_to_string(if previous { before } else { now }).ok()?;
    let lines = worth_reporting(&text);
    if lines.is_empty() {
        return None;
    }
    let mut s = String::new();
    for line in lines {
        let _ = writeln!(s, "  {}", crate::feedback::scrub(&line, home, user));
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The case this was written for: what the card said, under the headline that said nothing.
    #[test]
    fn a_validation_error_is_carried_whole_rather_than_its_first_line() {
        let log = concat!(
            "[2026-12-05T13:58:02Z INFO  woodsketch] drawing with vulkan\n",
            "[2026-12-05T13:58:02Z DEBUG wgpu_core::device] created buffer\n",
            "[2026-12-05T14:00:11Z ERROR woodsketch_ui_egui::gpu] the graphics card reported: Validation Error\n",
            "    Caused by:\n",
            "      In Device::create_bind_group, label = 'picture'\n",
            "        Buffer binding size 0 is less than minimum 16\n",
            "\n",
            "[2026-12-05T14:00:12Z INFO  woodsketch] carrying on\n",
        );
        let kept = worth_reporting(log);
        assert_eq!(kept.len(), 4, "the error and the three lines under it: {kept:?}");
        assert!(kept[0].contains("Validation Error"));
        assert!(kept[3].contains("less than minimum 16"), "the line that says what was wrong");
        assert!(!kept.iter().any(|l| l.contains("created buffer")), "no debug chatter");
        assert!(!kept.iter().any(|l| l.contains("carrying on")), "no info after it");
    }

    #[test]
    fn warnings_are_carried_and_nothing_quieter_is() {
        let log = "[.. INFO  a] one\n[.. WARN  b] two\n[.. DEBUG c] three\n[.. ERROR d] four\n[.. TRACE e] five\n";
        let kept = worth_reporting(log);
        assert_eq!(kept.len(), 2);
        assert!(kept[0].contains("two") && kept[1].contains("four"));
    }

    /// A driver that fails every frame would otherwise send a report of nothing else.
    #[test]
    fn a_log_full_of_the_same_warning_is_cut_to_the_last_forty_and_says_so() {
        let log = (0..100).map(|i| format!("[.. WARN x] number {i}\n")).collect::<String>();
        let kept = worth_reporting(&log);
        assert_eq!(kept.len(), LINES + 1, "forty and the line saying what was dropped");
        assert_eq!(kept[0], "[60 earlier warnings dropped]");
        assert!(kept[1].contains("number 60"), "the oldest kept");
        assert!(kept[LINES].contains("number 99"), "the newest kept");
    }

    #[test]
    fn nothing_worth_reporting_is_nothing_rather_than_an_empty_block() {
        assert!(worth_reporting("[.. INFO a] quiet\n").is_empty());
        assert!(worth_reporting("").is_empty());
    }

    /// A long run keeps its recent history, not its oldest, and the cut is whole lines.
    #[test]
    fn trimming_keeps_the_end_and_says_that_it_cut() {
        let text = (0..1000).map(|i| format!("line {i}\n")).collect::<String>();
        let cut = trim_to(&text, 200);
        assert!(cut.starts_with("[earlier lines dropped]\n"));
        assert!(cut.ends_with("line 999\n"));
        assert!(cut.len() < 260, "about the size asked for, not the whole: {}", cut.len());
        for line in cut.lines().skip(1) {
            assert!(line.starts_with("line "), "cut on a line boundary, not mid-word: {line:?}");
        }
        let short = "one\ntwo\n";
        assert_eq!(trim_to(short, 200), short, "nothing to cut");
    }

    /// A report must not carry the file paths a log is full of.
    #[test]
    fn what_a_report_carries_is_scrubbed() {
        let dir = std::env::temp_dir().join(format!("woodsketch-logbook-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        std::fs::write(dir.join(FILE), "[.. ERROR a] couldn't open C:\\Users\\someone\\Drawings\\secret.woodsketch\n").expect("written");
        let carried = for_report(&dir, false, Some("C:\\Users\\someone"), Some("someone")).expect("something to carry");
        assert!(carried.contains("[path]"), "the path is taken out: {carried}");
        assert!(!carried.contains("secret"), "including the file's name: {carried}");
        assert!(!carried.contains("someone"), "and the user's: {carried}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Rolling over keeps the run that ended, which is the one worth reading.
    #[test]
    fn the_run_before_is_kept_and_the_one_before_that_is_not() {
        let dir = std::env::temp_dir().join(format!("woodsketch-roll-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let (now, before) = paths(&dir);
        std::fs::write(&now, "first run\n").expect("written");
        roll(&dir);
        assert_eq!(std::fs::read_to_string(&before).expect("kept"), "first run\n");
        assert!(!now.exists(), "a fresh run starts with no log");
        std::fs::write(&now, "second run\n").expect("written");
        roll(&dir);
        assert_eq!(std::fs::read_to_string(&before).expect("kept"), "second run\n", "the newest ended run");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
