//! archr-osd: the volume/brightness pill, the battery card and Arch
//! Player's mini-player (L3+R3), drawn over everything, games included.
//!
//!   archr-osd                      run the overlay (from the sway session)
//!   archr-osd send volume 60 [muted]
//!   archr-osd send brightness 40   exit 1 when no overlay is listening
//!   archr-osd send battery-low 10
//!   archr-osd send battery 3 LEFT TOTAL game|menu
//!   archr-osd send report start|done|failed
//!   archr-osd send support wait MINUTES|ok|off
mod card;
mod cover;
mod look;
mod mini;
mod overlay;
mod pads;
mod pill;
mod player_link;
mod prepare;
mod proto;
mod radio_panel;
mod retroarch;
mod support;
mod tuya_panel;

use smithay_client_toolkit::reexports::client::{
    backend::WaylandError, globals::registry_queue_init, Connection,
};
use std::{
    os::{fd::AsRawFd, unix::fs::PermissionsExt, unix::net::UnixDatagram},
    path::PathBuf,
    process::ExitCode,
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
    time::{Duration, Instant},
};

/// Set by SIGTERM/SIGINT: the loop returns, and the pads' Drop releases a
/// grab before the process ends.
static STOP: AtomicBool = AtomicBool::new(false);
/// The write end of a pipe the loop polls: a signal that lands just before
/// poll still wakes it.
static STOP_PIPE: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
    let fd = STOP_PIPE.load(Ordering::Relaxed);
    if fd >= 0 {
        // SAFETY: write(2) is async-signal-safe; a full pipe is fine.
        unsafe { libc::write(fd, [1u8].as_ptr().cast(), 1) };
    }
}

/// Catches SIGTERM and SIGINT; returns the pipe's read end to poll.
fn catch_stop() -> Option<std::os::fd::OwnedFd> {
    use std::os::fd::FromRawFd;
    let mut ends = [-1; 2];
    // SAFETY: pipe2 fills two fds.
    let read = if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } == 0
    {
        STOP_PIPE.store(ends[1], Ordering::Relaxed);
        // SAFETY: pipe2 returned it; the write end stays open for the
        // handler until the process ends.
        Some(unsafe { std::os::fd::OwnedFd::from_raw_fd(ends[0]) })
    } else {
        None
    };
    for signal in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: the handler only touches an atomic and write(2).
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_stop as *const () as usize;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(signal, &action, std::ptr::null_mut());
        }
    }
    read
}

fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/run".into());
    PathBuf::from(dir).join("archr-osd.sock")
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None => serve(),
        Some("send") => send(&args[1..].join(" ")),
        Some(_) => Err("usage: archr-osd [send volume N [muted] | send brightness N]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("archr-osd: {e}");
            ExitCode::FAILURE
        }
    }
}

fn send(text: &str) -> Result<(), String> {
    if proto::parse_notice(text).is_none()
        && proto::parse_prepare(text).is_none()
        && proto::parse_support(text).is_none()
    {
        return Err(format!("malformed message {text:?}"));
    }
    let path = socket_path();
    let socket = UnixDatagram::unbound().map_err(|e| e.to_string())?;
    socket
        .send_to(text.as_bytes(), &path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}

fn bind() -> Result<UnixDatagram, String> {
    let path = socket_path();
    if UnixDatagram::unbound()
        .and_then(|s| s.connect(&path))
        .is_ok()
    {
        return Err(format!("already running on {}", path.display()));
    }
    let _ = std::fs::remove_file(&path);
    let socket = UnixDatagram::bind(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .and_then(|()| socket.set_nonblocking(true))
        .map_err(|e| e.to_string())?;
    Ok(socket)
}

/// The latest well-formed messages waiting on the socket, as their parts.
type Drained = (
    Option<proto::Message>,
    Option<proto::Alert>,
    Option<Option<proto::Prepare>>,
    Option<proto::Support>,
);
/// The latest well-formed pill, card and prepare messages on the socket.
fn drain(socket: &UnixDatagram) -> Drained {
    let mut buf = [0u8; 1024];
    let (mut pill, mut card, mut prepare, mut support) = (None, None, None, None);
    while let Ok(n) = socket.recv(&mut buf) {
        let text = std::str::from_utf8(&buf[..n]).unwrap_or("");
        match proto::parse_notice(text) {
            Some(proto::Notice::Level(m)) => pill = Some(m),
            Some(proto::Notice::Alert(a)) => card = Some(a),
            None => {
                if let Some(screen) = proto::parse_prepare(text) {
                    prepare = Some(screen);
                } else if let Some(shown) = proto::parse_support(text) {
                    support = Some(shown);
                }
            }
        }
    }
    (pill, card, prepare, support)
}

fn serve() -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| format!("wayland: {e}"))?;
    let socket = bind()?;
    let (globals, mut queue) = registry_queue_init(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let mut overlay = overlay::Overlay::new(&globals, &qh)?;
    let stop = catch_stop();
    let mut player = mini::Controller::new(pads::Pads::open(), Box::new(player_link::connect));
    let mut sleep: Option<Duration> = None;
    let mut fds: Vec<libc::pollfd> = Vec::new();
    while !STOP.load(Ordering::Relaxed) {
        queue
            .dispatch_pending(&mut overlay)
            .map_err(|e| e.to_string())?;
        queue.flush().map_err(|e| e.to_string())?;
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        // Wayland, the socket, the stop pipe, then the pads (only read,
        // never grabbed, while the card is closed) and their hotplug watch.
        fds.clear();
        let stop_fd = stop.as_ref().map_or(-1, |fd| fd.as_raw_fd());
        fds.extend(
            [
                guard.connection_fd().as_raw_fd(),
                socket.as_raw_fd(),
                stop_fd,
            ]
            .into_iter()
            .chain(player.pads.fds())
            .map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            }),
        );
        let timeout = sleep.map_or(-1, |d| d.as_millis().clamp(1, i32::MAX as u128) as i32);
        // SAFETY: valid pollfd entries whose descriptors outlive the call.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
        if ready > 0 && fds[0].revents != 0 {
            if let Err(e) = guard.read() {
                if !matches!(&e, WaylandError::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock)
                {
                    return Err(format!("wayland: {e}"));
                }
            }
        } else {
            drop(guard);
        }
        queue
            .dispatch_pending(&mut overlay)
            .map_err(|e| e.to_string())?;
        if ready > 0 && fds[1].revents != 0 {
            let (pill, card, prepare, support) = drain(&socket);
            if let Some(support) = support {
                overlay.show_support(support, &qh);
            }
            if let Some(message) = pill {
                overlay.show(message, &qh);
            }
            if let Some(screen) = prepare {
                overlay.show_prepare(screen, &qh);
            }
            if let Some(alert) = card {
                overlay.show_card(alert, &qh);
            }
        }
        let now = Instant::now();
        if ready > 0 && fds[3..].iter().any(|fd| fd.revents != 0) {
            player.set_cover_side(overlay.mini_cover_side());
            player.pads_ready(now);
        }
        let wake = player.tick(now);
        if player.take_dirty() {
            let state = player.mini.as_ref().map(|m| (m, &player.status));
            overlay.show_mini(state, &qh);
        }
        sleep = [overlay.tick(), wake].into_iter().flatten().min();
    }
    player.close("archr-osd is stopping");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drain_keeps_the_latest_valid_message() {
        let (a, b) = UnixDatagram::pair().unwrap();
        b.set_nonblocking(true).unwrap();
        assert_eq!(drain(&b), (None, None, None, None));
        for text in [
            "volume 10",
            "garbage",
            "brightness 40",
            "volume 6.5",
            "\u{ff}",
        ] {
            a.send(text.as_bytes()).unwrap();
        }
        a.send(&[0xff, 0xfe]).unwrap();
        assert_eq!(drain(&b), (proto::parse("brightness 40"), None, None, None));
        assert_eq!(drain(&b), (None, None, None, None));
        a.send(b"battery 3 2 8 game").unwrap();
        assert!(matches!(
            drain(&b),
            (None, Some(proto::Alert::Battery(c)), None, None) if c.level == 3
        ));
        // A prepare screen is longer than the other messages.
        let long = format!(
            "prepare\t{}\tdebian|runtime:mono-6.12\t1\t1\t2\t3\t1",
            "A long game name ".repeat(4)
        );
        a.send(long.as_bytes()).unwrap();
        assert!(matches!(drain(&b), (None, None, Some(Some(p)), None) if p.current == 1));
        a.send(b"prepare end").unwrap();
        assert_eq!(drain(&b), (None, None, Some(None), None));
        a.send(b"support wait 54").unwrap();
        a.send(b"support ok").unwrap();
        assert_eq!(
            drain(&b),
            (None, None, None, Some(proto::Support::Connected))
        );
    }
}
