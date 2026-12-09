//! `overlay = layer`: the controls on a wlr-layer-shell surface of the
//! app's own Wayland connection, in the overlay layer above mpv's
//! fullscreen window, as the spike measured it (0-1 % CPU over the plain
//! video) and as archr-osd draws over games. Mapped only while the
//! controls show; touches and the pad go to whatever is below.
use super::controls::{ControlsFrame, ControlsSink};
use smithay_client_toolkit::reexports::client::{
    globals::registry_queue_init,
    protocol::{wl_output, wl_shm, wl_surface},
    Connection, EventQueue, QueueHandle,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};

/// The namespace the compositor sees (sway rules can match it).
const NAMESPACE: &str = "archr-player-osd";

pub struct LayerSink {
    conn: Connection,
    queue: EventQueue<Wl>,
    wl: Wl,
}

struct Wl {
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: Option<SlotPool>,
    surface: Option<Shown>,
}

struct Shown {
    layer: LayerSurface,
    size: (u32, u32),
    configured: bool,
}

impl LayerSink {
    /// Connects to the session's compositor (`WAYLAND_DISPLAY`); an error
    /// when there is none or it has no wlr-layer-shell.
    pub fn connect() -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("wayland: {e}"))?;
        let (globals, mut queue) = registry_queue_init(&conn).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let missing = |what| move |e| format!("{what} unavailable: {e}");
        let mut wl = Wl {
            registry: RegistryState::new(&globals),
            outputs: OutputState::new(&globals, &qh),
            compositor: CompositorState::bind(&globals, &qh).map_err(missing("wl_compositor"))?,
            layer_shell: LayerShell::bind(&globals, &qh).map_err(missing("wlr-layer-shell"))?,
            shm: Shm::bind(&globals, &qh).map_err(missing("wl_shm"))?,
            pool: None,
            surface: None,
        };
        queue.roundtrip(&mut wl).map_err(|e| e.to_string())?;
        Ok(LayerSink { conn, queue, wl })
    }

    /// Reads and handles what the compositor sent (configures, released
    /// buffers) without waiting.
    fn pump(&mut self) -> Result<(), String> {
        self.queue.flush().map_err(|e| e.to_string())?;
        if let Some(guard) = self.queue.prepare_read() {
            // Nothing to read is not an error.
            let _ = guard.read();
        }
        self.queue
            .dispatch_pending(&mut self.wl)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// A surface of `size` over the whole output, configured.
    fn surface(&mut self, size: (u32, u32)) -> Result<(), String> {
        let qh = self.queue.handle();
        let fresh = match &self.wl.surface {
            Some(s) => s.size != size,
            None => true,
        };
        if fresh {
            self.wl.surface = None;
            let surface = self.wl.compositor.create_surface(&qh);
            // An empty input region: nothing is taken from what is below.
            if let Ok(region) = Region::new(&self.wl.compositor) {
                surface.set_input_region(Some(region.wl_region()));
            }
            let layer = self.wl.layer_shell.create_layer_surface(
                &qh,
                surface,
                Layer::Overlay,
                Some(NAMESPACE),
                None,
            );
            layer.set_anchor(Anchor::TOP | Anchor::LEFT);
            layer.set_size(size.0, size.1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.set_exclusive_zone(-1);
            layer.commit();
            self.wl.surface = Some(Shown {
                layer,
                size,
                configured: false,
            });
        }
        // The first configure answers the first commit: one round trip
        // brings it (never a wait on the compositor with no end).
        if !self.wl.surface.as_ref().is_some_and(|s| s.configured) {
            self.queue
                .roundtrip(&mut self.wl)
                .map_err(|e| e.to_string())?;
        }
        if !self.wl.surface.as_ref().is_some_and(|s| s.configured) {
            self.wl.surface = None;
            return Err("layer surface: no configure from the compositor".into());
        }
        Ok(())
    }
}

impl ControlsSink for LayerSink {
    fn show(&mut self, f: &ControlsFrame) -> Result<(), String> {
        self.pump()?;
        self.surface((f.w, f.h))?;
        let len = (f.stride * f.h) as usize;
        let pool = match &mut self.wl.pool {
            Some(pool) => pool,
            // Two frames: one on screen, one being written.
            None => self
                .wl
                .pool
                .insert(SlotPool::new(len * 2, &self.wl.shm).map_err(|e| e.to_string())?),
        };
        let (buffer, canvas) = pool
            .create_buffer(
                f.w as i32,
                f.h as i32,
                f.stride as i32,
                wl_shm::Format::Argb8888,
            )
            .map_err(|e| e.to_string())?;
        canvas[..len].copy_from_slice(&f.bgra[..len]);
        let shown = self.wl.surface.as_ref().expect("configured above");
        let surface = shown.layer.wl_surface();
        surface.damage_buffer(0, 0, f.w as i32, f.h as i32);
        buffer.attach_to(surface).map_err(|e| e.to_string())?;
        shown.layer.commit();
        self.conn.flush().map_err(|e| e.to_string())
    }

    fn hide(&mut self) {
        // Dropping the layer surface unmaps and destroys it.
        self.wl.surface = None;
        let _ = self.conn.flush();
    }
}

impl LayerShellHandler for Wl {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.surface = None;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(s) = self.surface.as_mut().filter(|s| &s.layer == layer) {
            s.configured = true;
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
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Wl {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Wl {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_compositor!(Wl);
delegate_output!(Wl);
delegate_shm!(Wl);
delegate_layer!(Wl);
delegate_registry!(Wl);
