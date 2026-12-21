//! Choosing the graphics backend: the list worth trying on this computer, the note the last run
//! left in the settings folder, and the plumbing that pins eframe to one backend.
//!
//! The rule for which one to start on is [`woodsketch_doc::graphics`], where it can be tested
//! without a graphics card. This is the part that has to touch the machine.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use woodsketch_doc::graphics::said;
use woodsketch_doc::graphics::{self as rule, Tried};

/// Beside the crash report and the autosaves.
const FILE: &str = "graphics.txt";
/// The note the run *before* this one left, kept aside for a crash report to read.
///
/// A run that stops without a panic leaves only `crash::running`'s note, which says nothing about
/// what it was doing -- and the report's own graphics line describes the run making the report,
/// not the one that died. What the dead run was doing is in [`FILE`]: its backend and how many
/// frames it got through. But [`trying`] overwrites that before the window opens, and may do it
/// more than once in a run as backends are tried in turn, so by the time a report is made it is
/// gone. [`plan`] is the one place and the one moment it is still there, so that is where this is
/// written. Copied rather than renamed: if the process dies between the two, `FILE` has to still
/// be there or the next run loses the fall-back that this whole arrangement exists for.
const BEFORE: &str = "graphics-before.txt";

/// The backends worth trying here, best first.
///
/// Vulkan stays first on Windows and Linux, so nothing changes for a machine where it works --
/// which is the great majority, and all of them until one proves otherwise. macOS has one answer
/// and no fall-back: Metal is Apple's own, and wgpu's Vulkan there needs a MoltenVK we don't ship.
pub fn order() -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        &[rule::METAL]
    } else if cfg!(target_os = "windows") {
        &[rule::VULKAN, rule::DX12, rule::GL]
    } else {
        &[rule::VULKAN, rule::GL]
    }
}

/// What to try this run, in order. An attempt of `None` is "whatever wgpu picks", which is what
/// `WGPU_BACKEND` asks for.
pub struct Plan {
    /// Never empty: the first that starts wins, the rest are there in case it can't.
    pub attempts: Vec<Option<&'static str>>,
    /// A backend being left behind, to say so rather than change in silence.
    pub after: Option<String>,
    /// How often each backend has gone wrong, carried forward so that the retry a new version
    /// buys is one retry and not one per release (#32).
    pub strikes: Vec<(String, u32)>,
}

/// Which backend to draw with, from the note the last run left in `dir`.
pub fn plan(dir: Option<&Path>) -> Plan {
    // Someone who names a backend has said the last word: wgpu reads `WGPU_BACKEND` itself, so
    // the way to honor it is to leave the options alone. Nothing is written down either -- a
    // backend asked for by hand shouldn't decide what the next run does.
    if let Some(asked) = asked_for() {
        log::info!("drawing with {asked}, as WGPU_BACKEND asks");
        return Plan { attempts: vec![None], after: None, strikes: Vec::new() };
    }
    let last = dir.and_then(left);
    if let Some(dir) = dir {
        keep(dir, last.as_ref());
    }
    let strikes = Tried::carried(last.as_ref());
    let start = rule::start(order(), last.as_ref(), crate::updates::VERSION);
    for (backend, count) in &strikes {
        if *count >= rule::ENOUGH {
            log::warn!("not offering {} again: it has gone wrong {count} times", rule::said(backend));
        }
    }
    if let Some(failed) = &start.after {
        log::warn!("{} went wrong last time; drawing with {} instead", rule::said(failed), rule::said(start.order[0]));
    }
    Plan { attempts: start.order.into_iter().map(Some).collect(), after: start.after, strikes }
}

/// Draw with `backend`, where one was chosen. eframe would otherwise take whichever wgpu likes,
/// which is Vulkan on Windows whenever a driver claims to offer it (#13).
pub fn draw_with(options: &mut eframe::NativeOptions, backend: Option<&str>) {
    let Some(backends) = backend.and_then(backends) else { return };
    if let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = backends;
    }
}

fn backends(backend: &str) -> Option<wgpu::Backends> {
    Some(match backend {
        rule::VULKAN => wgpu::Backends::VULKAN,
        rule::DX12 => wgpu::Backends::DX12,
        rule::METAL => wgpu::Backends::METAL,
        rule::GL => wgpu::Backends::GL,
        _ => return None,
    })
}

/// The note the last run left in `dir`.
fn left(dir: &Path) -> Option<Tried> {
    Tried::from_text(&std::fs::read_to_string(dir.join(FILE)).ok()?)
}

/// Put the last run's note aside under [`BEFORE`], before this run overwrites it. Where there
/// was none (a first run, or a settings folder just cleared), any note still lying there is taken
/// away rather than left to be read as the last run's.
fn keep(dir: &Path, last: Option<&Tried>) {
    match last {
        Some(tried) => {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(dir.join(BEFORE), tried.to_text());
        }
        None => {
            let _ = std::fs::remove_file(dir.join(BEFORE));
        }
    }
}

/// What the run before this one was drawing with, and how far it got. For a crash report about a
/// run that stopped without saying why: see [`BEFORE`].
pub fn before(dir: &Path) -> Option<Tried> {
    Tried::from_text(&std::fs::read_to_string(dir.join(BEFORE)).ok()?)
}

/// What `WGPU_BACKEND` says, if it says anything.
fn asked_for() -> Option<String> {
    std::env::var("WGPU_BACKEND").ok().map(|asked| asked.trim().to_owned()).filter(|asked| !asked.is_empty())
}

/// Write down that a run is about to try `backend`, before it does.
///
/// It has to be written before the window opens, not after: a driver that takes the process down
/// while wgpu is starting it leaves nothing behind to learn from, and the next run would try the
/// same backend and die the same way. [`Record`] writes it again with the backend that actually
/// started.
pub fn trying(dir: Option<&Path>, backend: Option<&str>, strikes: &[(String, u32)]) {
    if let (Some(dir), Some(backend)) = (dir, backend) {
        let note = Tried { strikes: strikes.to_vec(), ..Tried::starting(backend, crate::updates::VERSION, rule::Awake::now()) };
        write(dir, &note);
    }
}

fn write(dir: &Path, tried: &Tried) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(FILE), tried.to_text());
}

/// Write down that the graphics stack took this run down with a panic, so the next run starts on
/// another backend instead of meeting the same crash (#35). Does nothing for a panic that is not
/// the graphics stack's: see [`rule::took_us_down`].
///
/// Called from the panic hook, which is why the note is read off the disk rather than taken from
/// the [`Record`] that owns it. The hook is installed in `main` before there is a window to have
/// a `Record` at all, it runs on whichever thread panicked, and it has to work whether or not the
/// graphics ever got as far as starting. The same reasoning as [`Note`]: the app has no next pass
/// to write this on, so it is written here and now.
pub fn crashed(dir: &Path, where_it_happened: &str, message: &str) {
    // A backend asked for by hand shouldn't decide what the next run does -- and the note on disk
    // belongs to some earlier run, since nothing writes one when `WGPU_BACKEND` is set.
    if asked_for().is_some() || !rule::took_us_down(where_it_happened) {
        return;
    }
    let Some(mut note) = left(dir) else { return };
    // Only this run's own note. A panic this early is barely possible -- it takes the graphics
    // starting to reach wgpu's code at all -- but a note left by a version that has since been
    // updated would strike a backend for what another wgpu did.
    if note.version != crate::updates::VERSION || note.crashed.is_some() {
        return;
    }
    note.crashed = Some(format!("{} at {where_it_happened}", message.trim()));
    write(dir, &note);
}

/// Write down that the last run stopped without saying why, so that a machine whose driver is
/// taking the app down seconds after it opens moves onto another backend instead of meeting the
/// same thing every launch (#36, #38).
///
/// `version` is the run that died, read from the note `crash::running` found still lying there.
/// It is compared with the graphics note's own rather than with this run's: an update between the
/// two would otherwise mark a run that another wgpu drew.
///
/// Called from `crash::running`, which is where the fact first exists -- a run that is killed
/// writes nothing on its way out, so the earliest anything can know it stopped is the next start
/// finding its note. It has to be written there and not later: `graphics::plan` reads this note
/// to choose the backend a few statements afterwards, and a mark written after that would be a
/// run too late. Whether an early stop is the backend's doing at all is
/// [`rule::Tried::failed`]'s judgement, not this function's; this only writes down what happened.
pub fn stopped_quietly(dir: &Path, version: &str) {
    // As in [`crashed`]: with a backend asked for by hand, the note on disk belongs to some
    // earlier run and nothing here should decide what the next one does.
    if asked_for().is_some() {
        return;
    }
    let Some(mut note) = left(dir) else { return };
    if note.version.trim() != version.trim() || note.stopped || note.crashed.is_some() {
        return;
    }
    note.stopped = true;
    // The one moment both halves of this exist: the pair that run wrote as it started, and this
    // run's own. Nothing later is in a position to ask -- `plan` chooses the backend from this
    // note a few statements afterwards, and the run that died wrote nothing on its way out.
    // `None` wherever either side can't say, which leaves the frame count to judge as before.
    note.stayed_up = note.awake.zip(rule::Awake::now()).and_then(|(before, now)| before.still_up(now));
    write(dir, &note);
}

/// The note on disk, for `crash`'s tests to read: they drive the handover from the other end and
/// have to see what it landed on, and [`left`] is private because nothing else should be reading
/// this file for itself.
#[cfg(test)]
pub fn left_for_test(dir: &Path) -> Option<Tried> {
    left(dir)
}

/// A way to write "the card complained" into the note from wherever the complaint arrives.
///
/// Cloneable and `Send`, because `wgpu` calls its error handler on whichever thread hit the
/// error -- and, for the failure this was written for, on a thread that is about to be taken
/// down. A staging allocation the driver refuses is reported here and then panicked on by
/// `egui-wgpu` a statement later (#22), so what the next run reads has to be on disk before
/// this call returns. It used to be written by the next frame's pass through the app, which
/// for that failure never comes: the machine it happened on would start on Vulkan again every
/// time, and go the same way every time.
#[derive(Clone)]
pub struct Note {
    dir: Option<PathBuf>,
    tried: Arc<Mutex<Tried>>,
}

impl Note {
    /// The card complained. Only the first is kept: a driver failing every frame would otherwise
    /// rewrite the file every frame, and what the next run needs is that it happened at all.
    pub fn trouble(&self, said: &str) {
        let mut tried = self.tried.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if tried.trouble.is_some() {
            return;
        }
        tried.trouble = Some(said.to_owned());
        if let Some(dir) = &self.dir {
            write(dir, &tried);
        }
    }
}

/// The note this run leaves for the next one: which backend drew, how far it got, and anything
/// the card complained about.
pub struct Record {
    /// The settings folder, or nothing when there is none (tests) or when `WGPU_BACKEND` named
    /// the backend, since a backend asked for by hand shouldn't decide what the next run does.
    dir: Option<PathBuf>,
    /// What is being drawn with. It never changes once chosen, so the status bar can have it
    /// without waiting on the lock.
    backend: String,
    tried: Arc<Mutex<Tried>>,
}

impl Record {
    /// Starts the note for a run drawing on `backend` -- the one wgpu really gave us, which is
    /// the one worth writing down.
    pub fn new(dir: Option<&Path>, backend: wgpu::Backend) -> Self {
        // Keep the strike table `trying` wrote moments ago. This note replaces that one, and
        // losing it would leave every run's count at nothing -- a backend's second failure would
        // read as its first for ever, and nothing would ever be settled.
        let strikes = dir.and_then(left).map(|note| note.strikes).unwrap_or_default();
        let tried = Tried { strikes, ..Tried::starting(backend.to_str(), crate::updates::VERSION, rule::Awake::now()) };
        let record =
            Self { dir: dir.filter(|_| asked_for().is_none()).map(Path::to_owned), backend: backend.to_str().to_owned(), tried: Arc::new(Mutex::new(tried)) };
        record.save();
        record
    }

    /// The backend being drawn with, as wgpu spells it.
    pub fn backend(&self) -> &str {
        &self.backend
    }

    /// A handle for writing a complaint down from wherever it arrives. See [`Note`].
    pub fn note(&self) -> Note {
        Note { dir: self.dir.clone(), tried: self.tried.clone() }
    }

    /// A frame went by. Written down once the window has drawn enough to count as working, so a
    /// backend that takes the app down on its first frame isn't recorded as one that works.
    pub fn drew(&mut self) {
        let drew = self.tried.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).drew();
        if drew {
            self.save();
        }
    }

    /// The card complained (`gpu::Trouble`). The app carries on, but the next run starts on
    /// another backend: this one has shown what it does. The handler writes it through [`Note`]
    /// as it arrives; this is the app's own pass a frame later, which finds it already written
    /// and does nothing.
    pub fn trouble(&mut self, said: &str) {
        self.note().trouble(said);
    }

    fn save(&self) {
        if let Some(dir) = &self.dir {
            let tried = self.tried.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            write(dir, &tried);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vulkan is still first where it works, so a machine that was fine stays fine.
    #[test]
    fn the_preferred_backend_is_still_the_one_wgpu_would_have_picked() {
        let order = order();
        assert!(!order.is_empty());
        if cfg!(target_os = "macos") {
            assert_eq!(order, [rule::METAL]);
        } else {
            assert_eq!(order[0], rule::VULKAN);
        }
        // Every name on the list is one we can ask wgpu for.
        for backend in order {
            assert!(backends(backend).is_some(), "{backend}");
        }
    }

    /// The note is written as the run goes, so a run that dies leaves what it got to.
    #[test]
    fn a_run_writes_down_how_far_it_got() {
        let dir = std::env::temp_dir().join(format!("woodsketch-graphics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left(&dir), None);
        trying(Some(&dir), Some(rule::VULKAN), &[]);
        let started = left(&dir).expect("the attempt is written down before the window opens");
        assert!(started.failed() && started.backend == rule::VULKAN);
        let mut record = Record::new(Some(&dir), wgpu::Backend::Dx12);
        assert_eq!(record.backend(), rule::DX12, "the backend that really started is the one kept");
        for _ in 0..4 {
            record.drew();
        }
        assert!(!left(&dir).unwrap().failed(), "a window that drew is not a window that failed");
        record.trouble("Validation Error");
        let after = left(&dir).unwrap();
        assert!(after.failed() && after.trouble.as_deref() == Some("Validation Error"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The complaint reaches the note as it arrives, rather than when the app next comes round,
    /// and the next run starts somewhere else because of it.
    ///
    /// This is the whole of #22. That failure takes the process down in the same frame it
    /// arrives in, so the app's pass over `Trouble::taken` never happens -- and before this, the
    /// note therefore never said anything went wrong. The machine it was reported from would
    /// have started on Vulkan again every time and gone the same way every time, which is the
    /// one thing the fall-back exists to prevent.
    #[test]
    fn a_complaint_is_written_down_before_the_app_can_be_taken_down() {
        let dir = std::env::temp_dir().join(format!("woodsketch-graphics-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut record = Record::new(Some(&dir), wgpu::Backend::Vulkan);
        let note = record.note();
        // Far enough in to count as a window that works, so the complaint is the only reason
        // the next run moves.
        for _ in 0..4 {
            record.drew();
        }
        assert!(!left(&dir).unwrap().failed(), "a window that drew is not a window that failed");

        // The card complains, and nothing else happens: no frame, no pass through the app, no
        // `record.trouble`. The process is gone a statement later.
        note.trouble("Failed to create staging buffer for index data");
        drop(record);

        let read = left(&dir).expect("the note the next run reads");
        assert!(read.failed(), "the next run would read this as a backend that worked");
        assert_eq!(read.trouble.as_deref(), Some("Failed to create staging buffer for index data"));

        // The order is written out rather than taken from `order()`, which has one entry on
        // macOS and nothing to fall back to.
        let windows = [rule::VULKAN, rule::DX12, rule::GL];
        let next = rule::start(&windows, Some(&read), crate::updates::VERSION);
        assert_eq!(next.after.as_deref(), Some(rule::VULKAN), "the next run should say what it is leaving behind");
        assert_eq!(next.order[0], rule::DX12, "the next run should start on the backend after the one that complained");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A panic from the graphics stack reaches the note, and the next run starts somewhere else.
    ///
    /// This is #35. A lost device is handed back as `Err(Lost)` and unwrapped inside `wgpu-core`,
    /// which `on_uncaptured_error` never hears about -- so the run had drawn thousands of frames,
    /// the card had never "complained", and nothing counted the failure at all. That machine
    /// started on the same backend and died the same way every single launch.
    #[test]
    fn a_panic_from_the_graphics_is_written_down_so_the_next_run_moves_off() {
        let dir = std::env::temp_dir().join(format!("woodsketch-graphics-panic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut record = Record::new(Some(&dir), wgpu::Backend::Dx12);
        for _ in 0..4 {
            record.drew();
        }
        assert!(!left(&dir).unwrap().failed(), "a window that drew is not a window that failed");

        // Our own panic says nothing about the backend: another one would not mend our bug.
        crashed(&dir, "crates/doc/src/cutlist.rs:120:7", "attempt to subtract with overflow");
        assert!(!left(&dir).unwrap().failed(), "a panic of ours is not the backend's fault");

        // The driver's does. Nothing else happens: no frame, no pass through the app. The
        // process is gone as the hook returns.
        crashed(&dir, "wgpu-core-30.0.1/src/device/queue.rs:503:22", "called `Result::unwrap()` on an `Err` value: Lost");
        drop(record);

        let read = left(&dir).expect("the note the next run reads");
        assert!(read.failed(), "the next run would read this as a backend that worked");
        let crashed = read.crashed.as_deref().expect("the panic is written down");
        assert!(crashed.contains("Lost") && crashed.contains("queue.rs:503:22"), "{crashed}");

        let windows = [rule::VULKAN, rule::DX12, rule::GL];
        let next = rule::start(&windows, Some(&read), crate::updates::VERSION);
        assert_eq!(next.after.as_deref(), Some(rule::DX12), "the next run should say what it is leaving behind");
        assert_eq!(next.order[0], rule::GL, "the next run should start on the backend after the one that took it down");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A run that is killed outright leaves no panic and no word from the card, so the only thing
    /// the next run has is the note it had already written -- and the mark has to land on that
    /// note before the backend for this run is chosen from it.
    #[test]
    fn a_quiet_stop_early_on_is_written_down_so_the_next_run_moves_off() {
        let dir = std::env::temp_dir().join(format!("woodsketch-graphics-quiet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut record = Record::new(Some(&dir), wgpu::Backend::Vulkan);
        for _ in 0..4 {
            record.drew();
        }
        drop(record);
        assert!(!left(&dir).unwrap().failed(), "a window that drew and said nothing has not failed yet");

        // A note from another version says nothing: an update between the two runs means another
        // wgpu drew, and striking this backend would be striking it for what that one did.
        stopped_quietly(&dir, "0.0.1");
        assert!(!left(&dir).unwrap().stopped, "a run of another version is not this note's run");

        // The run that really died, read from what `crash::running` found lying there.
        stopped_quietly(&dir, crate::updates::VERSION);
        let read = left(&dir).expect("the note the next run reads");
        assert!(read.stopped && read.failed(), "a stop this early is the backend's doing");

        let windows = [rule::VULKAN, rule::DX12, rule::GL];
        let next = rule::start(&windows, Some(&read), crate::updates::VERSION);
        assert_eq!(next.after.as_deref(), Some(rule::VULKAN), "the next run should say what it is leaving behind");
        assert_eq!(next.order[0], rule::DX12, "and start on the backend after it");

        // A run that had been drawing for a quarter of an hour is left alone: that is what a
        // machine being switched off looks like, and it is not the backend's to answer for.
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir, &Tried { frames: 60_000, ..Tried::starting(rule::VULKAN, crate::updates::VERSION, None) });
        stopped_quietly(&dir, crate::updates::VERSION);
        let long = left(&dir).expect("the note");
        assert!(long.stopped, "what happened is still written down");
        assert!(!long.failed(), "but a long run that stopped says nothing about the graphics");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With nowhere to write, nothing is written and nothing panics -- the same as every other
    /// note here.
    #[test]
    fn a_quiet_stop_with_no_note_to_mark_writes_nothing() {
        let dir = std::env::temp_dir().join(format!("woodsketch-graphics-nonote-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        stopped_quietly(&dir, crate::updates::VERSION);
        assert_eq!(left(&dir), None, "no note to mark, so no note invented");
    }

    /// The strike table has to survive the handover: `trying` writes the note before the window
    /// opens, `Record::new` writes it again with the backend wgpu really gave us, and a count
    /// dropped in between would mean no backend is ever settled.
    #[test]
    fn the_strikes_survive_the_note_being_written_twice() {
        let dir = std::env::temp_dir().join(format!("woodsketch-strikes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let carried = vec![(rule::VULKAN.to_owned(), 1)];
        trying(Some(&dir), Some(rule::DX12), &carried);
        assert_eq!(left(&dir).expect("written").strikes, carried);
        let record = Record::new(Some(&dir), wgpu::Backend::Dx12);
        assert_eq!(record.backend(), rule::DX12);
        assert_eq!(left(&dir).expect("written again").strikes, carried, "the count outlives the second write");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Without a settings folder (every test that drives the app) nothing is written anywhere.
    #[test]
    fn a_run_with_nowhere_to_write_writes_nothing() {
        trying(None, Some(rule::VULKAN), &[]);
        let mut record = Record::new(None, wgpu::Backend::Vulkan);
        record.drew();
        record.trouble("Validation Error");
        assert_eq!(record.backend(), rule::VULKAN);
        // And a settings folder with no note of this run in it is left alone rather than given one.
        let empty = std::env::temp_dir().join(format!("woodsketch-graphics-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&empty);
        crashed(&empty, "wgpu-core-30.0.1/src/device/queue.rs:503:22", "Lost");
        assert_eq!(left(&empty), None, "a panic with no run to pin it on writes nothing");
    }
}
