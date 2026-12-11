//! Spotify through Spotify Soloist, the official Spotify Connect receiver
//! (plan 4). Soloist is a closed binary the console downloads from
//! Spotify's server; the daemon runs it as a child and talks to its local
//! WebSocket API (`--ws 127.0.0.1:0`): `ws` translates, `supervisor`
//! runs the process, `install` downloads, renews and keys the build (the
//! app uses it too, for the first setup).

pub mod install;
pub mod supervisor;
pub mod ws;
