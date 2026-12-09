//! The wlr-layer-shell surfaces: mapped only while the pill, the battery
//! card or the mini-player is visible.
use crate::card::{self, Assets, Card};
use crate::look::{self, Edge, Look};
use crate::mini::{self, Mini, Status, View};
use crate::pill::{self, Geometry, Painter, Timeline};
use crate::proto::{Alert, Icon, Message, Prepare, Support};
use smithay_client_toolkit::reexports::client::{
    globals::GlobalList,
    protocol::{wl_output, wl_shm, wl_surface},
    Connection, QueueHandle,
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
use std::time::{Duration, Instant};

struct Shown {
    layer: LayerSurface,
    configured: bool,
    timeline: Timeline,
    shown_at: Instant,
    changed_at: Instant,
    /// What the last committed frame shows: icon, fill edge and opacity.
    drawn: Option<(Icon, u32, u8)>,
}

/// What the full-screen surface shows.
enum Content {
    Card(Card),
    Prepare(Prepare),
}

struct CardShown {
    layer: LayerSurface,
    configured: bool,
    card: Content,
    hold: Duration,
    shown_at: Instant,
    changed_at: Instant,
    size: (u32, u32),
}

/// The mini-player card (S24a): its own full-screen surface, so a battery
/// card never takes it away while the pads are grabbed; drawn only when
/// what it shows changes.
struct MiniShown {
    layer: LayerSurface,
    configured: bool,
    view: View,
    drawn: bool,
    size: (u32, u32),
}

/// Remote support's pill: what it shows, drawn once per change.
struct SupportShown {
    layer: LayerSurface,
    configured: bool,
    text: String,
    dot: [u8; 3],
    size: (u32, u32),
    drawn: bool,
    /// The last message: the pill goes `support::TIMEOUT` after it.
    heard: Instant,
}

pub struct Overlay {
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: Option<SlotPool>,
    painter: Option<Painter>,
    shown: Option<Shown>,
    assets: Assets,
    card_pool: Option<SlotPool>,
    card: Option<CardShown>,
    look: Look,
    watch: look::Watch,
    support: Option<SupportShown>,
    support_pool: Option<SlotPool>,
    mini: Option<MiniShown>,
    mini_pool: Option<SlotPool>,
}

impl Overlay {
    pub fn new(globals: &GlobalList, qh: &QueueHandle<Self>) -> Result<Self, String> {
        let missing = |what| move |e| format!("{what} unavailable: {e}");
        Ok(Self {
            registry: RegistryState::new(globals),
            outputs: OutputState::new(globals, qh),
            compositor: CompositorState::bind(globals, qh).map_err(missing("wl_compositor"))?,
            layer_shell: LayerShell::bind(globals, qh).map_err(missing("wlr-layer-shell"))?,
            shm: Shm::bind(globals, qh).map_err(missing("wl_shm"))?,
            pool: None,
            painter: None,
            shown: None,
            assets: Assets::load(
                std::path::Path::new("/usr/share/archr-launcher"),
                std::path::Path::new("/storage/.config/system/configs/system.cfg"),
            ),
            card_pool: None,
            card: None,
            look: Look::default(),
            watch: look::Watch::new(look::PATH),
            support: None,
            support_pool: None,
            mini: None,
            mini_pool: None,
        })
    }

    /// The launcher's theme, read again when it changed: checked as
    /// something is about to show, so a change applies from the next one.
    fn restyle(&mut self) {
        if let Some(look) = self.watch.poll() {
            self.assets.restyle(&look);
            self.look = look;
        }
    }

    /// The side the mini-player's cover is decoded at on this output.
    pub fn mini_cover_side(&self) -> u32 {
        let (w, h) = self.output_size();
        mini::cover_side((w.max(1) as u32, h.max(1) as u32))
    }

    fn output_size(&self) -> (i32, i32) {
        let output = self.outputs.outputs().next();
        output
            .and_then(|o| self.outputs.info(&o))
            .and_then(|info| info.logical_size)
            .unwrap_or((640, 480))
    }

    pub fn show(&mut self, message: Message, qh: &QueueHandle<Self>) {
        let now = Instant::now();
        if let Some(shown) = &mut self.shown {
            let since = now - shown.changed_at;
            shown.timeline.retarget(message.icon, message.level, since);
            shown.changed_at = now;
            return;
        }
        self.restyle();
        let (w, h) = self.output_size();
        let level = self.look.level;
        let geometry = Geometry::for_output(w, h, &level);
        if self.painter.as_ref().map(|p| (p.geometry, p.level)) != Some((geometry, level)) {
            self.painter = Some(Painter::new(geometry, level));
        }
        let surface = self.compositor.create_surface(qh);
        // An empty input region: touches and clicks go to whatever is below.
        if let Ok(region) = Region::new(&self.compositor) {
            surface.set_input_region(Some(region.wl_region()));
        }
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("archr-osd"),
            None,
        );
        layer.set_anchor(match level.edge {
            Edge::Right => Anchor::RIGHT,
            Edge::Left => Anchor::LEFT,
            Edge::Top => Anchor::TOP,
            Edge::Bottom => Anchor::BOTTOM,
        });
        layer.set_size(geometry.width, geometry.height);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        layer.commit();
        self.shown = Some(Shown {
            layer,
            configured: false,
            timeline: Timeline::new(message.icon, message.level),
            shown_at: now,
            changed_at: now,
            drawn: None,
        });
    }

    /// The battery card, centered over the whole output; a new message
    /// replaces its text and keeps it up.
    pub fn show_card(&mut self, alert: Alert, qh: &QueueHandle<Self>) {
        if self.card.is_none() {
            self.restyle();
        }
        let card = self.assets.card(alert);
        let hold = if card.critical {
            card::HOLD
        } else {
            card::HOLD_LOW
        };
        self.show_content(Content::Card(card), hold, qh);
    }

    /// Remote support's pill at the top; `Off` takes it away. The same
    /// message again only keeps it up.
    pub fn show_support(&mut self, support: Support, qh: &QueueHandle<Self>) {
        if self.support.is_none() {
            self.restyle();
        }
        let Some((text, dot)) = crate::support::content(support, &self.assets) else {
            self.support = None;
            return;
        };
        let now = Instant::now();
        let output = self.output_size();
        let size = crate::support::size(output, &text, &self.assets);
        if let Some(shown) = &mut self.support {
            shown.heard = now;
            if shown.text != text || shown.dot != dot || shown.size != size {
                shown.layer.set_size(size.0, size.1);
                shown.layer.commit();
                (shown.text, shown.dot, shown.size, shown.drawn) = (text, dot, size, false);
            }
            return;
        }
        let surface = self.compositor.create_surface(qh);
        if let Ok(region) = Region::new(&self.compositor) {
            surface.set_input_region(Some(region.wl_region()));
        }
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("archr-osd-support"),
            None,
        );
        layer.set_anchor(Anchor::TOP);
        layer.set_size(size.0, size.1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        layer.commit();
        self.support = Some(SupportShown {
            layer,
            configured: false,
            text,
            dot,
            size,
            drawn: false,
            heard: now,
        });
    }

    fn support_tick(&mut self) -> Option<Duration> {
        let output = self.output_size();
        let shown = self.support.as_mut()?;
        let since = shown.heard.elapsed();
        if since >= crate::support::TIMEOUT {
            self.support = None;
            return None;
        }
        let next = crate::support::TIMEOUT - since;
        if !shown.configured || shown.drawn {
            return Some(next);
        }
        let frame = crate::support::render(&shown.text, shown.dot, &self.assets, output);
        let (w, h) = (frame.width(), frame.height());
        let pool = match &mut self.support_pool {
            Some(pool) => pool,
            None => match SlotPool::new(frame.data().len(), &self.shm) {
                Ok(pool) => self.support_pool.insert(pool),
                Err(e) => {
                    eprintln!("archr-osd: shm pool: {e}");
                    return Some(next);
                }
            },
        };
        let Ok((buffer, canvas)) =
            pool.create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888)
        else {
            return Some(next);
        };
        for (dst, src) in canvas.chunks_exact_mut(4).zip(frame.data().chunks_exact(4)) {
            dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
        }
        let surface = shown.layer.wl_surface();
        surface.damage_buffer(0, 0, w as i32, h as i32);
        if buffer.attach_to(surface).is_ok() {
            shown.layer.commit();
            shown.drawn = true;
        }
        Some(next)
    }

    /// The mini-player as the card is now; `None` takes it away (and frees
    /// its buffers: it is up only while someone uses it).
    pub fn show_mini(&mut self, state: Option<(&Mini, &Status)>, qh: &QueueHandle<Self>) {
        let Some((card, status)) = state else {
            self.mini = None;
            self.mini_pool = None;
            return;
        };
        if self.mini.is_none() {
            self.restyle();
        }
        let view = mini::view(card, status, &self.assets);
        if let Some(shown) = &mut self.mini {
            if shown.view != view {
                (shown.view, shown.drawn) = (view, false);
            }
            return;
        }
        let (w, h) = self.output_size();
        let surface = self.compositor.create_surface(qh);
        if let Ok(region) = Region::new(&self.compositor) {
            surface.set_input_region(Some(region.wl_region()));
        }
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("archr-osd-mini"),
            None,
        );
        layer.set_size(w as u32, h as u32);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        layer.commit();
        self.mini = Some(MiniShown {
            layer,
            configured: false,
            view,
            drawn: false,
            size: (w.max(1) as u32, h.max(1) as u32),
        });
    }

    fn mini_tick(&mut self) {
        let Some(shown) = self.mini.as_mut().filter(|s| s.configured && !s.drawn) else {
            return;
        };
        let frame = mini::render(&shown.view, &self.assets, shown.size);
        let (w, h) = shown.size;
        let pool = match &mut self.mini_pool {
            Some(pool) => pool,
            None => match SlotPool::new(frame.data().len(), &self.shm) {
                Ok(pool) => self.mini_pool.insert(pool),
                Err(e) => {
                    eprintln!("archr-osd: shm pool: {e}");
                    return;
                }
            },
        };
        let Ok((buffer, canvas)) =
            pool.create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        for (dst, src) in canvas.chunks_exact_mut(4).zip(frame.data().chunks_exact(4)) {
            dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
        }
        let surface = shown.layer.wl_surface();
        surface.damage_buffer(0, 0, w as i32, h as i32);
        if buffer.attach_to(surface).is_ok() {
            shown.layer.commit();
            shown.drawn = true;
        }
    }

    /// The screen before a game; `None` takes it away (it fades).
    pub fn show_prepare(&mut self, prepare: Option<Prepare>, qh: &QueueHandle<Self>) {
        match prepare {
            Some(prepare) => {
                self.show_content(Content::Prepare(prepare), crate::prepare::HOLD, qh);
            }
            None => {
                if let Some(shown) = self
                    .card
                    .as_mut()
                    .filter(|s| matches!(s.card, Content::Prepare(_)))
                {
                    shown.hold = Duration::ZERO;
                    shown.changed_at = Instant::now();
                }
            }
        }
    }

    fn show_content(&mut self, card: Content, hold: Duration, qh: &QueueHandle<Self>) {
        let now = Instant::now();
        if self.card.is_none() {
            self.restyle();
        }
        if let Some(shown) = &mut self.card {
            shown.card = card;
            shown.hold = hold;
            shown.changed_at = now;
            return;
        }
        let (w, h) = self.output_size();
        let surface = self.compositor.create_surface(qh);
        if let Ok(region) = Region::new(&self.compositor) {
            surface.set_input_region(Some(region.wl_region()));
        }
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("archr-osd"),
            None,
        );
        layer.set_size(w as u32, h as u32);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        layer.commit();
        self.card = Some(CardShown {
            layer,
            configured: false,
            card,
            hold,
            shown_at: now,
            changed_at: now,
            size: (w.max(1) as u32, h.max(1) as u32),
        });
    }

    fn card_tick(&mut self) -> Option<Duration> {
        let shown = self.card.as_ref()?;
        let now = Instant::now();
        let (since_shown, since_change) = (now - shown.shown_at, now - shown.changed_at);
        if since_change >= shown.hold + pill::FADE_OUT {
            self.card = None;
            return None;
        }
        const FRAME: Duration = Duration::from_millis(16);
        let next = if since_shown < pill::FADE_IN || since_change >= shown.hold {
            FRAME
        } else {
            shown.hold - since_change
        };
        if !shown.configured {
            return Some(next);
        }
        let fade_in = since_shown.as_secs_f32() / pill::FADE_IN.as_secs_f32();
        let fade_out = 1.0
            - since_change.saturating_sub(shown.hold).as_secs_f32() / pill::FADE_OUT.as_secs_f32();
        let opacity = fade_in.min(fade_out).clamp(0.0, 1.0);
        let frame = match &shown.card {
            Content::Card(card) => card::render(card, &self.assets, shown.size, opacity),
            Content::Prepare(screen) => {
                crate::prepare::render(screen, &self.assets, shown.size, opacity)
            }
        };
        let (w, h) = shown.size;
        let pool = match &mut self.card_pool {
            Some(pool) => pool,
            None => match SlotPool::new(frame.data().len(), &self.shm) {
                Ok(pool) => self.card_pool.insert(pool),
                Err(e) => {
                    eprintln!("archr-osd: shm pool: {e}");
                    return Some(next);
                }
            },
        };
        let Ok((buffer, canvas)) =
            pool.create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888)
        else {
            return Some(next);
        };
        for (dst, src) in canvas.chunks_exact_mut(4).zip(frame.data().chunks_exact(4)) {
            dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
        }
        let surface = shown.layer.wl_surface();
        surface.damage_buffer(0, 0, w as i32, h as i32);
        if buffer.attach_to(surface).is_ok() {
            shown.layer.commit();
        }
        Some(next)
    }

    /// Draws the current frames or unmaps finished surfaces; returns how
    /// long the event loop may sleep (None: until the next message).
    pub fn tick(&mut self) -> Option<Duration> {
        let card = self.card_tick();
        let pill = self.pill_tick();
        let support = self.support_tick();
        self.mini_tick();
        [card, pill, support].into_iter().flatten().min()
    }

    fn pill_tick(&mut self) -> Option<Duration> {
        let shown = self.shown.as_mut()?;
        let now = Instant::now();
        let (since_shown, since_change) = (now - shown.shown_at, now - shown.changed_at);
        let Some(next) = pill::next_frame(since_shown, since_change) else {
            self.shown = None;
            return None;
        };
        if !shown.configured {
            return Some(next);
        }
        let painter = self.painter.as_ref()?;
        let g = painter.geometry;
        let (level, opacity) = (
            shown.timeline.level(since_change),
            pill::opacity(since_shown, since_change),
        );
        // The fill moves by whole pixels: most frames of a glide repeat the last one.
        let look = (
            shown.timeline.icon,
            g.fill_edge(level) as u32,
            (opacity * 255.0) as u8,
        );
        if shown.drawn == Some(look) {
            return Some(next);
        }
        let frame = painter.paint(look.0, level, opacity);
        let stride = g.width as i32 * 4;
        let pool = match &mut self.pool {
            Some(pool) => pool,
            None => match SlotPool::new(frame.data().len(), &self.shm) {
                Ok(pool) => self.pool.insert(pool),
                Err(e) => {
                    eprintln!("archr-osd: shm pool: {e}");
                    return Some(next);
                }
            },
        };
        let format = wl_shm::Format::Argb8888;
        let Ok((buffer, canvas)) =
            pool.create_buffer(g.width as i32, g.height as i32, stride, format)
        else {
            return Some(next);
        };
        // tiny-skia is premultiplied RGBA; ARGB8888 is premultiplied BGRA in memory.
        for (dst, src) in canvas.chunks_exact_mut(4).zip(frame.data().chunks_exact(4)) {
            dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
        }
        let surface = shown.layer.wl_surface();
        surface.damage_buffer(0, 0, g.width as i32, g.height as i32);
        if buffer.attach_to(surface).is_ok() {
            shown.layer.commit();
            shown.drawn = Some(look);
        }
        Some(next)
    }
}

impl LayerShellHandler for Overlay {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.card.as_ref().is_some_and(|c| &c.layer == layer) {
            self.card = None;
        } else if self.mini.as_ref().is_some_and(|m| &m.layer == layer) {
            // The controller still holds the card: it comes back at its next
            // refresh (1 s), and closes by itself after 30 s with no key.
            self.mini = None;
        } else if self.support.as_ref().is_some_and(|s| &s.layer == layer) {
            self.support = None;
        } else {
            self.shown = None;
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(shown) = self.shown.as_mut().filter(|s| &s.layer == layer) {
            shown.configured = true;
        }
        if let Some(shown) = self.card.as_mut().filter(|s| &s.layer == layer) {
            shown.configured = true;
        }
        if let Some(shown) = self.support.as_mut().filter(|s| &s.layer == layer) {
            shown.configured = true;
            shown.drawn = false;
        }
        if let Some(shown) = self.mini.as_mut().filter(|s| &s.layer == layer) {
            shown.configured = true;
            shown.drawn = false;
        }
    }
}

impl CompositorHandler for Overlay {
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

impl OutputHandler for Overlay {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Overlay {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Overlay {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_compositor!(Overlay);
delegate_output!(Overlay);
delegate_shm!(Overlay);
delegate_layer!(Overlay);
delegate_registry!(Overlay);
