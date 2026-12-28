//! Where the Clássico draws: its Wayland window, or nowhere (`--headless`,
//! for scripted runs on a PC), and the PNG a script's SNAPSHOT writes.
use crate::{
    grid::Grid,
    pad::Pads,
    palette::Palette,
    wl::{blit, Wl},
};
use smithay_client_toolkit::reexports::client::{backend::WaylandError, EventQueue};
use std::{io::Write, os::fd::AsRawFd, path::Path, time::Duration};

pub enum Out {
    Wayland(Box<Wl>, EventQueue<Wl>),
    Headless((u32, u32)),
}

impl Out {
    /// The window, once sway has given it a size.
    pub fn wayland(app_id: &str) -> Result<Self, String> {
        let (mut wl, mut queue) = Wl::connect(app_id)?;
        while !wl.configured {
            queue
                .blocking_dispatch(&mut wl)
                .map_err(|e| e.to_string())?;
        }
        wl.configured = false;
        Ok(Self::Wayland(Box::new(wl), queue))
    }
    pub fn size(&self) -> (u32, u32) {
        match self {
            Self::Wayland(wl, _) => wl.size,
            Self::Headless(size) => *size,
        }
    }
    /// The window was resized since asked last.
    pub fn take_configured(&mut self) -> bool {
        match self {
            Self::Wayland(wl, _) => std::mem::take(&mut wl.configured),
            Self::Headless(_) => false,
        }
    }
    pub fn closed(&self) -> bool {
        matches!(self, Self::Wayland(wl, _) if wl.closed)
    }
    /// Keyboard keys since asked last (evdev codes, down or up).
    pub fn take_keys(&mut self) -> Vec<(u32, bool)> {
        match self {
            Self::Wayland(wl, _) => std::mem::take(&mut wl.keys),
            Self::Headless(_) => Vec::new(),
        }
    }
    pub fn present(&mut self, grid: &Grid, palette: &Palette) -> Result<(), String> {
        match self {
            Self::Wayland(wl, queue) => {
                wl.present(grid, palette)?;
                queue.flush().map_err(|e| e.to_string())
            }
            Self::Headless(_) => Ok(()),
        }
    }
    /// Waits up to `timeout` ms for Wayland or a pad, then reads what came.
    pub fn wait(
        &mut self,
        fds: &mut Vec<libc::pollfd>,
        pads: &Pads,
        timeout: u32,
    ) -> Result<(), String> {
        let (wl, queue) = match self {
            Self::Wayland(wl, queue) => (wl.as_mut(), queue),
            Self::Headless(_) => {
                std::thread::sleep(Duration::from_millis(u64::from(timeout)));
                return Ok(());
            }
        };
        queue.dispatch_pending(wl).map_err(|e| e.to_string())?;
        queue.flush().map_err(|e| e.to_string())?;
        let Some(guard) = queue.prepare_read() else {
            return queue
                .dispatch_pending(wl)
                .map(drop)
                .map_err(|e| e.to_string());
        };
        fds.clear();
        fds.extend(
            std::iter::once(guard.connection_fd().as_raw_fd())
                .chain(pads.fds())
                .map(|fd| libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                }),
        );
        // SAFETY: valid pollfd entries whose descriptors outlive the call.
        let ready =
            unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout as i32) };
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
            .dispatch_pending(wl)
            .map(drop)
            .map_err(|e| e.to_string())
    }
}

/// The screen as an RGB PNG of `size` (the grid at its scale, centred).
pub fn write_png(
    path: &Path,
    grid: &Grid,
    palette: &Palette,
    (w, h): (u32, u32),
) -> Result<(), String> {
    let mut xrgb = vec![0u8; (w * h * 4) as usize];
    blit(grid, palette, &mut xrgb, w, h, &mut Vec::new());
    let mut raw = Vec::with_capacity((w * 3 + 1) as usize * h as usize);
    for row in xrgb.chunks_exact((w * 4) as usize) {
        raw.push(0);
        for px in row.chunks_exact(4) {
            let v = u32::from_ne_bytes([px[0], px[1], px[2], px[3]]);
            raw.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&raw).map_err(|e| e.to_string())?;
    let data = z.finish().map_err(|e| e.to_string())?;
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], body: &[u8]| {
        png.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut crc = crc32fast::Hasher::new();
        crc.update(kind);
        crc.update(body);
        png.extend_from_slice(kind);
        png.extend_from_slice(body);
        png.extend_from_slice(&crc.finalize().to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend_from_slice(&w.to_be_bytes());
    head.extend_from_slice(&h.to_be_bytes());
    head.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &data);
    chunk(b"IEND", &[]);
    std::fs::write(path, png).map_err(|e| format!("{}: {e}", path.display()))
}
