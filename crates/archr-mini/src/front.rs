//! The Clássico's side of the loop (`archr_launcher::host::Frontend`): its
//! screen state and controls. No pictures, no theme, no sounds yet (phase 4
//! brings the beeps).
use crate::pad::{Pads, Repeat};
use archr_launcher::{
    host::{Forget, Frontend},
    state::Button,
};
use archr_ui::{appearance::Appearance, pad::Remap, shell::Shell, sounds::Event as Sound, Theme};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

pub struct Mini {
    pub beeper: crate::sound::Beeper,
    pub shell: Shell,
    /// The Clássico's own place (the Continuar row).
    pub focus: crate::model::Focus,
    pub remap: Remap,
    pub repeat: Repeat,
    pub pads: Pads,
}

impl Frontend for Mini {
    fn shell(&mut self) -> &mut Shell {
        &mut self.shell
    }
    fn tick(&mut self) -> bool {
        let Some(status) = self.shell.status.as_mut() else {
            return false;
        };
        let mut changed = status.poll(Instant::now());
        if let Some(card) = status.take_announcement() {
            self.shell.dongle = Some(card);
            changed = true;
        }
        changed
    }
    fn animating(&self) -> bool {
        false
    }
    fn snap_animations(&mut self) {}
    fn theme_dir(&self) -> Option<&Path> {
        None
    }
    fn apply_look(
        &mut self,
        _: &Appearance,
        _: &Theme,
        _: Option<PathBuf>,
        _: bool,
    ) -> Result<(), String> {
        Ok(())
    }
    fn forget_art(&mut self, _: Forget) {}
    fn set_remap(&mut self, remap: Remap, _: [char; 4]) {
        self.remap = remap;
    }
    fn controller_configuration(&self) -> String {
        self.pads.configuration()
    }
    fn holding(&self) -> bool {
        self.repeat.holding()
    }
    fn is_held(&self, button: Button) -> bool {
        self.repeat.is_held(button)
    }
    fn repeats(&self) -> u32 {
        self.repeat.repeats()
    }
    fn clear_repeat(&mut self) {
        self.repeat.clear();
    }
    fn sound(&mut self, cue: Sound) {
        self.beeper.play(cue);
    }
    /// The full launcher's switch is its theme's sounds; the Clássico's
    /// beeps have their own (System › Clássico), set by the loop. The
    /// volume is the one both share.
    fn configure_sounds(&mut self, _: bool, volume: u8, _: bool) {
        self.beeper.volume = volume;
    }
    fn sound_focus(&mut self, _: Option<&str>, _: Instant) {}
    fn hold_music(&mut self, _: bool) {}
    fn poll_sounds(&mut self) {}
    fn wake_sounds(&mut self) {}
}
