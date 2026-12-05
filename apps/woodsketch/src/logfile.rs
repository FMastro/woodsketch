//! Writing the log somewhere it can be read afterwards.
//!
//! `env_logger` writes to stderr, and a release build here is `windows_subsystem = "windows"`
//! with no console attached, so on the machines that matter stderr is a hole in the ground.
//! Everything the app has ever logged went into it, the full text of what the graphics card
//! said when it refused a frame included -- which is the one thing a report of a graphics fault
//! needs, and the thing it has never carried (#32).
//!
//! So the log is written to a file as well. As well, not instead: `env_logger` keeps stderr for
//! whoever is running `cargo run`, and keeps `RUST_LOG` meaning what it has always meant,
//! per-module filters and all. This adds the copy that outlives the run.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use woodsketch_doc::logbook;

/// Logs to stderr through `env_logger`, as before, and to a file beside the crash note.
struct Both {
    stderr: env_logger::Logger,
    file: Mutex<Option<File>>,
    written: Mutex<usize>,
}

impl log::Log for Both {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        self.stderr.enabled(metadata)
    }

    fn log(&self, record: &log::Record) {
        self.stderr.log(record);
        // `log` leaves the level filter to the logger, and `env_logger` holds the one `RUST_LOG`
        // asked for, so the file gets what stderr would get rather than a second opinion.
        if !self.stderr.matches(record) {
            return;
        }
        let line = format!("[{} {:<5} {}] {}\n", now(), record.level(), record.target(), record.args());
        let mut written = self.written.lock().unwrap_or_else(|e| e.into_inner());
        let mut file = self.file.lock().unwrap_or_else(|e| e.into_inner());
        let Some(file) = file.as_mut() else { return };
        if *written + line.len() > logbook::MOST {
            // Full. It stops rather than rolls, because what goes wrong goes wrong once and is
            // then repeated: a file that kept only the end would drop the first fault in favour
            // of the thousandth copy of it.
            if *written <= logbook::MOST {
                *written = logbook::MOST + 1;
                let _ = file.write_all(b"[log full; later lines dropped]\n");
                let _ = file.flush();
            }
            return;
        }
        *written += line.len();
        let _ = file.write_all(line.as_bytes());
        // Flushed every line on purpose: the run that most needs its log is the run a driver is
        // about to take down, and a buffer is not a file.
        let _ = file.flush();
    }

    fn flush(&self) {
        self.stderr.flush();
        if let Some(file) = self.file.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = file.flush();
        }
    }
}

/// The time, as `env_logger` writes it on stderr. `jiff` is already here for that.
fn now() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Start logging: stderr as before, and `<dir>/log.txt` where there is a settings folder, with
/// the run before it kept as `log-before.txt`.
pub fn start(dir: Option<&Path>, version: &str) {
    let stderr = env_logger::Builder::from_default_env().build();
    let level = stderr.filter();
    let file = dir.and_then(|dir| {
        logbook::roll(dir);
        File::create(dir.join(logbook::FILE)).ok()
    });
    let both = Both { stderr, file: Mutex::new(file), written: Mutex::new(0) };
    // A second call would be a mistake rather than something to recover from, and refusing to
    // start over it would be a poor trade for what a log is worth.
    if log::set_boxed_logger(Box::new(both)).is_ok() {
        log::set_max_level(level);
    }
    // First line of every log, so a file found later says what wrote it and when it began.
    log::info!("WoodSketch {version} starting");
}
