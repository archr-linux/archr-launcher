//! archr-player [--screen <id>] [--window WxH]
//! archr-player --capture <id> --size WxH --out <png>
//! archr-player --list
//!
//! `--screen` opens on that screen (start_archplayer.sh, later with a file);
//! `--capture` draws one screen off-screen with fixture data and writes its
//! PNG (tools/arch-player/compare.sh). ARCH_PLAYER_FRAMES=1 logs ms/frame.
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
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--screen" => start = Some(screen(&value()?)?),
            "--capture" => capture = Some(screen(&value()?)?),
            "--size" | "--window" => wanted = Some(size(&value()?)?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--list" => {
                // The registered screens, "<code> <mock-up slug>" per line
                // (tools/arch-player/compare.sh).
                for id in REGISTERED {
                    println!("{} {}", id.code(), id.slug());
                }
                return Ok(());
            }
            "-h" | "--help" => {
                println!("archr-player [--screen <id>] [--window WxH]\narchr-player --capture <id> --size WxH --out <png>\narchr-player --list");
                return Ok(());
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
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
    app::run(Options {
        screen: start.unwrap_or(ScreenId::S07a),
        window: wanted,
    })
}

fn main() {
    if let Err(error) = main_() {
        eprintln!("archr-player: {error}");
        std::process::exit(1);
    }
}
