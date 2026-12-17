//! When mpv's file is over. mpv says so with END_FILE (end of file or
//! error) and then goes IDLE; a file whose stated length lies may leave
//! only the IDLE. Each file opened ends once: the IDLE after an END_FILE,
//! or after a stop, ends nothing.

use crate::engine::EngineEvent;

#[derive(Default, Debug)]
pub struct Ending {
    /// A file was opened and has not ended or been stopped.
    loaded: bool,
}

impl Ending {
    /// A file was handed to mpv.
    pub fn opened(&mut self) {
        self.loaded = true;
    }

    /// We stopped it (or freed mpv): what mpv says next is no end of ours.
    pub fn stopped(&mut self) {
        self.loaded = false;
    }

    /// END_FILE with reason EOF (`error` None) or ERROR.
    pub fn end_file(&mut self, error: Option<String>) -> Option<EngineEvent> {
        std::mem::take(&mut self.loaded).then_some(EngineEvent::EndOfFile { error })
    }

    /// IDLE; `has_entry` when mpv already holds a file again (one opened
    /// after the stop this IDLE comes from).
    pub fn idle(&mut self, has_entry: bool) -> Option<EngineEvent> {
        if has_entry {
            return None;
        }
        self.end_file(None)
    }
}
