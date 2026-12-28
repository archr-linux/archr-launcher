//! The Clássico's window under sway: one xdg toplevel, full screen, with
//! the full launcher's app_id (so sway's rules for it hold), and two
//! `wl_shm` buffers the grid is scaled into. No EGL, no GPU.
use crate::{grid::Grid, palette::Palette};
use smithay_client_toolkit::reexports::client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_seat, wl_shm, wl_surface},
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_output, delegate_registry, delegate_seat, delegate_shm,
    delegate_xdg_shell, delegate_xdg_window,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{Capability, SeatHandler, SeatState},
    shell::{
        xdg::{
            window::{Window as XdgWindow, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};

/// The Wayland side of the Clássico: its window and what came from it.
pub struct Wl {
    _compositor: CompositorState,
    _xdg: XdgShell,
    /// One scaled row, kept between frames.
    line: Vec<u8>,
    output: OutputState,
    registry: RegistryState,
    seat: SeatState,
    shm: Shm,
    window: XdgWindow,
    pool: Option<SlotPool>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    /// The size sway gave the window (0 until the first configure).
    pub size: (u32, u32),
    /// A configure came: the screen must be drawn again.
    pub configured: bool,
    pub closed: bool,
    /// Keyboard keys (evdev codes) gone down (true) or up since read.
    pub keys: Vec<(u32, bool)>,
}

impl Wl {
    pub fn connect(app_id: &str) -> Result<(Self, EventQueue<Self>), String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("wayland: {e}"))?;
        let (globals, queue) = registry_queue_init::<Self>(&conn).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let compositor = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
        let xdg = XdgShell::bind(&globals, &qh).map_err(|e| e.to_string())?;
        let shm = Shm::bind(&globals, &qh).map_err(|e| e.to_string())?;
        let surface = compositor.create_surface(&qh);
        let window = xdg.create_window(surface, WindowDecorations::None, &qh);
        window.set_title(app_id);
        window.set_app_id(app_id);
        window.set_fullscreen(None);
        window.commit();
        let wl = Self {
            _compositor: compositor,
            _xdg: xdg,
            line: Vec::new(),
            output: OutputState::new(&globals, &qh),
            registry: RegistryState::new(&globals),
            seat: SeatState::new(&globals, &qh),
            shm,
            window,
            pool: None,
            keyboard: None,
            size: (0, 0),
            configured: false,
            closed: false,
            keys: Vec::new(),
        };
        Ok((wl, queue))
    }

    /// Scales `grid` into a buffer in `palette` and shows it.
    pub fn present(&mut self, grid: &Grid, palette: &Palette) -> Result<(), String> {
        let (w, h) = self.size;
        if w == 0 || h == 0 {
            return Ok(());
        }
        let stride = w as i32 * 4;
        let len = (stride * h as i32) as usize;
        let pool = match &mut self.pool {
            Some(pool) => pool,
            None => self
                .pool
                .insert(SlotPool::new(len * 2, &self.shm).map_err(|e| e.to_string())?),
        };
        let (buffer, canvas) = pool
            .create_buffer(w as i32, h as i32, stride, wl_shm::Format::Xrgb8888)
            .map_err(|e| e.to_string())?;
        blit(grid, palette, canvas, w, h, &mut self.line);
        let surface = self.window.wl_surface();
        surface.damage_buffer(0, 0, w as i32, h as i32);
        buffer.attach_to(surface).map_err(|e| e.to_string())?;
        self.window.commit();
        Ok(())
    }
}

/// The grid at its whole scale, centred, into XRGB8888 `canvas` of `w`×`h`.
pub fn blit(grid: &Grid, palette: &Palette, canvas: &mut [u8], w: u32, h: u32, line: &mut Vec<u8>) {
    let tones = palette.xrgb();
    let s = grid.scale as usize;
    let (w, h) = (w as usize, h as usize);
    let ox = (w - grid.w as usize * s) / 2;
    let oy = (h - grid.h as usize * s) / 2;
    let background = tones[0].to_ne_bytes();
    for px in canvas.chunks_exact_mut(4) {
        px.copy_from_slice(&background);
    }
    line.resize(grid.w as usize * s * 4, 0);
    for gy in 0..grid.h as usize {
        let row = &grid.px[gy * grid.w as usize..(gy + 1) * grid.w as usize];
        for (gx, tone) in row.iter().enumerate() {
            let px = tones[usize::from(*tone & 3)].to_ne_bytes();
            for k in 0..s {
                line[(gx * s + k) * 4..(gx * s + k) * 4 + 4].copy_from_slice(&px);
            }
        }
        for k in 0..s {
            let y = oy + gy * s + k;
            let at = (y * w + ox) * 4;
            canvas[at..at + line.len()].copy_from_slice(line);
        }
    }
}

impl CompositorHandler for Wl {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Wl {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl WindowHandler for Wl {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &XdgWindow) {
        self.closed = true;
    }
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &XdgWindow,
        configure: WindowConfigure,
        _: u32,
    ) {
        let size = (
            configure.new_size.0.map_or(640, |v| v.get()),
            configure.new_size.1.map_or(480, |v| v.get()),
        );
        if size != self.size {
            self.pool = None;
        }
        self.size = size;
        self.configured = true;
    }
}

impl ShmHandler for Wl {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl SeatHandler for Wl {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = Some(seat.get_keyboard(qh, ()));
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            if let Some(keyboard) = self.keyboard.take() {
                keyboard.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

/// The keyboard's raw keys (evdev codes): enough for the arrows, Enter,
/// Backspace and the letters the launcher reads; no keymap needed.
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Wl {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(key_state),
                ..
            } => state
                .keys
                .push((key, key_state == wl_keyboard::KeyState::Pressed)),
            // Focus lost: every key counts as up.
            wl_keyboard::Event::Leave { .. } => state.keys.push((u32::MAX, false)),
            _ => {}
        }
    }
}

impl ProvidesRegistryState for Wl {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(Wl);
delegate_output!(Wl);
delegate_shm!(Wl);
delegate_seat!(Wl);
delegate_xdg_shell!(Wl);
delegate_xdg_window!(Wl);
delegate_registry!(Wl);
