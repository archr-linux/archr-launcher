//! The app's `log` lines on stderr, which start_archplayer.sh leaves on
//! /var/log/exec.log: without a logger every "Archer Player: ..." line (a
//! film's or a series' files that did not come, a job the net queue
//! refused) was dropped, and a failure on the console left no trace.
//! Info and above; debug lines (a cover or a tag not read) stay out.
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fmt::Arguments;
use std::sync::Mutex;

const LEVEL: Level = Level::Info;

/// The slots for the values a log line must never carry (the saved service
/// keys: one slot per service) and what replaces them.
const SLOTS: usize = 4;
const REMOVED: &str = "<removed>";
/// Shorter values are not hidden: they would mangle ordinary text.
const MIN_HIDDEN: usize = 8;
static HIDDEN: Mutex<[Option<String>; SLOTS]> = Mutex::new([None, None, None, None]);

/// Registers (or, with None, forgets) the secret in `slot`: from now on a
/// log line holding it is written with `<removed>` in its place.
pub fn hide(slot: usize, value: Option<&str>) {
    let mut all = HIDDEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = all.get_mut(slot).and_then(Option::as_mut) {
        // SAFETY: zero bytes are valid UTF-8.
        unsafe { old.as_bytes_mut() }.fill(0);
    }
    if let Some(entry) = all.get_mut(slot) {
        *entry = value.filter(|v| v.len() >= MIN_HIDDEN).map(str::to_owned);
    }
}

/// `text` with every registered secret replaced.
fn scrub(mut text: String) -> String {
    let all = HIDDEN.lock().unwrap_or_else(|e| e.into_inner());
    for secret in all.iter().flatten() {
        if text.contains(secret.as_str()) {
            text = text.replace(secret.as_str(), REMOVED);
        }
    }
    text
}

/// The line written for a record of `level`, or None when it is not.
pub fn line(level: Level, args: &Arguments<'_>) -> Option<String> {
    (level <= LEVEL).then(|| scrub(format!("archr-player: {args}")))
}

struct Stderr;

impl Log for Stderr {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= LEVEL
    }

    fn log(&self, record: &Record<'_>) {
        if let Some(text) = line(record.level(), record.args()) {
            eprintln!("{text}");
        }
    }

    fn flush(&self) {}
}

/// Once, at the start of `main`.
pub fn init() {
    static LOGGER: Stderr = Stderr;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}
