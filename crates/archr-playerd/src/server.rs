//! The socket server: one thread, poll(2) over the listener and up to
//! MAX_CLIENTS connections, the player ticked every loop.

use crate::engine::Engine;
use crate::state::{ClientId, Player, Power};
use archr_player_proto::{decode_request, encode, Command, Event, Reply, MAX_LINE};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::Instant;

pub const MAX_CLIENTS: usize = 8;
/// A subscriber this far behind is dropped instead of buffered without end.
const MAX_OUT: usize = 4 * MAX_LINE;
/// Loop period while playing (position events, end of file) and idle.
const TICK_PLAYING_MS: i32 = 100;
const TICK_IDLE_MS: i32 = 1000;

struct Conn {
    id: ClientId,
    stream: UnixStream,
    input: Vec<u8>,
    out: Vec<u8>,
    subscribed: bool,
    dead: bool,
}

/// Refuses when a daemon already answers on `path`; replaces a stale file.
fn bind(path: &Path) -> io::Result<UnixListener> {
    if UnixStream::connect(path).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            format!("already running on {}", path.display()),
        ));
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn with_id(reply: Reply, id: u64) -> Reply {
    match reply {
        Reply::Ok { .. } => Reply::Ok { id },
        Reply::Err { error, .. } => Reply::Err { id, error },
        Reply::State { state, .. } => Reply::State { id, state },
    }
}

/// Serves until an error, or until the daemon's file was replaced by an
/// update and it is idle (`Player::restart_due`): then Ok, and main exits
/// with `upgrade::EXIT_UPGRADED` for systemd to start the new file.
pub fn serve<E: Engine, P: Power>(path: &Path, mut player: Player<E, P>) -> io::Result<()> {
    let listener = bind(path)?;
    let mut exe_checked = Instant::now();
    let mut conns: Vec<Conn> = Vec::with_capacity(MAX_CLIENTS);
    let mut fds: Vec<libc::pollfd> = Vec::with_capacity(MAX_CLIENTS + 1);
    let mut events: Vec<Event> = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    let mut next_id = 1u64;
    loop {
        fds.clear();
        fds.push(libc::pollfd {
            fd: listener.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        });
        for c in &conns {
            let out = if c.out.is_empty() { 0 } else { libc::POLLOUT };
            fds.push(libc::pollfd {
                fd: c.stream.as_raw_fd(),
                events: libc::POLLIN | out,
                revents: 0,
            });
        }
        // Soloist's WebSocket wakes the loop too (plan 4).
        let spotify_fd = player.spotify_fd();
        if let Some(fd) = spotify_fd {
            fds.push(libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
        }
        // Casa Smart's worker too: a change of its own wakes the loop.
        if let Some(fd) = player.tuya_fd() {
            fds.push(libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
        }
        let timeout = if player.snapshot().playing {
            TICK_PLAYING_MS
        } else {
            TICK_IDLE_MS
        };
        // SAFETY: fds is a valid array of fds.len() pollfd structs.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
        if n < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return Err(io::Error::last_os_error());
        }
        let now = Instant::now();
        player.drain_tuya_wake();

        for (c, fd) in conns.iter_mut().zip(&fds[1..]) {
            if fd.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
                read_requests(c, &mut chunk, &mut player, now);
            }
        }

        if fds[0].revents & libc::POLLIN != 0 {
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // Over the limit: dropped here, the client sees EOF.
                        if conns.len() >= MAX_CLIENTS || stream.set_nonblocking(true).is_err() {
                            continue;
                        }
                        conns.push(Conn {
                            id: ClientId(next_id),
                            stream,
                            input: Vec::new(),
                            out: Vec::new(),
                            subscribed: false,
                            dead: false,
                        });
                        next_id += 1;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        log::warn!("accept: {e}");
                        break;
                    }
                }
            }
        }

        player.set_app_connected(conns.iter().any(|c| c.subscribed && !c.dead));
        events.extend(player.tick(now));
        if now.duration_since(exe_checked) >= crate::upgrade::CHECK_EVERY {
            exe_checked = now;
            if player.restart_due(crate::upgrade::exe_replaced()) {
                log::info!("replaced by an update and idle: restarting into the new file");
                player.save_before_exit(now);
                let _ = std::fs::remove_file(path);
                return Ok(());
            }
        }
        conns.retain_mut(|c| {
            if c.dead {
                events.extend(player.client_gone(c.id));
            }
            !c.dead
        });
        for e in events.drain(..) {
            let line = encode(&e);
            for c in conns.iter_mut().filter(|c| c.subscribed) {
                c.out.extend_from_slice(line.as_bytes());
            }
        }
        for c in conns.iter_mut() {
            flush(c);
        }
        conns.retain_mut(|c| {
            if c.dead {
                events.extend(player.client_gone(c.id));
            }
            !c.dead
        });
    }
}

/// Reads what the client sent and answers every complete line. EOF, an
/// error or a line over MAX_LINE marks the client dead.
fn read_requests<E: Engine, P: Power>(
    c: &mut Conn,
    chunk: &mut [u8],
    player: &mut Player<E, P>,
    now: Instant,
) {
    loop {
        match c.stream.read(chunk) {
            Ok(0) => {
                c.dead = true;
                return;
            }
            Ok(n) => {
                c.input.extend_from_slice(&chunk[..n]);
                while let Some(nl) = c.input.iter().position(|&b| b == b'\n') {
                    if nl > MAX_LINE {
                        c.dead = true;
                        return;
                    }
                    let reply = match std::str::from_utf8(&c.input[..nl])
                        .map_err(|e| e.to_string())
                        .and_then(decode_request)
                    {
                        Ok(req) => {
                            if req.cmd == Command::Subscribe {
                                c.subscribed = true;
                            }
                            with_id(player.handle(c.id, req.cmd, now), req.id)
                        }
                        Err(error) => Reply::Err { id: 0, error },
                    };
                    c.out.extend_from_slice(encode(&reply).as_bytes());
                    c.input.drain(..=nl);
                }
                if c.input.len() > MAX_LINE {
                    c.dead = true;
                    return;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => {
                c.dead = true;
                return;
            }
        }
    }
}

fn flush(c: &mut Conn) {
    if c.out.len() > MAX_OUT {
        c.dead = true;
        return;
    }
    while !c.out.is_empty() {
        match c.stream.write(&c.out) {
            Ok(0) => {
                c.dead = true;
                return;
            }
            Ok(n) => {
                c.out.drain(..n);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => {
                c.dead = true;
                return;
            }
        }
    }
}
