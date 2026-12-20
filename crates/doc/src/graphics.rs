//! Which graphics backend to draw with, and how to step off one that doesn't work.
//!
//! wgpu picks a backend in its own order -- Vulkan, then Metal, then DX12, then OpenGL -- so on
//! Windows the app lands on Vulkan whenever a driver exposes one at all, however old that driver
//! is and however badly it works. Nobody chose that; it was inherited. It is how a report came in
//! from an eleven-year-old laptop chip whose Vulkan driver couldn't reconfigure a surface, which
//! closed the window (#13).
//!
//! So the choice is made here instead. There is a list to try, best first, and a note of what the
//! last run did with the one it picked. Four things count as going wrong: a run that never got
//! as far as a second frame, a run whose graphics card complained, a run the graphics stack took
//! down with a panic, and a run that stopped without saying why before it had been drawing long
//! ([`STOPPED_BY`]). Any one of them moves the next run on to the backend after it; nothing else
//! does, so a machine where Vulkan works keeps Vulkan.
//!
//! **A panic counts because it is the loudest thing a run can do and it was the one thing this
//! rule ignored.** A lost device arrives as `Err(Lost)` and is unwrapped inside `wgpu-core`
//! (#35, an Intel UHD 615 whose driver reported the device suspended), which never reaches
//! [`crate::feedback`]'s seatbelt: `on_uncaptured_error` does not hear a device being lost. So
//! the run drew its frames, the card never "complained", nothing was counted, and that machine
//! met the same crash on every single launch. Only a panic from the graphics stack itself counts
//! ([`took_us_down`]) -- a panic in the cut list is our bug, and stepping off Vulkan for it would
//! move a working machine onto a slower backend for no reason at all.
//!
//! **A quiet stop counts only where it happened early, and that line is the whole of the
//! judgement.** A run that is killed outright writes nothing, so what it was doing is read from
//! the note it had already written and the fact that it never said goodbye
//! (`ui-egui::crash::running`, which finds its note still lying there). The trouble is that a
//! machine switched off at the wall looks exactly the same, which is why this counted for nothing
//! at all until the reports were sorted by how long the dead run had lasted. Two shapes came out
//! of that. One is a run that had been drawing for sixteen minutes to nearly three hours (#31,
//! #42) and is as likely to be somebody shutting down as a driver; the other is a run that died
//! inside the first minute or two of drawing (#36, #38), which is not how people close a program
//! they have just opened and is very much how a driver behaves. So the early one counts and the
//! long one does not. It is still a guess -- somebody who opens the app, looks at it and pulls
//! the plug a minute later is counted wrongly -- and it is a cheap one to get wrong: the cost of
//! a strike is the next run starting on another backend and saying so.
//!
//! **And now the machine is asked, because the frame count was only ever standing in for the
//! question.** What the count is really being used to guess at is whether the computer went down
//! underneath the app, and a machine will say: each run writes how long it had been up and what
//! the clock said at that moment ([`Awake`]), and the next run compares its own pair. Within one
//! boot the two advance together second for second, so whatever wall time the uptime did not
//! account for is time the machine was off. Where it was off, the stop is a shutdown; where it
//! was up the whole time, the app went down while the computer carried on around it and that is
//! the backend's doing whatever the frame count says -- which is the shape of #44, sixty thousand
//! frames and then nothing.
//!
//! The two answers are not used symmetrically, and [`Tried::quiet_stop_counts`] is where that is
//! written down: a known stayed-up adds a strike the count could never have found, and a known
//! went-down takes none away, because "the machine went down" also fits a driver that took the
//! app down and a user who rebooted to mend it. Where the machine won't say -- an older note, or
//! an uptime that can't be read -- everything is exactly as it was.
//!
//! A new version of WoodSketch gives the preferred backend one more go. It brings a new wgpu
//! with it, and nobody should be left on a fall-back for ever by a bug that has since been fixed
//! elsewhere.
//!
//! **One more go, not one every release.** That rule assumes the fault was ours, and plenty of
//! them aren't: a half-removed Wallpaper Engine Vulkan layer on one machine (#32) is not fixed
//! by a new wgpu, so every release walked that machine back onto Vulkan and into the same
//! validation error. So a failure is counted, not just noticed. The first one steps off the
//! backend and a new version tries it again; a second failure, under any version, is taken as
//! settled and that backend is skipped from then on -- while one that fails once and then works
//! is forgiven, because [`Tried::strikes`] only grows on a run that actually went wrong. The app
//! cannot tell our bug from somebody's broken layer, and this needs it not to: whatever the
//! cause, it is tried twice and then believed.

/// How a backend is named in the note and in `WGPU_BACKEND`: wgpu's own spelling.
pub const VULKAN: &str = "vulkan";
/// Direct3D 12, Windows.
pub const DX12: &str = "dx12";
/// Apple's, and the only one there.
pub const METAL: &str = "metal";
/// OpenGL, the oldest and slowest way to draw, and the one most likely to be there.
pub const GL: &str = "gl";

/// A run that never reached this many frames never really drew: the first frame can be submitted
/// and still take the driver down with it, so the proof of life is the frame after it starting.
const DREW_AFTER: u32 = 2;

/// The frame counts that get written down. The note lives in a file so that a run which dies
/// leaves it behind, which means keeping the count costs a write: [`DREW_AFTER`] is the moment a
/// run counts as working, and after that it is kept at milestones on a log scale rather than
/// every frame -- six writes in a three-hour session, against one a frame.
///
/// Before this the count stopped at two, so a run that went while the graphics were starting up
/// and one that had been drawing for an hour left the same note, and a report of a stop without a
/// panic (`ui-egui::crash::stopped`) could not tell them apart -- which is what three of those
/// reports from Intel integrated graphics needed it to do (#23, #24, #28). The count read off one
/// of these is a floor, not a total, and a report says "at least" for that reason.
const SAVE_AT: [u32; 6] = [DREW_AFTER, 60, 600, 6_000, 60_000, 600_000];

/// How far into a run a quiet stop still counts as the backend's doing: the third milestone, 600
/// frames, which at sixty a second is ten seconds of drawing and at the frame rate of a machine
/// in trouble is a good deal more.
///
/// Read against [`SAVE_AT`] rather than written out, because the count in a note is a floor taken
/// at those milestones: a note saying 600 is a run that drew between 600 and 5,999 frames, so
/// `frames <= STOPPED_BY` is exactly "it never reached the milestone above this one". Writing the
/// number here by hand would quietly stop meaning that the day a milestone moved.
const STOPPED_BY: u32 = SAVE_AT[2];

/// What a run of the app left behind about the graphics it drew with. Saved in the settings
/// folder beside the crash report (`ui-egui::graphics`), read by the next start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tried {
    /// The backend it drew with, as wgpu names one ([`VULKAN`] and the rest).
    pub backend: String,
    /// The version of WoodSketch that tried it.
    pub version: String,
    /// How many frames it got through.
    pub frames: u32,
    /// What the graphics card complained about, if it did.
    pub trouble: Option<String>,
    /// The panic that ended the run, where it came from the graphics stack rather than from our
    /// own code: see [`took_us_down`]. Kept as the message and where it happened, which is what
    /// makes the note readable by hand when somebody is working out what a machine is doing.
    pub crashed: Option<String>,
    /// Whether the run stopped without saying why: no panic, no goodbye, nothing but the note it
    /// had already written. Set by the *next* run, which is the first thing in a position to know
    /// it -- the run itself, by definition, wrote nothing on its way out.
    pub stopped: bool,
    /// Whether the machine stayed up across a [`stopped`](Self::stopped) run, where that can be
    /// told: see [`Awake::still_up`]. Written by the next run beside `stopped` and for the same
    /// reason -- that run is the first thing holding both pairs -- so it means nothing on its own
    /// and is written on the `stopped` line.
    pub stayed_up: Option<bool>,
    /// How long the machine had been up when this run started, and the clock at that moment.
    /// Written once, as the run starts. It is what the *next* run compares its own against to
    /// answer [`stayed_up`](Self::stayed_up).
    pub awake: Option<Awake>,
    /// How many times each backend has gone wrong, carried from run to run and across versions.
    /// Two is enough: see the rule at the top of this file. Kept as a list rather than a map so
    /// that the note is written and read in a fixed order and two runs never disagree about it.
    pub strikes: Vec<(String, u32)>,
}

/// How many failures settle it. The first steps off the backend and a new version retries it;
/// the second is taken as the machine's answer rather than ours.
pub const ENOUGH: u32 = 2;

/// The line that carries the strike table, marked so that a note written before this existed --
/// where the fourth line is whatever the driver said -- is still read correctly.
const STRIKES: &str = "strikes: ";

/// The line that carries the panic, marked for the same reason as [`STRIKES`]: what the driver
/// said is the unmarked tail of the note, so anything added above it has to name itself.
const CRASHED: &str = "crashed: ";

/// The line that says the run stopped without saying why, marked for the same reason as
/// [`STRIKES`]: it carries no value of its own, so the mark is the whole line.
const STOPPED: &str = "stopped";

/// What a [`STOPPED`] line says about the machine, where it says anything: see [`Awake`].
const UP: &str = "up";
/// The other answer to [`UP`].
const DOWN: &str = "down";

/// The line that carries [`Awake`], marked for the same reason as [`STRIKES`].
const AWAKE: &str = "awake: ";

/// How long the machine had been up when a run started, beside the clock at that same moment.
///
/// It is kept as the pair rather than as the moment the machine booted, because a boot time is
/// `clock - machine` and both of those move: the clock is corrected over the network, and on
/// Windows the uptime stops while the machine sleeps. Two runs of the one boot can therefore
/// work out boot times a long way apart, while the *pair* can be compared exactly -- within a
/// boot the two grow together second for second, and that is the whole of the test
/// ([`Awake::still_up`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Awake {
    /// Seconds the machine had been up.
    pub machine: u64,
    /// Unix seconds on the clock at the same moment.
    pub clock: u64,
}

/// How far the two may disagree before the machine is taken to have been off. The pair is read on
/// the one machine both times, so within a boot they grow together to the second; this is for a
/// clock corrected between the two runs, and it is well under the time any machine takes to go
/// down and come back up.
const SLACK: u64 = 60;

impl Awake {
    /// This moment. `None` where the machine won't say how long it has been up, which leaves
    /// every judgement below exactly where it was before any of this existed.
    pub fn now() -> Option<Self> {
        let machine = uptime_lib::get().ok()?.as_secs();
        let clock = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).ok()?.as_secs();
        Some(Self { machine, clock })
    }

    /// Whether the machine stayed up for the whole gap between the run that wrote `self` and the
    /// run that read it, whose own pair is `now`. `None` where it cannot be told.
    ///
    /// Within one boot the uptime and the clock advance together, so the machine was off for
    /// whatever wall time the uptime didn't account for. Two things are deliberately not guessed
    /// at: a clock that has gone backwards says nothing at all, and an uptime that has gone
    /// backwards can only be a restart, since uptime cannot fall inside a boot.
    pub fn still_up(self, now: Self) -> Option<bool> {
        // Working from a clock that ran backwards would answer "stayed up" for a machine that had
        // been off, which is the direction that writes a strike.
        let by_the_clock = now.clock.checked_sub(self.clock)?;
        let Some(awake) = now.machine.checked_sub(self.machine) else { return Some(false) };
        Some(by_the_clock.saturating_sub(awake) <= SLACK)
    }

    /// As saved: the two numbers, in that order.
    fn to_text(self) -> String {
        format!("{} {}", self.machine, self.clock)
    }

    fn from_text(said: &str) -> Option<Self> {
        let (machine, clock) = said.trim().split_once(' ')?;
        Some(Self { machine: machine.trim().parse().ok()?, clock: clock.trim().parse().ok()? })
    }
}

impl Tried {
    /// The note a run starts with: this backend, this version, nothing drawn yet, and how long
    /// the machine had been up as it began ([`Awake::now`], handed in rather than read here so
    /// that a test can say what moment it is).
    pub fn starting(backend: &str, version: &str, awake: Option<Awake>) -> Self {
        Self {
            backend: backend.to_owned(),
            version: version.to_owned(),
            frames: 0,
            trouble: None,
            crashed: None,
            stopped: false,
            stayed_up: None,
            awake,
            strikes: Vec::new(),
        }
    }

    /// The strike table the next run should carry: this one's, with the backend of a run that
    /// went wrong counted once more. Called with the note the *last* run left, so a run that
    /// never came back to write anything still has its failure counted by the run after it.
    pub fn carried(last: Option<&Self>) -> Vec<(String, u32)> {
        let Some(last) = last else { return Vec::new() };
        let mut strikes = last.strikes.clone();
        if last.failed() {
            match strikes.iter_mut().find(|(backend, _)| *backend == last.backend) {
                Some((_, count)) => *count = count.saturating_add(1),
                None => strikes.push((last.backend.clone(), 1)),
            }
        }
        strikes
    }

    /// Whether this backend has gone wrong often enough to stop offering it.
    pub fn settled(strikes: &[(String, u32)], backend: &str) -> bool {
        strikes.iter().any(|(named, count)| named == backend && *count >= ENOUGH)
    }

    /// As saved: the backend, the version, the frames, how long the machine had been up where
    /// that is known, the strike table where there is one, the panic that ended the run where one
    /// did, a mark where it stopped without saying why, then anything the card said.
    pub fn to_text(&self) -> String {
        let mut text = format!("{}\n{}\n{}\n", self.backend, self.version, self.frames);
        if let Some(awake) = &self.awake {
            text.push_str(AWAKE);
            text.push_str(&awake.to_text());
            text.push('\n');
        }
        if !self.strikes.is_empty() {
            let said: Vec<String> = self.strikes.iter().map(|(backend, count)| format!("{backend}={count}")).collect();
            text.push_str(STRIKES);
            text.push_str(&said.join(","));
            text.push('\n');
        }
        if let Some(crashed) = &self.crashed {
            text.push_str(CRASHED);
            // On its own line, so the unmarked tail below it is still only what the card said.
            text.push_str(&crashed.replace('\n', " "));
            text.push('\n');
        }
        if self.stopped {
            text.push_str(STOPPED);
            // The machine's answer rides this line rather than taking one of its own: it is only
            // ever written at the same moment as the mark and says nothing without it.
            match self.stayed_up {
                Some(true) => text.push_str(&format!(": {UP}")),
                Some(false) => text.push_str(&format!(": {DOWN}")),
                None => {}
            }
            text.push('\n');
        }
        if let Some(trouble) = &self.trouble {
            text.push_str(trouble);
        }
        text
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let mut lines = text.lines().peekable();
        let backend = lines.next()?.trim().to_owned();
        let version = lines.next()?.trim().to_owned();
        let frames = lines.next()?.trim().parse().ok()?;
        // Only when it is marked as one, as with every line below: a note written before this
        // existed has the driver's own words here instead, and everybody has one of those on disk.
        // Consumed whenever the mark is there, even where the numbers behind it don't read, so a
        // line this wrote can never be taken for something the card said.
        let mut awake = None;
        if let Some(said) = lines.peek().and_then(|l| l.trim().strip_prefix(AWAKE)).map(str::to_owned) {
            lines.next();
            awake = Awake::from_text(&said);
        }
        // Only when it is marked as one: in a note written before strikes existed this line is
        // the first line of what the driver said, and everybody has one of those on disk.
        let mut strikes = Vec::new();
        if let Some(line) = lines.peek().and_then(|l| l.trim().strip_prefix(STRIKES)).map(str::to_owned) {
            lines.next();
            for part in line.split(',').filter(|p| !p.trim().is_empty()) {
                if let Some((backend, count)) = part.trim().split_once('=')
                    && let Ok(count) = count.trim().parse()
                {
                    strikes.push((backend.trim().to_owned(), count));
                }
            }
        }
        // Same again: only when marked, so a note from before this existed reads its tail as the
        // driver's words and not as a panic.
        let crashed = lines.peek().and_then(|l| l.trim().strip_prefix(CRASHED)).map(|said| said.trim().to_owned());
        if crashed.is_some() {
            lines.next();
        }
        // Same again, and the reason the mark carries no value: the tail below it is the driver's
        // own words, which could be any line at all, so a bare `stopped` has to be looked for in
        // the one place it is ever written rather than anywhere in the note.
        // The mark alone in a note written before the machine was asked about, and `stopped: up`
        // or `stopped: down` in one written since. Anything else after the word is the card's,
        // and is left where it was: the tail below is the driver's own words and could be any
        // line at all, so this has to be strict about what it takes.
        let mut stopped = false;
        let mut stayed_up = None;
        if let Some(rest) = lines.peek().and_then(|l| l.trim().strip_prefix(STOPPED)).map(str::to_owned) {
            let said = rest.trim();
            if said.is_empty() {
                stopped = true;
                lines.next();
            } else if let Some(answer) = said.strip_prefix(':') {
                stopped = true;
                stayed_up = match answer.trim() {
                    UP => Some(true),
                    DOWN => Some(false),
                    _ => None,
                };
                lines.next();
            }
        }
        let trouble = lines.collect::<Vec<_>>().join("\n").trim().to_owned();
        Some(Self {
            backend,
            version,
            frames,
            trouble: (!trouble.is_empty()).then_some(trouble),
            crashed: crashed.filter(|said| !said.is_empty()),
            stopped,
            stayed_up,
            awake,
            strikes,
        })
    }

    /// A frame went by. True where the count is worth writing down: the moment the run has drawn
    /// enough to count as working, and then the milestones in [`SAVE_AT`], so how long a run
    /// lasted can be told afterwards without writing a file every frame.
    pub fn drew(&mut self) -> bool {
        self.frames = self.frames.saturating_add(1);
        SAVE_AT.contains(&self.frames)
    }

    /// Whether the run went wrong in the graphics: it never drew, the card complained, the
    /// graphics stack took it down, or it stopped without saying why while it had barely started.
    /// See the rule at the top of this file for why all four.
    pub fn failed(&self) -> bool {
        self.frames < DREW_AFTER || self.trouble.is_some() || self.crashed.is_some() || self.quiet_stop_counts()
    }

    /// Whether this run's quiet stop says something about the backend rather than about somebody's
    /// power switch: see the rule at the top of the file.
    ///
    /// Two things answer it, and they are deliberately not used symmetrically.
    ///
    /// Where the machine is known to have stayed up across the gap ([`Awake::still_up`]), the app
    /// went down while the computer carried on around it, and that is the backend's doing however
    /// long it had been drawing. This is the case the frame count cannot see at all: a run of
    /// sixty thousand frames that then stopped (#44) reads to the count as somebody shutting down
    /// at the end of the day, which is exactly what it usually is and occasionally isn't.
    ///
    /// The other direction takes no strike away. "The machine went down" also covers a driver
    /// that took the app down and somebody who rebooted to mend it, and on Windows it covers a
    /// laptop that slept, the uptime there stopping while it sleeps. So the answer that is
    /// conclusive adds, and the answer that isn't leaves [`STOPPED_BY`] to judge as before: a
    /// strike not written leaves somebody meeting the same crash, where one written in error
    /// costs a single slower backend and says so in the status bar.
    fn quiet_stop_counts(&self) -> bool {
        self.stopped && (self.stayed_up == Some(true) || self.frames <= STOPPED_BY)
    }
}

/// Whether a panic at this place in the code is the graphics stack's doing, and so says something
/// about the backend being drawn with.
///
/// `where_it_happened` is [`crate::feedback::source_location`]'s answer, which for a library is
/// `<crate>-<version>/src/...` and for our own code is `crates/...` or `apps/...`. So the test is
/// the crate the panic happened in.
///
/// Only somebody else's graphics code counts. A panic in `crates/render` or `crates/ui-egui` is
/// our bug and a new backend would not fix it; a panic anywhere else in the app has nothing to do
/// with the graphics at all. What this is for is the panic that happens *because* of the driver,
/// which is the one that happens inside the crates that talk to it: `wgpu` and its `wgpu-core`
/// and `wgpu-hal` (#35, a lost device unwrapped in the queue), `egui-wgpu` (#22, a staging
/// allocation the driver refused), and `naga`, where a shader is compiled for the card.
pub fn took_us_down(where_it_happened: &str) -> bool {
    // The crate is the first part of the path, named `<crate>-<version>`; a version is always
    // there, so splitting it off cannot leave a bare name that happens to match.
    let Some(crate_name) = where_it_happened.split('/').next().and_then(|first| first.rsplit_once('-')).map(|(name, _version)| name) else {
        return false;
    };
    let said = crate_name.replace('_', "-");
    said == "wgpu" || said.starts_with("wgpu-") || said == "egui-wgpu" || said == "naga" || said.starts_with("naga-")
}

/// What to draw with this run: the backends to try, the chosen one first, and the one being left
/// behind if this run is stepping off one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start<'a> {
    /// Best first. The first that starts wins; the rest are there in case it can't.
    pub order: Vec<&'a str>,
    /// The backend the last run went wrong on, to say so plainly rather than changing in silence.
    pub after: Option<String>,
}

/// Which backend to start on, given those worth trying here (best first), what the last run left
/// behind, and the version running now.
pub fn start<'a>(order: &[&'a str], last: Option<&Tried>, version: &str) -> Start<'a> {
    // A backend that has gone wrong twice is not offered again, whatever version is running: the
    // retry a new version buys is one retry, not one per release (#32).
    let strikes = Tried::carried(last);
    let worth_trying: Vec<&'a str> = order.iter().copied().filter(|backend| !Tried::settled(&strikes, backend)).collect();
    // Unless that leaves nothing, in which case the whole list is as good a guess as none of it.
    let trying: &[&'a str] = if worth_trying.is_empty() { order } else { &worth_trying };
    // A backend left behind is said out loud wherever this run isn't starting on it, so that
    // being put onto DirectX because Vulkan is struck out reads the same as any other fall-back
    // rather than happening in silence. Only one of these, though: a note naming a backend that
    // isn't on this machine's list at all says nothing about the choice being made here.
    let left_behind = last
        .filter(|last| last.failed())
        .map(|last| last.backend.clone())
        .filter(|backend| order.iter().any(|known| known == backend))
        .filter(|backend| !trying.first().is_some_and(|first| first == backend));
    let from_the_top = Start { order: trying.to_vec(), after: left_behind };
    let order = trying;
    // Nothing tried yet, or tried by another version of WoodSketch, which brought another wgpu:
    // let the preferred backend prove itself again.
    let Some(last) = last.filter(|last| last.version == version) else { return from_the_top };
    // A backend that isn't on the list any more (`WGPU_BACKEND` named it, or the list changed)
    // says nothing about which of these to pick.
    let Some(at) = order.iter().position(|backend| *backend == last.backend) else { return from_the_top };
    if !last.failed() {
        // It worked. Keep it, with the rest of the list behind it in case it stops working.
        return Start { order: from(order, at), after: None };
    }
    // Round the end rather than stopping at it: with everything tried and nothing working, the
    // top of the list is as good a guess as the bottom, and the driver may have been updated.
    Start { order: from(order, (at + 1) % order.len()), after: Some(last.backend.clone()) }
}

/// The list from `at` on, wrapping round: the chosen backend first, the others behind it.
fn from<'a>(order: &[&'a str], at: usize) -> Vec<&'a str> {
    order[at..].iter().chain(&order[..at]).copied().collect()
}

/// What a backend is called on screen. The spellings above are wgpu's, and what `WGPU_BACKEND`
/// takes; these are for people.
pub fn said(backend: &str) -> &str {
    match backend {
        VULKAN => "Vulkan",
        DX12 => "DirectX 12",
        METAL => "Metal",
        GL => "OpenGL",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: [&str; 3] = [VULKAN, DX12, GL];

    /// A note as a run starts, from a machine that won't say how long it has been up. That is
    /// what every test below was written against and what the judgement falls back to, so it is
    /// the default here and the machine's answer is put in by hand where a test is about it.
    fn starting(backend: &str, version: &str) -> Tried {
        Tried::starting(backend, version, None)
    }

    /// With nothing to go on, the preferred backend is tried first and the others stand behind it.
    #[test]
    fn the_first_run_tries_the_best_backend_first() {
        assert_eq!(start(&WINDOWS, None, "0.1.75"), Start { order: vec![VULKAN, DX12, GL], after: None });
    }

    /// The whole point of #32: a new version gives the preferred backend one more go, and if it
    /// goes wrong again that is taken as the answer. Walked through release by release.
    #[test]
    fn a_backend_that_fails_twice_is_left_alone_for_good() {
        // 0.1.75, Vulkan, the card complains.
        let bad = Tried { trouble: Some("Validation Error".to_owned()), frames: 600, ..starting(VULKAN, "0.1.75") };
        // Same version: step off it, as it always did.
        let next = start(&WINDOWS, Some(&bad), "0.1.75");
        assert_eq!(next, Start { order: vec![DX12, GL, VULKAN], after: Some(VULKAN.to_owned()) });
        // The note that run writes carries the strike.
        let strikes = Tried::carried(Some(&bad));
        assert_eq!(strikes, vec![(VULKAN.to_owned(), 1)]);
        // 0.1.76 arrives. One more go, because a new version brings a new wgpu.
        let dx = Tried { frames: 4_000, strikes: strikes.clone(), ..starting(DX12, "0.1.75") };
        assert_eq!(start(&WINDOWS, Some(&dx), "0.1.76"), Start { order: vec![VULKAN, DX12, GL], after: None });
        // And it goes wrong again, on the new version. That is the second strike.
        let again = Tried { trouble: Some("Validation Error".to_owned()), frames: 600, strikes, ..starting(VULKAN, "0.1.76") };
        assert_eq!(Tried::carried(Some(&again)), vec![(VULKAN.to_owned(), 2)]);
        // So it is not offered again -- and 0.1.77, a new version, doesn't bring it back.
        assert_eq!(start(&WINDOWS, Some(&again), "0.1.76"), Start { order: vec![DX12, GL], after: Some(VULKAN.to_owned()) });
        assert_eq!(start(&WINDOWS, Some(&again), "0.1.77"), Start { order: vec![DX12, GL], after: Some(VULKAN.to_owned()) });
    }

    /// A strike is for a run that went wrong. One bad run followed by a good one is not a machine
    /// saying no, so nothing is held against it.
    #[test]
    fn a_backend_that_went_wrong_once_and_then_drew_is_forgiven() {
        let drew = Tried { frames: 9_000, strikes: vec![(VULKAN.to_owned(), 1)], ..starting(VULKAN, "0.1.75") };
        assert_eq!(Tried::carried(Some(&drew)), vec![(VULKAN.to_owned(), 1)], "the count stands, but doesn't grow");
        assert_eq!(start(&WINDOWS, Some(&drew), "0.1.75"), Start { order: vec![VULKAN, DX12, GL], after: None });
        // Which is the difference that matters: one more bad run would settle it, a good one won't.
        assert!(!Tried::settled(&Tried::carried(Some(&drew)), VULKAN));
    }

    /// With every backend struck out there is nothing left to choose from, so the whole list is
    /// offered again: the machine has to draw with something, and the driver may have been fixed.
    #[test]
    fn with_everything_struck_out_the_whole_list_is_tried_again() {
        let strikes = WINDOWS.iter().map(|backend| ((*backend).to_owned(), 2)).collect();
        let spent = Tried { frames: 9_000, strikes, ..starting(GL, "0.1.75") };
        assert_eq!(start(&WINDOWS, Some(&spent), "0.1.75"), Start { order: vec![GL, VULKAN, DX12], after: None });
    }

    /// The strike table goes through the note and comes back as itself.
    #[test]
    fn the_strikes_read_back_as_they_were_written() {
        let note = Tried {
            frames: 600,
            trouble: Some(
                "Validation Error
  in vkQueueSubmit"
                    .to_owned(),
            ),
            strikes: vec![(VULKAN.to_owned(), 2), (GL.to_owned(), 1)],
            ..starting(DX12, "0.1.76")
        };
        assert_eq!(Tried::from_text(&note.to_text()), Some(note.clone()));
        // And what the card said is still whole, under the strikes rather than mixed into them.
        let read = Tried::from_text(&note.to_text()).expect("reads");
        assert_eq!(
            read.trouble.as_deref(),
            Some(
                "Validation Error
  in vkQueueSubmit"
            )
        );
    }

    /// Which panics say something about the backend and which say nothing. Only somebody else's
    /// graphics code counts: our own bug is not mended by drawing another way, and stepping off
    /// Vulkan for a panic in the cut list would put a working machine on a slower backend.
    #[test]
    fn only_a_panic_from_the_graphics_is_the_backends_fault() {
        // The two that have actually been reported.
        assert!(took_us_down("wgpu-core-30.0.1/src/device/queue.rs:503:22"), "#35, a lost device");
        assert!(took_us_down("egui-wgpu-0.36.0/src/renderer.rs:812:13"), "#22, a staging buffer the driver refused");
        // The rest of the stack that talks to the driver.
        for place in
            ["wgpu-30.0.1/src/lib.rs:1:1", "wgpu-hal-30.0.1/src/dx12/device.rs:9:9", "naga-27.0.0/src/back/spv/mod.rs:4:4", "egui_wgpu-0.36.0/src/lib.rs:2:2"]
        {
            assert!(took_us_down(place), "{place}");
        }
        // Ours, wherever it is. A panic in our renderer is still our panic.
        for place in ["crates/render/src/lib.rs:40:5", "crates/ui-egui/src/gpu.rs:51:9", "crates/doc/src/cutlist.rs:120:7", "apps/woodsketch/src/main.rs:12:1"]
        {
            assert!(!took_us_down(place), "{place}");
        }
        // And nothing that merely reads like it. A crate with no version before `/src` is not a
        // library path at all, so it cannot be mistaken for one.
        for place in ["wgpu/src/lib.rs:1:1", "my-wgpu-thing-0.1.0/src/lib.rs:1:1", "winit-0.30.0/src/event_loop.rs:3:3", "unknown", ""] {
            assert!(!took_us_down(place), "{place}");
        }
    }

    /// A panic goes through the note and comes back as itself, under the strikes and above what
    /// the card said, so a note can carry all three at once.
    #[test]
    fn the_panic_reads_back_as_it_was_written() {
        let note = Tried {
            frames: 4_000,
            trouble: Some("Validation Error".to_owned()),
            crashed: Some("called `Result::unwrap()` on an `Err` value: Lost".to_owned()),
            strikes: vec![(VULKAN.to_owned(), 1)],
            ..starting(DX12, "0.2.13")
        };
        assert_eq!(Tried::from_text(&note.to_text()), Some(note.clone()));
        assert!(note.failed());
        // A note from before this existed reads its tail as the driver's words, as ever.
        let old = "dx12
0.2.12
4000
The GPU device instance has been suspended
";
        let read = Tried::from_text(old).expect("reads");
        assert_eq!(read.crashed, None);
        assert_eq!(read.trouble.as_deref(), Some("The GPU device instance has been suspended"));
    }

    /// Everybody already has a note on disk from before strikes existed, where the fourth line is
    /// whatever the driver said. It has to keep reading as trouble and not as a strike table.
    #[test]
    fn a_note_from_before_strikes_existed_still_reads_as_itself() {
        let old = "vulkan
0.2.10
600
Validation Error
";
        let read = Tried::from_text(old).expect("reads");
        assert_eq!(read.backend, VULKAN);
        assert_eq!(read.frames, 600);
        assert_eq!(read.trouble.as_deref(), Some("Validation Error"));
        assert!(read.strikes.is_empty(), "no strikes to read, and the trouble is not mistaken for one");
        // And such a run counts as a first strike, so the machine that reported #32 gets its retry
        // on this version and is then believed.
        assert_eq!(Tried::carried(Some(&read)), vec![(VULKAN.to_owned(), 1)]);
    }

    /// A backend that worked is kept -- which is every machine where nothing is wrong.
    #[test]
    fn a_backend_that_drew_is_kept() {
        let drew = Tried { frames: 240, ..starting(VULKAN, "0.1.75") };
        assert_eq!(start(&WINDOWS, Some(&drew), "0.1.75"), Start { order: vec![VULKAN, DX12, GL], after: None });
        // And so is one that isn't the preferred one: the fall-back doesn't un-fall-back itself.
        let drew = Tried { frames: 240, ..starting(DX12, "0.1.75") };
        assert_eq!(start(&WINDOWS, Some(&drew), "0.1.75"), Start { order: vec![DX12, GL, VULKAN], after: None });
    }

    /// The four ways a run goes wrong, and the ways it doesn't.
    #[test]
    fn a_backend_that_went_wrong_is_stepped_off() {
        // It started but never drew: whatever it was, it wasn't a working window.
        let never_drew = starting(VULKAN, "0.1.75");
        assert_eq!(start(&WINDOWS, Some(&never_drew), "0.1.75"), Start { order: vec![DX12, GL, VULKAN], after: Some(VULKAN.to_owned()) });
        // It drew, and then the card complained -- #13 itself, where the window went away.
        let complained = Tried { frames: 1_200, trouble: Some("Validation Error".to_owned()), ..starting(VULKAN, "0.1.75") };
        assert_eq!(start(&WINDOWS, Some(&complained), "0.1.75"), Start { order: vec![DX12, GL, VULKAN], after: Some(VULKAN.to_owned()) });
        // It drew, and then the graphics stack took it down -- #35, a lost device unwrapped
        // inside wgpu-core, which the card's own error handler never hears about. This is the
        // case that used to count for nothing, so that machine met the same crash every launch.
        let panicked = Tried {
            frames: 4_000,
            crashed: Some("called `Result::unwrap()` on an `Err` value: Lost at wgpu-core-30.0.1/src/device/queue.rs:503:22".to_owned()),
            ..starting(DX12, "0.1.75")
        };
        assert_eq!(start(&WINDOWS, Some(&panicked), "0.1.75"), Start { order: vec![GL, VULKAN, DX12], after: Some(DX12.to_owned()) });
        // It drew for a few seconds and then went without a word -- #38, an Intel Iris Xe on
        // Vulkan. No panic to read and nothing from the card, so the only things known are the
        // note it had already written and that it never said goodbye.
        let went = Tried { frames: 600, stopped: true, ..starting(VULKAN, "0.1.75") };
        assert_eq!(start(&WINDOWS, Some(&went), "0.1.75"), Start { order: vec![DX12, GL, VULKAN], after: Some(VULKAN.to_owned()) });
        // One frame is not a working window either: a driver can take the app down presenting it.
        let mut counting = starting(VULKAN, "0.1.75");
        assert!(!counting.drew() && counting.failed(), "one frame proves nothing");
        assert!(counting.drew(), "the frame after it is the moment it counts as working");
        assert!(!counting.failed());
        assert!(!counting.drew(), "and not every frame after it");
        // Then at milestones, so a long run's note says roughly how long it ran.
        let mut long = Tried { frames: 59, ..starting(VULKAN, "0.1.75") };
        assert!(long.drew(), "60 frames is a milestone");
        assert!(!long.drew() && !long.drew(), "and the frames after it are not");
        let mut hours = Tried { frames: 599_999, ..starting(VULKAN, "0.1.75") };
        assert!(hours.drew(), "600,000 frames is the last milestone");
        assert_eq!(SAVE_AT.iter().filter(|n| **n > DREW_AFTER).count(), 5, "five writes after the proof of life, whatever the run does");
    }

    /// Only an early quiet stop is the backend's fault, and the line is drawn where the reports
    /// put it: a run that died in its first minute or two counts, one that had been going for a
    /// quarter of an hour does not, because that is what being switched off looks like.
    ///
    /// The frame counts here are the ones that actually arrived, and the threshold has to sort
    /// them the way they were read: a note saying 600 is a run that drew between 600 and 5,999
    /// frames, so 600 is in and 6,000 is out.
    #[test]
    fn only_a_quiet_stop_early_on_is_the_backends_fault() {
        // #36 (an M1 Pro on Metal) and #38 (an Intel Iris Xe on Vulkan): ten to a hundred seconds.
        for frames in [0, 1, 2, 60, 600] {
            let early = Tried { frames, stopped: true, ..starting(VULKAN, "0.2.13") };
            assert!(early.failed(), "a quiet stop at {frames} frames is early enough to count");
        }
        // #33 (a quarter of an hour), #31 and #42 (sixteen minutes to nearly three hours).
        for frames in [6_000, 60_000, 599_999] {
            let late = Tried { frames, stopped: true, ..starting(VULKAN, "0.2.13") };
            assert!(!late.failed(), "a quiet stop at {frames} frames says nothing about the backend");
            assert!(Tried::carried(Some(&late)).is_empty(), "and writes no strike");
        }
        // The threshold is a milestone, which is what makes `<=` mean "never reached the next
        // one". Written out by hand it would stop meaning that the day the milestones moved.
        assert!(SAVE_AT.contains(&STOPPED_BY), "the line is drawn at a milestone, not between two");
        assert_eq!(STOPPED_BY, 600);
        // And a run that ended properly is not a quiet stop however short it was: closing the app
        // after ten seconds is a thing people do, and nothing about it is the graphics' doing.
        let shut = Tried { frames: 600, ..starting(VULKAN, "0.2.13") };
        assert!(!shut.failed(), "it said goodbye, so there is nothing to explain");
    }

    /// The pair, read on one machine at two moments, says whether it was off in between. These
    /// are the numbers: within a boot the uptime and the clock advance together, so whatever wall
    /// time the uptime didn't account for is time the machine spent off.
    #[test]
    fn the_machine_says_whether_it_stayed_up() {
        let hour = Awake { machine: 3_600, clock: 1_700_000_000 };
        // Five minutes later, by both of them: the machine was up the whole way.
        assert_eq!(hour.still_up(Awake { machine: 3_900, clock: 1_700_000_300 }), Some(true));
        // Uptime cannot fall inside a boot, so this is a restart and needs no arithmetic.
        let long = Awake { machine: 10_000, clock: 1_700_000_000 };
        assert_eq!(long.still_up(Awake { machine: 42, clock: 1_700_003_000 }), Some(false));
        // And a restart where the dead run had itself only just started, so the uptime is higher
        // than it was and still nothing like the hour of wall time that went by: off for 3,540s.
        let just_started = Awake { machine: 100, clock: 1_700_000_000 };
        assert_eq!(just_started.still_up(Awake { machine: 160, clock: 1_700_003_600 }), Some(false));
        // A clock corrected over the network between the two runs is not the machine going off.
        let nudged = Awake { machine: 1_000, clock: 1_700_000_000 };
        assert_eq!(nudged.still_up(Awake { machine: 1_300, clock: 1_700_000_330 }), Some(true), "30s of skew over 300s is skew");
        assert_eq!(nudged.still_up(Awake { machine: 1_300, clock: 1_700_000_361 }), Some(false), "61s is past the slack");
        assert_eq!(SLACK, 60);
        // A clock that ran backwards says nothing, and saying nothing is the safe answer: working
        // from it would call a machine that had been off "up", which is what writes a strike.
        let ahead = Awake { machine: 100, clock: 1_700_000_500 };
        assert_eq!(ahead.still_up(Awake { machine: 400, clock: 1_700_000_000 }), None);
    }

    /// #44, and the whole reason the machine is asked: an AMD Radeon that drew sixty thousand
    /// frames and then stopped. The frame count reads that as somebody shutting down at the end
    /// of the day. Where the computer demonstrably stayed on, it is nothing of the kind.
    #[test]
    fn a_long_run_counts_where_the_machine_stayed_up() {
        let stayed_up = Tried { frames: 60_000, stopped: true, stayed_up: Some(true), ..starting(VULKAN, "0.2.17") };
        assert!(stayed_up.failed(), "the computer carried on and the app didn't, whatever the count says");
        assert_eq!(Tried::carried(Some(&stayed_up)), vec![(VULKAN.to_owned(), 1)], "and the strike is written");
        // Which is the only thing that changed. Both of the other answers leave the count to judge
        // it exactly as it did before, and the count says a three-hour run says nothing.
        for machine in [Some(false), None] {
            let long = Tried { frames: 60_000, stopped: true, stayed_up: machine, ..starting(VULKAN, "0.2.17") };
            assert!(!long.failed(), "with the machine answering {machine:?} the frame count still decides");
            assert!(Tried::carried(Some(&long)).is_empty());
        }
    }

    /// The two answers are not used symmetrically, and this is the half that is easy to get wrong:
    /// "the machine went down" also fits a driver that took the app down and somebody who rebooted
    /// to mend it, so it must not be able to take away a strike the frame count had written.
    #[test]
    fn the_machine_going_down_takes_no_strike_away() {
        for machine in [Some(true), Some(false), None] {
            for frames in [0, 2, 600] {
                let early = Tried { frames, stopped: true, stayed_up: machine, ..starting(DX12, "0.2.17") };
                assert!(early.failed(), "a stop at {frames} frames counts whatever the machine says ({machine:?})");
            }
        }
    }

    /// What the machine said travels in the note, because the run that died wrote nothing and the
    /// run that asked has to leave the answer somewhere the run after it can read.
    #[test]
    fn what_the_machine_said_reads_back_as_it_was_written() {
        for machine in [Some(true), Some(false), None] {
            let note = Tried {
                frames: 60_000,
                stopped: true,
                stayed_up: machine,
                awake: Some(Awake { machine: 7_200, clock: 1_700_000_000 }),
                strikes: vec![(VULKAN.to_owned(), 1)],
                ..starting(DX12, "0.2.17")
            };
            assert_eq!(Tried::from_text(&note.to_text()), Some(note.clone()), "with the machine answering {machine:?}");
        }
        // The answer rides the mark's own line, and the pair sits above the strikes.
        let said =
            Tried { frames: 600, stopped: true, stayed_up: Some(true), awake: Some(Awake { machine: 61, clock: 1_700_000_061 }), ..starting(GL, "0.2.17") }
                .to_text();
        assert!(said.contains("awake: 61 1700000061\n"), "the pair, in the order it is read: {said}");
        assert!(said.contains("stopped: up\n"), "and the mark carries the answer: {said}");
    }

    /// Every note on every machine was written before any of this existed, and reads the same.
    #[test]
    fn a_note_from_before_the_machine_was_asked_still_reads_as_itself() {
        let old = "dx12
0.2.16
60000
stopped
";
        let read = Tried::from_text(old).expect("reads");
        assert!(read.stopped, "the bare mark is still the mark");
        assert_eq!(read.stayed_up, None, "and says nothing about the machine");
        assert_eq!(read.awake, None);
        assert_eq!(read.trouble, None, "the mark is not read as something the card said");
        assert!(!read.failed(), "so it is judged by the frame count, exactly as it was");
        // And the driver still gets the last word: a line of its own beginning with the word is
        // not the mark, which is what keeps the tail below the mark the card's and nothing else.
        let driver = "vulkan
0.2.16
600
stopped responding after a device reset
";
        let read = Tried::from_text(driver).expect("reads");
        assert!(!read.stopped, "what the card said is not a mark");
        assert_eq!(read.trouble.as_deref(), Some("stopped responding after a device reset"));
    }

    /// The mark goes through the note and comes back, and a note written before it existed does
    /// not read its driver's words as one.
    #[test]
    fn a_quiet_stop_reads_back_as_it_was_written() {
        let note = Tried { frames: 600, stopped: true, strikes: vec![(VULKAN.to_owned(), 1)], ..starting(METAL, "0.2.13") };
        assert_eq!(Tried::from_text(&note.to_text()), Some(note.clone()));
        // All four at once, since a run can go wrong more than one way and the note has to carry
        // every part of it in a fixed order.
        let every = Tried {
            frames: 600,
            trouble: Some("Validation Error\nIn Surface::configure".to_owned()),
            crashed: Some("called `Result::unwrap()` on an `Err` value: Lost at wgpu-core-30.0.1/src/device/queue.rs:503:22".to_owned()),
            stopped: true,
            strikes: vec![(VULKAN.to_owned(), 1)],
            ..starting(DX12, "0.2.13")
        };
        assert_eq!(Tried::from_text(&every.to_text()), Some(every));
        // A driver that happens to have said the word is still the driver talking: the mark is
        // only ever read where it is written, above the tail rather than anywhere in it.
        let said = "vulkan
0.2.12
600
the device stopped responding
";
        let read = Tried::from_text(said).expect("reads");
        assert!(!read.stopped, "what the card said is not a mark");
        assert_eq!(read.trouble.as_deref(), Some("the device stopped responding"));
    }

    /// Nothing works: round the list rather than stuck on the last of it.
    #[test]
    fn the_list_comes_round_again() {
        let last_one_failed = starting(GL, "0.1.75");
        assert_eq!(start(&WINDOWS, Some(&last_one_failed), "0.1.75"), Start { order: vec![VULKAN, DX12, GL], after: Some(GL.to_owned()) });
    }

    /// A new version brings a new wgpu, so the preferred backend gets another go. Nobody is left
    /// on OpenGL for ever by a driver bug someone else has since fixed.
    #[test]
    fn a_new_version_starts_from_the_top_again() {
        let failed = Tried { trouble: Some("Device lost".to_owned()), ..starting(VULKAN, "0.1.74") };
        assert_eq!(start(&WINDOWS, Some(&failed), "0.1.75"), Start { order: vec![VULKAN, DX12, GL], after: None });
    }

    /// A backend nobody offers here says nothing about the ones that are offered.
    #[test]
    fn a_backend_that_isnt_on_the_list_is_no_guide() {
        let elsewhere = starting(METAL, "0.1.75");
        assert_eq!(start(&WINDOWS, Some(&elsewhere), "0.1.75"), Start { order: vec![VULKAN, DX12, GL], after: None });
        // One backend to try, and it failed: there is nowhere else to go, so it is tried again.
        let only = [METAL];
        assert_eq!(start(&only, Some(&elsewhere), "0.1.75"), Start { order: vec![METAL], after: Some(METAL.to_owned()) });
    }

    /// The note survives being written down, complaint and all.
    #[test]
    fn a_note_reads_back_as_it_was_written() {
        let plain = Tried { frames: 90, ..starting(DX12, "0.1.75") };
        assert_eq!(Tried::from_text(&plain.to_text()), Some(plain));
        let complained = Tried { frames: 3, trouble: Some("Validation Error\nIn Surface::configure".to_owned()), ..starting(VULKAN, "0.1.75") };
        assert_eq!(Tried::from_text(&complained.to_text()), Some(complained));
        // Half a file, or none, is no note at all rather than a wrong one.
        assert_eq!(Tried::from_text("vulkan\n0.1.75"), None);
        assert_eq!(Tried::from_text(""), None);
        assert_eq!(Tried::from_text("vulkan\n0.1.75\nlots\n"), None, "frames have to be a number");
    }

    /// Backends are spoken of by the names their makers use.
    #[test]
    fn a_backend_is_said_the_way_people_write_it() {
        assert_eq!([VULKAN, DX12, METAL, GL].map(said), ["Vulkan", "DirectX 12", "Metal", "OpenGL"]);
        assert_eq!(said("noop"), "noop", "anything else speaks for itself");
    }
}
