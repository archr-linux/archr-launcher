//! A process that owns a Spotify Supervisor, as the daemon does, for the
//! test that kills it with SIGKILL (`supervisor_host <root>`): Soloist must
//! not outlive it.

use archr_playerd::spotify::supervisor::Supervisor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("supervisor_host <root>"));
    let mut sup = Supervisor::new(root, "ArcherOS (Test)".into()).with_net(|| Some(1));
    loop {
        sup.tick(Instant::now(), true);
        std::thread::sleep(Duration::from_millis(20));
    }
}
