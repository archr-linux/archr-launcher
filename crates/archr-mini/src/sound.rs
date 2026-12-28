//! The Clássico's beeps: short tones in the style of old handhelds, made
//! here from square waves with a decay (no file, nothing sampled from
//! anywhere). Played by `aplay` from raw samples, one short process per
//! beep: no audio library and no output held open between beeps.
use archr_ui::sounds::Event;
use std::{
    io::Write,
    process::{Command, Stdio},
};

/// Samples a second.
pub const RATE: u32 = 22_050;

/// One note: frequency in Hz (0: silence), length in ms, duty (1/8ths).
type Note = (u32, u32, u32);

/// The notes of each cue; every cue is 120 ms at most.
pub fn notes(cue: Event) -> &'static [Note] {
    match cue {
        Event::Move | Event::Browse => &[(1760, 14, 2)],
        Event::Page => &[(1320, 12, 2), (1760, 12, 2)],
        Event::Select | Event::MenuOpen => &[(988, 30, 4), (1319, 40, 4)],
        Event::Back | Event::MenuClose => &[(1319, 30, 4), (988, 40, 4)],
        Event::Toggle | Event::Favorite => &[(1568, 22, 2), (0, 8, 4), (1568, 22, 2)],
        Event::Launch | Event::Boot => &[(784, 30, 4), (988, 30, 4), (1568, 50, 4)],
        Event::Error => &[(220, 110, 4)],
        Event::Notice => &[(1175, 40, 2), (0, 10, 4), (1568, 50, 2)],
    }
}

/// The cue's samples, 16-bit mono at `RATE`, at `volume` (0–100).
pub fn samples(cue: Event, volume: u8) -> Vec<i16> {
    let peak = 9000.0 * f32::from(volume.min(100)) / 100.0;
    let mut out = Vec::new();
    for &(hz, ms, duty) in notes(cue) {
        let n = (RATE * ms / 1000) as usize;
        for i in 0..n {
            if hz == 0 {
                out.push(0);
                continue;
            }
            let phase = (i as u64 * u64::from(hz) * 8 / u64::from(RATE)) % 8;
            let high = phase < u64::from(duty);
            // A quick decay to the end of the note, no click at its edges.
            let left = 1.0 - i as f32 / n as f32;
            let attack = (i as f32 / 40.0).min(1.0);
            let amp = peak * left * attack;
            out.push(if high { amp as i16 } else { -(amp as i16) });
        }
    }
    out
}

/// Plays the beeps, when they are on.
pub struct Beeper {
    pub on: bool,
    pub volume: u8,
}

impl Beeper {
    pub fn play(&self, cue: Event) {
        if !self.on || self.volume == 0 {
            return;
        }
        let data: Vec<u8> = samples(cue, self.volume)
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let child = Command::new("aplay")
            .args(["-q", "-t", "raw", "-f", "S16_LE", "-c", "1", "-r"])
            .arg(RATE.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else {
            return;
        };
        // Written and reaped off the loop: a beep never waits for the output.
        std::thread::spawn(move || {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&data);
            }
            let _ = child.wait();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Event; 14] = [
        Event::Boot,
        Event::Move,
        Event::Browse,
        Event::Page,
        Event::Select,
        Event::Back,
        Event::Launch,
        Event::MenuOpen,
        Event::MenuClose,
        Event::Toggle,
        Event::Error,
        Event::Notice,
        Event::Favorite,
        Event::Move,
    ];

    #[test]
    fn every_cue_is_short_and_made_here() {
        for cue in ALL {
            let ms: u32 = notes(cue).iter().map(|n| n.1).sum();
            assert!(ms > 0 && ms <= 120, "{cue:?}: {ms} ms");
            let a = samples(cue, 60);
            assert_eq!(a, samples(cue, 60), "the same every time");
            assert_eq!(
                a.len() as u32,
                notes(cue).iter().map(|n| RATE * n.1 / 1000).sum::<u32>()
            );
            assert!(a.iter().any(|s| *s != 0));
        }
        assert!(samples(Event::Move, 0).iter().all(|s| *s == 0));
    }
}
