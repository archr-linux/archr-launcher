//! The screens shown over a video (S09 and what opens from it) drawn
//! off-screen and handed to a sink: the same `archr_ui::kit` drawing as
//! every screen, into an SDL target texture cleared to transparent, read
//! back only when the screen changed, and nothing at all while the
//! controls are hidden.
use sdl2::pixels::PixelFormatEnum;
use sdl2::render::{BlendMode, Canvas, Texture, TextureCreator};
use sdl2::video::{Window, WindowContext};

/// One frame of the controls: `h` rows of `w` premultiplied BGRA pixels
/// (`wl_shm` ARGB8888 in memory), `stride` bytes apart, whose top row
/// sits at `y` on the screen.
pub struct ControlsFrame<'a> {
    pub w: u32,
    pub h: u32,
    pub stride: u32,
    pub bgra: &'a [u8],
    pub y: i32,
}

/// Where the frames go: a layer surface above mpv's window
/// ([`super::LayerSink`]).
pub trait ControlsSink {
    fn show(&mut self, f: &ControlsFrame) -> Result<(), String>;
    fn hide(&mut self);
}

/// Hands frames to a sink only when there is something new to show; one
/// pixel buffer, kept between frames.
pub struct Layer {
    sink: Box<dyn ControlsSink>,
    pixels: Vec<u8>,
    shown: bool,
}

impl Layer {
    pub fn new(sink: Box<dyn ControlsSink>) -> Self {
        Layer {
            sink,
            pixels: Vec::new(),
            shown: false,
        }
    }

    /// Something is on the layer.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// One turn of the loop: `visible`, whether there is anything to show
    /// (the controls up, or a screen over the video); `dirty`, whether it
    /// changed since the last frame. `render` draws the frame into the
    /// buffer (`w * 4` bytes a row) and gives its size; it runs only when
    /// a frame is due. Hidden, nothing is drawn or sent.
    pub fn update<F>(&mut self, visible: bool, dirty: bool, render: F) -> Result<(), String>
    where
        F: FnOnce(&mut Vec<u8>) -> Result<(u32, u32), String>,
    {
        if !visible {
            self.hide();
            return Ok(());
        }
        if self.shown && !dirty {
            return Ok(());
        }
        let (w, h) = render(&mut self.pixels)?;
        let stride = w * 4;
        if self.pixels.len() < (stride * h) as usize {
            return Err(format!("controls: {} bytes for {w}x{h}", self.pixels.len()));
        }
        self.sink.show(&ControlsFrame {
            w,
            h,
            stride,
            bgra: &self.pixels[..(stride * h) as usize],
            y: 0,
        })?;
        self.shown = true;
        Ok(())
    }

    /// Takes the layer away (the controls hid, the video was left).
    pub fn hide(&mut self) {
        if self.shown {
            self.sink.hide();
            self.shown = false;
        }
    }
}

/// The off-screen target the screens over a video draw into.
pub struct Target<'t> {
    texture: Texture<'t>,
    w: u32,
    h: u32,
}

impl<'t> Target<'t> {
    pub fn new(creator: &'t TextureCreator<WindowContext>, w: u32, h: u32) -> Result<Self, String> {
        let mut texture = creator
            .create_texture_target(PixelFormatEnum::ARGB8888, w, h)
            .map_err(|e| e.to_string())?;
        texture.set_blend_mode(BlendMode::None);
        Ok(Target { texture, w, h })
    }

    /// Clears the target to transparent, runs `draw` on it and reads it
    /// back into `out` (premultiplied BGRA: blending straight-alpha shapes
    /// over transparent black leaves colours multiplied by their alpha).
    pub fn render<F>(
        &mut self,
        canvas: &mut Canvas<Window>,
        out: &mut Vec<u8>,
        draw: F,
    ) -> Result<(u32, u32), String>
    where
        F: FnOnce(&mut Canvas<Window>) -> Result<(), String>,
    {
        let (w, h) = (self.w, self.h);
        let len = (w * h * 4) as usize;
        if out.len() != len {
            out.clear();
            out.resize(len, 0);
        }
        let mut result = Ok(());
        canvas
            .with_texture_canvas(&mut self.texture, |c| {
                c.set_blend_mode(BlendMode::None);
                c.set_draw_color(sdl2::pixels::Color::RGBA(0, 0, 0, 0));
                c.clear();
                c.set_blend_mode(BlendMode::Blend);
                result = draw(c).and_then(|()| read(c, out, w));
            })
            .map_err(|e| e.to_string())?;
        result.map(|()| (w, h))
    }
}

/// The current target's pixels into `out`, with no buffer of SDL's own
/// (`Canvas::read_pixels` allocates one a frame).
fn read(canvas: &mut Canvas<Window>, out: &mut [u8], w: u32) -> Result<(), String> {
    // SAFETY: `out` holds w * h * 4 bytes (checked by the caller) and the
    // pitch matches it; SDL writes ARGB8888 rows of the current target.
    let r = unsafe {
        sdl2::sys::SDL_RenderReadPixels(
            canvas.raw(),
            std::ptr::null(),
            PixelFormatEnum::ARGB8888 as u32,
            out.as_mut_ptr().cast(),
            (w * 4) as i32,
        )
    };
    if r != 0 {
        return Err(sdl2::get_error());
    }
    Ok(())
}
