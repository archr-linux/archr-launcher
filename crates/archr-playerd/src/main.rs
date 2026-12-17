//! archr-playerd            serve on the socket (see docs/arch-player/api.md)
//! archr-playerd send JSON  send one request, print the reply (scripts, tests)

use archr_player_proto::{decode_request, encode, socket_path, Client};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        // serve() returns only with an error or for an update: its file
        // was replaced and it is idle; the unit restarts it on this code.
        None => serve().map(|()| ExitCode::from(archr_playerd::upgrade::EXIT_UPGRADED)),
        Some("send") if args.len() == 2 => send(&args[1]).map(|()| ExitCode::SUCCESS),
        _ => Err("usage: archr-playerd [send JSON]".into()),
    };
    match result {
        Ok(code) => code,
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

/// `$HOME/.config/arch-player` (`/storage/.config/arch-player` on the
/// console): the resume file, the Tuya session and the panel's hidden ids.
#[cfg(feature = "mpv")]
fn arch_player_dir() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/storage".into());
    std::path::PathBuf::from(home).join(".config/arch-player")
}

/// Where resume positions live: $HOME/.config/arch-player/resume.json.
fn resume_path() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/storage".into());
    std::path::PathBuf::from(home).join(".config/arch-player/resume.json")
}

/// Spotify Soloist's root: $HOME/.config/arch-player/spotify
/// (/storage/.config/arch-player/spotify on the console).
#[cfg(feature = "mpv")]
fn spotify_root() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/storage".into());
    std::path::PathBuf::from(home).join(".config/arch-player/spotify")
}

#[cfg(feature = "mpv")]
fn serve() -> Result<(), String> {
    use archr_playerd::{gpu, mpv::Mpv, resume::ResumeStore, state::*};
    use std::path::Path;
    archr_playerd::mem::tune();
    let mut store = ResumeStore::load(&resume_path());
    store.drop_missing(|p| !p.starts_with('/') || Path::new(p).exists());
    let compat = std::fs::read_to_string("/proc/device-tree/compatible").unwrap_or_default();
    let driver = gpu::detect(Path::new("/sys"), &compat);
    let engine = Mpv::new(gpu::hwdec_for(driver));
    let spotify = spotify_root();
    let device = archr_playerd::spotify::supervisor::device_name(&spotify);
    // Renewal (exit 10, "Renovar agora", the quiet one at 80 days): from
    // Spotify's server, retried with waits; nobody cancels it but the
    // daemon's end.
    let renewer: archr_playerd::spotify::supervisor::Renewer =
        std::sync::Arc::new(|root: &Path, progress: &mut dyn FnMut(u8)| {
            use archr_playerd::spotify::install;
            let never = std::sync::atomic::AtomicBool::new(false);
            install::renew(root, &install::cdn_client(root), progress, &never)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
    let sup =
        archr_playerd::spotify::supervisor::Supervisor::new(spotify, device).with_renewer(renewer);
    // Casa Smart (plan 5, Task 15): the worker thread starts idle; it talks
    // to Tuya only when a client asks.
    let tuya_dir = arch_player_dir();
    let tuya = archr_playerd::tuya::Service::spawn(
        std::sync::Arc::new(archr_playerd::tuya::transport(tuya_dir.join("tmp"))),
        tuya_dir.join("tuya.json"),
        tuya_dir.join("tuya-panel.json"),
    );
    let player = Player::new(engine, Systemctl, store, std::time::Instant::now())
        .with_spotify(sup)
        .with_tuya(tuya);
    archr_playerd::server::serve(&socket_path(), player).map_err(|e| e.to_string())
}

#[cfg(not(feature = "mpv"))]
fn serve() -> Result<(), String> {
    let _ = resume_path();
    Err("built without libmpv (feature mpv)".into())
}
