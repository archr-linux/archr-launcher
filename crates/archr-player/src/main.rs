//! archr-player [--screen <id>] [--window WxH]
//! archr-player --open <file>
//! archr-player --arquivos [--dir <folder>]
//! archr-player --capture <id> --size WxH --out <png>
//! archr-player --list
//! archr-player --thumb <audio> --side <px> --out <png>
//! archr-player --thumb-url <url> --side <px> --out <png>
//! archr-player --now
//!
//! With neither, the app starts with the splash (S00) and the first run's
//! steps (S01, S04, S05) before the home (S06a).
//! `--screen` opens on that screen; `--open` plays a file and opens on the
//! music (S08a) or video (S09a) player (start_archplayer.sh FILE), no
//! splash;
//! `--arquivos` opens Arquivos alone (start_archfiles.sh, from the
//! launcher): the two panes (S40a), no splash and no home; `--dir` puts
//! the focused pane on that folder when it is one; B at Locais quits;
//! `--capture` draws one screen off-screen with fixture data and writes its
//! PNG (tools/arch-player/compare.sh). ARCH_PLAYER_FRAMES=1 logs ms/frame.
//! `--thumb` writes the cover of a song at most `px` a side for the
//! mini-player card (archr-osd); it exits 2 when the song has none.
//! `--thumb-url` does the same for Spotify's cover (https on Spotify's
//! cover hosts only, at most 2 MB); it exits 2 when there is none.
//! `--now` prints one JSON line for the launcher's idle screen: the cached
//! weather and what plays (archr_player::now), with no window and no
//! network.
use archr_player::app::{self, Fixture, Job, Options};
use archr_player::nav::ScreenId;
use archr_player::screens::REGISTERED;
use std::path::PathBuf;

fn size(text: &str) -> Result<(u32, u32), String> {
    let (w, h) = text
        .split_once('x')
        .ok_or_else(|| format!("size {text:?}: want WxH"))?;
    let parse = |v: &str| v.parse::<u32>().ok().filter(|n| (1..=8192).contains(n));
    match (parse(w), parse(h)) {
        (Some(w), Some(h)) => Ok((w, h)),
        _ => Err(format!("size {text:?}: want WxH")),
    }
}

fn screen(text: &str) -> Result<ScreenId, String> {
    let id = ScreenId::parse(text).ok_or_else(|| format!("unknown screen {text:?}"))?;
    if REGISTERED.contains(&id) {
        Ok(id)
    } else {
        Err(format!("screen {} is not built yet", id.code()))
    }
}

fn main_() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut start, mut capture, mut wanted, mut out) = (None, None, None, None);
    let (mut thumb, mut thumb_url, mut side) = (None, None, None);
    let mut open: Option<PathBuf> = None;
    let (mut arquivos, mut dir) = (false, None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--screen" => start = Some(screen(&value()?)?),
            "--capture" => capture = Some(screen(&value()?)?),
            "--size" | "--window" => wanted = Some(size(&value()?)?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--thumb" => thumb = Some(PathBuf::from(value()?)),
            "--thumb-url" => thumb_url = Some(value()?),
            "--open" => open = Some(PathBuf::from(value()?)),
            "--arquivos" => arquivos = true,
            "--dir" => dir = Some(PathBuf::from(value()?)),
            "--side" => {
                let text = value()?;
                side = Some(
                    text.parse::<u32>()
                        .ok()
                        .filter(|n| (1..=512).contains(n))
                        .ok_or_else(|| format!("side {text:?}: want 1-512"))?,
                );
            }
            "--now" => {
                use archr_player::{net::CACHE_PATH, now, weather::WEATHER_PATH};
                let state = now::daemon_state();
                let line = now::report(
                    std::path::Path::new(WEATHER_PATH),
                    std::path::Path::new(CACHE_PATH),
                    state.as_ref(),
                );
                println!("{line}");
                return Ok(());
            }
            "--list" => {
                // The registered screens, "<code> <mock-up slug>" per line
                // (tools/arch-player/compare.sh).
                for id in REGISTERED {
                    println!("{} {}", id.code(), id.slug());
                }
                return Ok(());
            }
            "-h" | "--help" => {
                println!("archr-player [--screen <id>] [--window WxH]\narchr-player --open <file>\narchr-player --arquivos [--dir <folder>]\narchr-player --capture <id> --size WxH --out <png>\narchr-player --list\narchr-player --thumb <audio> --side <px> --out <png>\narchr-player --thumb-url <url> --side <px> --out <png>\narchr-player --now");
                return Ok(());
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    if let Some(audio) = thumb {
        let side = side.ok_or("--thumb needs --side <px>")?;
        let out = out.ok_or("--thumb needs --out <png>")?;
        return match archr_player::library::covers::write_thumbnail(&audio, side, &out) {
            Ok(true) => Ok(()),
            Ok(false) => std::process::exit(2),
            Err(e) => Err(format!("{}: {e}", out.display())),
        };
    }
    if let Some(url) = thumb_url {
        let side = side.ok_or("--thumb-url needs --side <px>")?;
        let out = out.ok_or("--thumb-url needs --out <png>")?;
        use archr_player::library::covers::{write_thumbnail_from_url, SPOTIFY_COVER_HOSTS};
        // curl's scratch files beside the thumbnail ($XDG_RUNTIME_DIR).
        let tmp = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join(".archr-player-thumb");
        // Spotify's cover hosts only, over https, on every redirect hop.
        let http = archr_scraper::Curl {
            tmp: tmp.clone(),
            user_agent: archr_player::net::user_agent(),
            hosts: SPOTIFY_COVER_HOSTS,
        };
        let done = write_thumbnail_from_url(&http, &url, side, &out);
        let _ = std::fs::remove_dir(&tmp);
        return match done {
            Ok(true) => Ok(()),
            Ok(false) => std::process::exit(2),
            // The URL itself is never printed.
            Err(e) => Err(format!("--thumb-url: {e}")),
        };
    }
    if let Some(id) = capture {
        let (w, h) = wanted.ok_or("--capture needs --size WxH")?;
        let out = out.ok_or("--capture needs --out <png>")?;
        app::capture_all(&[Job {
            id,
            w,
            h,
            out,
            fixture: Fixture::Mockups,
        }])?;
        return Ok(());
    }
    if dir.is_some() && !arquivos {
        return Err("--dir needs --arquivos".into());
    }
    if arquivos && (open.is_some() || start.is_some()) {
        return Err("--arquivos goes alone (with --dir and --window only)".into());
    }
    let open = match open {
        None => None,
        Some(path) => {
            use archr_player::library::{scan::kind_of, MediaKind};
            use archr_player_proto::Kind;
            let (kind, screen) = match kind_of(&path) {
                // A list from the launcher's music folder (playlists/
                // blue.m3u): its songs, in the player (app::run).
                Some(MediaKind::Audio | MediaKind::Playlist) => (Kind::Music, ScreenId::S08a),
                Some(MediaKind::Video) => (Kind::Video, ScreenId::S09a),
                _ => return Err(format!("{}: not a song or a video", path.display())),
            };
            start = start.or(Some(screen));
            Some((kind, path))
        }
    };
    let code = app::run(Options {
        screen: start,
        window: wanted,
        open,
        arquivos,
        dir,
    })?;
    // Arquivos' "executar" leaves with archr_player::files::run::EXIT_RUN:
    // the start script reads the request and runs it.
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

fn main() {
    archr_player::tune_memory();
    archr_player::logging::init();
    if let Err(error) = main_() {
        eprintln!("archr-player: {error}");
        std::process::exit(1);
    }
}
