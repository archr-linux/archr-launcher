//! The app's `log` lines on stderr, which start_archplayer.sh leaves on
//! /var/log/exec.log: without a logger every "Archer Player: ..." line (a
//! film's or a series' files that did not come, a job the net queue
//! refused) was dropped, and a failure on the console left no trace.
//! Info and above; debug lines (a cover or a tag not read) stay out.
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fmt::Arguments;

const LEVEL: Level = Level::Info;

/// The line written for a record of `level`, or None when it is not.
pub fn line(level: Level, args: &Arguments<'_>) -> Option<String> {
    (level <= LEVEL).then(|| format!("archr-player: {args}"))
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
