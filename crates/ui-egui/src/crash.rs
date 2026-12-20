//! Crash reports. A panic hook saves what happened ([`Crash`]: the message with paths and the
//! user's name taken out, where in the code, the calls that led there, the version) to
//! WoodSketch's settings folder; the next start finds it and offers to report it (Help > Report a
//! Problem, filled in).

use std::path::{Path, PathBuf};

use woodsketch_doc::feedback::{Crash, own_frames, scrub, source_location};

const FILE: &str = "crash.txt";
/// Written while the app is running and taken away when it stops properly; see [`running`].
const RUNNING: &str = "running.txt";
/// A [`RUNNING`] note that was still there when the next run started, so the run it belonged to
/// never said goodbye.
const STOPPED: &str = "stopped.txt";
/// At most this many calls are kept.
const FRAMES: usize = 12;

/// Save any panic into `dir`, after the usual message.
pub fn install(dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let payload = info.payload();
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".to_owned());
        let location = info.location().map_or_else(|| "unknown".to_owned(), |l| source_location(l.file(), l.line(), l.column()));
        // The calls that led there, WoodSketch's own (function names; line numbers too where the
        // build has them).
        let frames = own_frames(&std::backtrace::Backtrace::force_capture().to_string(), FRAMES);
        let (home, user) = private();
        let crash = Crash { message: scrub(&message, home.as_deref(), user.as_deref()), location, frames, version: crate::updates::VERSION.to_owned() };
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(FILE), crash.to_text());
        // A panic from the graphics stack is the backend going wrong, and it was the one way of
        // going wrong that the fall-back counted for nothing: a lost device is unwrapped inside
        // `wgpu-core` and never reaches the card's own error handler, so the run drew its frames,
        // nothing was written down, and the machine met the same crash on every launch (#35).
        crate::graphics::crashed(&dir, &crash.location, &crash.message);
    }));
}

/// The crash the last session left in `dir`, if any. It stays until [`clear`].
pub fn left(dir: &Path) -> Option<Crash> {
    Crash::from_text(&std::fs::read_to_string(dir.join(FILE)).ok()?)
}

/// Forget it (reported, or not wanted).
pub fn clear(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(FILE));
    // A panic explains the run that ended, so the note left over from it has nothing to add.
    let _ = std::fs::remove_file(dir.join(STOPPED));
}

/// Note that this version is running, so the next start can tell whether it ever stopped properly.
/// Called once at the start of a run, before the window opens. A note left over from the last run
/// is set aside as [`STOPPED`] first -- that it is still there is the whole of the evidence, and
/// moving it keeps this run's own note from being read as it.
///
/// The panic hook above covers a Rust panic, and nothing else: a graphics driver that takes the
/// process down with it, running out of memory, and a stack overflow all end the program
/// somewhere no Rust code of ours will run again, and they are exactly the failures that leave a
/// reader with nothing to send. Catching those where they happen means a signal or exception
/// handler, which cannot be written without `unsafe`, forbidden across this workspace. What needs
/// no handler at all is noticing, next time, that the last run never said goodbye.
///
/// It is a guess, and an honest one: a machine switched off at the wall and an app ended from Task
/// Manager look the same as a driver taking it down. So what is offered says only that it stopped
/// without saying why, and the report carries the graphics card and driver, which is usually the
/// answer.
pub fn running(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let left_behind = std::fs::rename(dir.join(RUNNING), dir.join(STOPPED)).is_ok();
    // A note that was still there belongs to a run that never said goodbye, and this is the first
    // moment anything is in a position to know that -- which makes it the only place the graphics
    // note can be marked, since `graphics::plan` reads that note to pick this run's backend a few
    // statements later in `main`.
    //
    // Not where the run panicked, though: the hook has already written what happened and
    // `graphics::crashed` has already judged it, and calling that a stop with no reason would be
    // writing down something untrue. An older crash nobody answered leaves the same trace and
    // costs a real quiet stop its mark, which is the harmless direction to be wrong in: the cost
    // is a strike not written, not one written for the wrong reason.
    if left_behind
        && !dir.join(FILE).exists()
        && let Ok(version) = std::fs::read_to_string(dir.join(STOPPED))
    {
        crate::graphics::stopped_quietly(dir, &version);
    }
    // The version is kept in the note rather than assumed at the next start, which may be a
    // different one: a package manager can replace the app between runs.
    let _ = std::fs::write(dir.join(RUNNING), crate::updates::VERSION);
}

/// Note that this run ended the way it was meant to. Called when the window has closed, and
/// before an update restarts the app, which would otherwise look like a stop with no reason.
pub fn ended(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(RUNNING));
}

/// A run that stopped leaving no reason, as a crash to offer.
///
/// `None` when the last run ended properly, and `None` when it panicked: a panic says far more
/// about itself, and [`left`] offers that instead. The note is taken away as it is read, so a
/// stop is offered once however it is answered.
pub fn stopped(dir: &Path) -> Option<Crash> {
    let version = std::fs::read_to_string(dir.join(STOPPED)).ok()?;
    let _ = std::fs::remove_file(dir.join(STOPPED));
    if dir.join(FILE).exists() {
        return None;
    }
    // No location and no calls: that there are none is the whole report, and what makes the
    // window say so rather than promise a place in the code.
    //
    // The message does carry what the run that died was doing, where it left a note
    // (`graphics::before`): the backend it was drawing with, how many frames it got through, and
    // anything the card had said. Without it, "it stopped" reads the same whether it fell over
    // during startup or ran for an hour first, which are different bugs -- and where the backend
    // fall-back didn't fire, the report said nothing about the graphics at all. It goes on its
    // own line, because `Crash::title` names the issue from the first one and these reports
    // should still gather under the one title.
    Some(Crash {
        message: once(&version, crate::graphics::before(dir).as_ref()),
        location: String::new(),
        frames: Vec::new(),
        version: version.trim().to_owned(),
    })
}

/// What a quiet stop can be said to say. `version` is the run that died, which the report's own
/// version line already carries, so it is only used to tell that run's note from an older one
/// left by a version that has since been updated.
fn once(version: &str, before: Option<&woodsketch_doc::graphics::Tried>) -> String {
    let quiet = "WoodSketch stopped without saying why.";
    let Some(tried) = before.filter(|t| t.version.trim() == version.trim()) else { return quiet.to_owned() };
    let drawing = crate::graphics::said(&tried.backend);
    // The count is a floor rather than a total: it is written down at milestones (`SAVE_AT`), so
    // that keeping it doesn't cost a file write every frame. Saying "at least" is the difference
    // between a report that is useful and one that is wrong.
    let how_far = match tried.frames {
        0 => "never drew a frame, so it went while the graphics were starting up".to_owned(),
        frames => format!("had drawn at least {frames} frame{}", if frames == 1 { "" } else { "s" }),
    };
    let mut said = format!(
        "{quiet}
It was drawing with {drawing} and {how_far}."
    );
    // What the machine itself said about the gap (`graphics::Awake`). Only where it said
    // something: with no answer this line is left out rather than hedged, which is how every
    // report written before the machine was asked still reads.
    match tried.stayed_up {
        Some(true) => said.push_str(
            "
The computer stayed on either side of it, so WoodSketch went down on its own.",
        ),
        Some(false) => said.push_str(
            "
The computer went off at some point since, so this may have been a shutdown rather than a fault.",
        ),
        None => {}
    }
    if let Some(trouble) = &tried.trouble {
        said.push_str(
            "
The card had said: ",
        );
        said.push_str(trouble.trim());
    }
    said
}

/// The home folder and the user's name, to take out of anything reported.
pub fn private() -> (Option<String>, Option<String>) {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).ok();
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).ok();
    (home, user)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_crash_is_found_once_until_cleared() {
        let dir = std::env::temp_dir().join(format!("woodsketch-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left(&dir), None);
        std::fs::create_dir_all(&dir).unwrap();
        let crash = Crash {
            message: "boom".into(),
            location: "crates/doc/src/model.rs:1:1".into(),
            frames: vec!["woodsketch_doc::model::Model::push_pull".into()],
            version: "0.1.47".into(),
        };
        std::fs::write(dir.join(FILE), crash.to_text()).unwrap();
        assert_eq!(left(&dir), Some(crash));
        clear(&dir);
        assert_eq!(left(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A scratch settings folder for one test, cleaned up after.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("woodsketch-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_run_that_ended_properly_is_not_a_crash() {
        let at = Folder::new("ended");
        running(&at.0);
        ended(&at.0);
        // The next run.
        running(&at.0);
        assert_eq!(stopped(&at.0), None, "nothing to report: it closed the way it should");
    }

    /// What the run that died was doing, where it left a note. Three reports of a quiet stop
    /// arrived from Windows machines on Intel integrated graphics (#23, #24, #28), and all three
    /// said the same nothing: whether the app fell over while starting up or ran for an hour
    /// first is the difference between two unrelated bugs, and the report couldn't tell them
    /// apart. The graphics line in a report describes the run *making* it, not the one that died.
    #[test]
    fn a_quiet_stop_says_what_the_run_was_drawing_with_and_how_far_it_got() {
        use woodsketch_doc::graphics::Tried;
        let version = crate::updates::VERSION;

        // Nothing kept aside: the plain report, as before. A run with no note left is the one
        // case this can't improve, and it mustn't invent anything.
        assert_eq!(once(version, None), "WoodSketch stopped without saying why.");

        // It never drew: it went while the graphics were starting up. This is the case the
        // backend fall-back acts on, and the one the reports from Intel integrated graphics look
        // like.
        let never = Tried::starting(woodsketch_doc::graphics::VULKAN, version, None);
        let said = once(version, Some(&never));
        assert_eq!(
            said.lines().next().unwrap(),
            "WoodSketch stopped without saying why.",
            "the first line is the title, so it stays the same for every one of these"
        );
        assert!(said.contains("drawing with Vulkan"), "{said}");
        assert!(said.contains("never drew a frame"), "{said}");

        // Two frames: it got going and then went almost at once.
        let early = Tried { frames: 2, ..Tried::starting(woodsketch_doc::graphics::VULKAN, version, None) };
        assert!(once(version, Some(&early)).contains("at least 2 frames"), "{}", once(version, Some(&early)));

        // A long run, with the card having complained on the way: a different bug entirely. The
        // count is a floor, so it is said as one.
        let late = Tried { frames: 60_000, trouble: Some("Validation Error".to_owned()), ..Tried::starting(woodsketch_doc::graphics::DX12, version, None) };
        let said = once(version, Some(&late));
        assert!(said.contains("drawing with DirectX 12") && said.contains("at least 60000 frames"), "{said}");
        assert!(said.contains("The card had said: Validation Error"), "{said}");

        // A note from some other version isn't this run's: an update between the crash and the
        // next start would otherwise have the report describe a run that isn't the one that died.
        let older = Tried { frames: 40, ..Tried::starting(woodsketch_doc::graphics::VULKAN, "0.1.1", None) };
        assert_eq!(once(version, Some(&older)), "WoodSketch stopped without saying why.");
    }

    /// What the machine said about the gap, where it said anything. This is the sentence that
    /// tells a reader of #44 whether their computer went off underneath the app or not, and the
    /// report had no way to say it before.
    #[test]
    fn a_quiet_stop_says_whether_the_computer_itself_stayed_on() {
        use woodsketch_doc::graphics::Tried;
        let version = crate::updates::VERSION;
        let long = |stayed_up| Tried { frames: 60_000, stayed_up, stopped: true, ..Tried::starting(woodsketch_doc::graphics::DX12, version, None) };

        let said = once(version, Some(&long(Some(true))));
        assert!(said.contains("The computer stayed on either side of it"), "{said}");

        let said = once(version, Some(&long(Some(false))));
        assert!(said.contains("may have been a shutdown"), "{said}");

        // And where the machine wouldn't say, the report says nothing about it rather than
        // hedging: that is how every report written before any of this existed still reads.
        let said = once(version, Some(&long(None)));
        assert!(!said.contains("computer"), "nothing invented where there is no answer: {said}");
        assert_eq!(said.lines().count(), 2, "the title and what it was drawing with, as before: {said}");
    }

    /// End to end over a scratch folder: the note the dying run left is the one the report reads,
    /// through `graphics::plan` having put it aside before this run overwrote it.
    #[test]
    fn the_report_reads_the_note_the_dead_run_left_behind() {
        let at = Folder::new("stopped-graphics");
        // The run that dies: it says it is trying Vulkan, then draws a few frames.
        crate::graphics::trying(Some(&at.0), Some(woodsketch_doc::graphics::VULKAN), &[]);
        let mut record = crate::graphics::Record::new(Some(&at.0), wgpu::Backend::Vulkan);
        for _ in 0..3 {
            record.drew();
        }
        running(&at.0);
        // It goes away without a word. The next run works out what to draw with, which is where
        // the note is put aside, and then overwrites it with its own.
        let _ = crate::graphics::plan(Some(&at.0));
        crate::graphics::trying(Some(&at.0), Some(woodsketch_doc::graphics::DX12), &[]);
        running(&at.0);

        let crash = stopped(&at.0).expect("a stop to report");
        assert!(crash.message.contains("drawing with Vulkan"), "the dead run's backend, not this run's: {}", crash.message);
        assert!(crash.message.contains("at least 2 frames"), "{}", crash.message);
    }

    #[test]
    fn a_run_that_stopped_without_a_word_is_offered_as_one() {
        let at = Folder::new("stopped");
        running(&at.0);
        // No `ended`: the process went away where no code of ours ran again. Then the next run,
        // whose own note must not be mistaken for the one left behind.
        running(&at.0);
        let crash = stopped(&at.0).expect("a stop to report");
        assert_eq!(crash.version, crate::updates::VERSION, "the version that was running, read from the note");
        assert!(crash.location.is_empty() && crash.frames.is_empty(), "there is nothing to say about where, and it mustn't pretend there is");
        assert_eq!(crash.title(), "Crash: WoodSketch stopped without saying why.");
        assert_eq!(stopped(&at.0), None, "offered once, not at every start from now on");
    }

    /// The version comes out of the note, not out of this build: a package manager can replace the
    /// app between the run that died and the one that reports it.
    #[test]
    fn the_version_reported_is_the_one_that_was_running() {
        let at = Folder::new("version");
        std::fs::write(at.0.join(RUNNING), "0.1.50\n").unwrap();
        running(&at.0);
        assert_eq!(stopped(&at.0).expect("a stop").version, "0.1.50");
    }

    /// The whole handover, which is what makes the fall-back act on a quiet stop at all: the run
    /// that dies writes nothing, so the next start has to notice its note, judge it, and mark the
    /// graphics note -- and do all of it before the backend for this run is chosen from that same
    /// note, which is the next thing `main` does.
    #[test]
    fn a_run_that_never_said_goodbye_marks_the_graphics_note_for_the_next_one() {
        use woodsketch_doc::graphics::Tried;
        let at = Folder::new("quiet-handover");
        let version = crate::updates::VERSION;

        // The run that is about to die: on Vulkan, a few seconds of drawing behind it.
        crate::graphics::trying(Some(&at.0), Some(woodsketch_doc::graphics::VULKAN), &[]);
        let drawing = Tried { frames: 600, ..Tried::starting(woodsketch_doc::graphics::VULKAN, version, None) };
        std::fs::write(at.0.join("graphics.txt"), drawing.to_text()).unwrap();
        running(&at.0);
        assert!(!crate::graphics::left_for_test(&at.0).unwrap().stopped, "it is still running; nothing has happened to it");

        // It is killed. The next start finds the note it left and marks what it reads there.
        running(&at.0);
        let marked = crate::graphics::left_for_test(&at.0).expect("the note");
        assert!(marked.stopped && marked.failed(), "the next run should step off this backend");

        // And the stop is still offered as a report, which is the other half of the same note.
        assert_eq!(stopped(&at.0).expect("a stop to report").version, version);
    }

    /// The other half of that handover: the next run is the only thing holding both pairs, so it
    /// is the only thing that can answer whether the machine stayed up, and it writes the answer
    /// into the dead run's note for the choice of backend a few statements later to read.
    ///
    /// The arithmetic is `graphics::Awake`'s own test; this is the wiring, so the pairs are built
    /// from the machine's real one and the answer is the same whatever this machine has been
    /// doing -- a run that started at this very moment stayed up, and one claiming an uptime this
    /// machine has never reached cannot have been this boot at all.
    #[test]
    fn the_next_run_writes_down_whether_the_machine_stayed_up() {
        use woodsketch_doc::graphics::{Awake, Tried};
        let version = crate::updates::VERSION;
        let now = Awake::now().expect("every platform here can say how long it has been up");

        for (awake, expected, what) in [
            (now, Some(true), "a run that started this moment"),
            (Awake { machine: now.machine + 10_000, clock: now.clock }, Some(false), "a run from before a restart"),
        ] {
            let at = Folder::new("quiet-machine");
            let drawing = Tried { frames: 60_000, awake: Some(awake), ..Tried::starting(woodsketch_doc::graphics::DX12, version, None) };
            std::fs::write(at.0.join("graphics.txt"), drawing.to_text()).unwrap();
            running(&at.0);
            // It is killed, and the next start reads what it left.
            running(&at.0);
            let marked = crate::graphics::left_for_test(&at.0).expect("the note");
            assert!(marked.stopped, "{what}: the mark itself");
            assert_eq!(marked.stayed_up, expected, "{what}");
            assert_eq!(marked.failed(), expected == Some(true), "{what}: sixty thousand frames, so only the machine can say");
        }
    }

    /// A panic is not a stop with no reason: the hook has written what happened and
    /// `graphics::crashed` has already judged it, so writing "it stopped" over that would be
    /// recording something untrue about the run.
    #[test]
    fn a_panic_is_not_written_down_as_a_quiet_stop() {
        use woodsketch_doc::graphics::Tried;
        let at = Folder::new("quiet-not-panic");
        let version = crate::updates::VERSION;
        let drawing = Tried { frames: 600, ..Tried::starting(woodsketch_doc::graphics::VULKAN, version, None) };
        std::fs::write(at.0.join("graphics.txt"), drawing.to_text()).unwrap();
        running(&at.0);
        // The run panics: the hook writes the crash, and `main` never reaches `ended`.
        let panicked = Crash {
            message: "index out of bounds".into(),
            location: "crates/doc/src/model.rs:12:5".into(),
            frames: vec!["woodsketch_doc::model::Model::face".into()],
            version: version.to_owned(),
        };
        std::fs::write(at.0.join(FILE), panicked.to_text()).unwrap();
        running(&at.0);
        assert!(!crate::graphics::left_for_test(&at.0).unwrap().stopped, "the panic is the report, and it says far more");
    }

    #[test]
    fn a_panic_is_reported_as_a_panic_rather_than_as_a_silent_stop() {
        let at = Folder::new("panicked");
        // The run that panicked, then the one that finds what it left.
        running(&at.0);
        running(&at.0);
        let panicked = Crash {
            message: "index out of bounds".into(),
            location: "crates/doc/src/model.rs:12:5".into(),
            frames: vec!["woodsketch_doc::model::Model::face".into()],
            version: crate::updates::VERSION.to_owned(),
        };
        std::fs::write(at.0.join(FILE), panicked.to_text()).unwrap();
        assert_eq!(stopped(&at.0), None, "the panic says far more, and `left` offers that");
        assert_eq!(left(&at.0), Some(panicked));
        // Reporting it clears both, so the panic isn't followed by a silent stop next time.
        clear(&at.0);
        assert_eq!(left(&at.0), None);
        assert_eq!(stopped(&at.0), None);
    }
}
