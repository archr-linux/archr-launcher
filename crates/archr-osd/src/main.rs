//! archr-osd: the volume/brightness pill and the battery card, drawn over
//! everything, games included.
//!
//!   archr-osd                      run the overlay (from the sway session)
//!   archr-osd send volume 60 [muted]
//!   archr-osd send brightness 40   exit 1 when no overlay is listening
//!   archr-osd send battery-low 10
//!   archr-osd send battery 3 LEFT TOTAL game|menu
//!   archr-osd send report start|done|failed
//!   archr-osd send support wait MINUTES|ok|off
mod card;
mod look;
mod overlay;
mod pill;
mod prepare;
mod proto;
mod support;

use smithay_client_toolkit::reexports::client::{
    backend::WaylandError, globals::registry_queue_init, Connection,
};
use std::{
    os::{fd::AsRawFd, unix::fs::PermissionsExt, unix::net::UnixDatagram},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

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
    let mut sleep: Option<Duration> = None;
    loop {
        queue
            .dispatch_pending(&mut overlay)
            .map_err(|e| e.to_string())?;
        queue.flush().map_err(|e| e.to_string())?;
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let mut fds =
            [guard.connection_fd().as_raw_fd(), socket.as_raw_fd()].map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
        let timeout = sleep.map_or(-1, |d| d.as_millis().clamp(1, i32::MAX as u128) as i32);
        // SAFETY: two valid pollfd entries, both descriptors outlive the call.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) };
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
        sleep = overlay.tick();
    }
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
