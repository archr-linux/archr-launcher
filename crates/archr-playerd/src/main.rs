//! archr-playerd            serve on the socket (see docs/arch-player/api.md)
//! archr-playerd send JSON  send one request, print the reply (scripts, tests)

use archr_player_proto::{decode_request, encode, socket_path, Client};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None => serve(),
        Some("send") if args.len() == 2 => send(&args[1]),
        _ => Err("usage: archr-playerd [send JSON]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("archr-playerd: {e}");
            ExitCode::FAILURE
        }
    }
}

fn send(json: &str) -> Result<(), String> {
    let req = decode_request(json)?;
    let mut client = Client::connect().map_err(|e| format!("{}: {e}", socket_path().display()))?;
    let reply = client.call(req.cmd)?;
    print!("{}", encode(&reply));
    Ok(())
}

/// Where resume positions live: $HOME/.config/arch-player/resume.json.
fn resume_path() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/storage".into());
    std::path::PathBuf::from(home).join(".config/arch-player/resume.json")
}

#[cfg(feature = "fake")]
fn serve() -> Result<(), String> {
    use archr_playerd::{engine::fake::FakeEngine, resume::ResumeStore, state::*};
    let mut store = ResumeStore::load(&resume_path());
    store.drop_missing(|p| std::path::Path::new(p).exists());
    let player = Player::new(
        FakeEngine::default(),
        Systemctl,
        store,
        std::time::Instant::now(),
    );
    archr_playerd::server::serve(&socket_path(), player).map_err(|e| e.to_string())
}

#[cfg(not(feature = "fake"))]
fn serve() -> Result<(), String> {
    let _ = resume_path();
    Err("built without a playback engine".into())
}
