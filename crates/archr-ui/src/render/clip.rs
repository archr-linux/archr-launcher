//! A boot screen playing: on its page (Loja-tela) and over the whole screen
//! as at start (Y). Decoded here, frame by frame, from the file in memory.
use super::*;
use crate::bootscreen::{rgb, Anim, Player, FILE_LIMIT};
use sdl2::pixels::PixelFormatEnum;
use std::path::{Path, PathBuf};

pub(super) struct Clip<'t> {
    path: PathBuf,
    /// Over the whole screen: it starts again there, intro first.
    full: bool,
    /// `None`: the file does not play; its still stays.
    player: Option<Player>,
    /// Drawn in turn: a frame never goes into the one the GPU may still be
    /// reading (the Mali driver then keeps a copy of it).
    textures: [Option<Texture<'t>>; 2],
    front: usize,
    began: Instant,
    pixels: Vec<u8>,
    /// Drawn since the last frame began; one that was not is dropped.
    pub(super) seen: bool,
}
impl Ui<'_, '_> {
    /// Brings `path` to the frame due now and asks to be woken for the next;
    /// false while it cannot play.
    fn clip_tick(&mut self, path: &Path, full: bool) -> Result<bool, String> {
        let Some(creator) = self.creator else {
            return Ok(false);
        };
        let now = self.frame.now;
        if !self
            .clip
            .as_ref()
            .is_some_and(|c| c.path == path && c.full == full)
        {
            let player = archr_io::read_bytes(path, FILE_LIMIT, archr_io::Symlinks::Reject)
                .ok()
                .and_then(|bytes| Anim::parse(bytes).ok())
                .map(Player::new);
            self.clip = Some(Clip {
                path: path.to_owned(),
                full,
                player,
                textures: [None, None],
                front: 0,
                began: now,
                pixels: Vec::new(),
                seen: true,
            });
        }
        let clip = self.clip.as_mut().expect("just opened");
        clip.seen = true;
        let Some(player) = clip.player.as_mut() else {
            return Ok(false);
        };
        match player.until(now.saturating_duration_since(clip.began)) {
            Ok(false) => {}
            Ok(true) => {
                let (w, h) = (player.anim().width, player.anim().height);
                clip.pixels.clear();
                clip.pixels
                    .extend(player.frame.iter().flat_map(|p| rgb(*p)));
                clip.front ^= 1;
                let slot = &mut clip.textures[clip.front];
                if slot.is_none() {
                    *slot = creator
                        .create_texture_streaming(PixelFormatEnum::RGB24, w, h)
                        .map_err(|e| log::warn!("Boot screen texture: {e}"))
                        .ok();
                }
                let Some(texture) = slot else {
                    // No memory for it now: the still stays.
                    clip.player = None;
                    return Ok(false);
                };
                texture
                    .update(None, &clip.pixels, w as usize * 3)
                    .map_err(|e| e.to_string())?;
            }
            Err(problem) => {
                log::warn!("Boot screen {}: {problem}", path.display());
                clip.player = None;
                return Ok(false);
            }
        }
        let next = clip.began + player.next_at();
        self.wake_at(next);
        Ok(true)
    }
    /// The animation whole and centred in `area`; false while it cannot play.
    pub(crate) fn clip_in(&mut self, path: &Path, area: Rect) -> Result<bool, String> {
        if !self.clip_tick(path, false)? {
            return Ok(false);
        }
        self.clip_copy(area, false)?;
        Ok(true)
    }
    /// As the console starts: the art at its own size in the middle, its
    /// ground around it.
    pub(crate) fn clip_full(&mut self, path: &Path) -> Result<(), String> {
        let playing = self.clip_tick(path, true)?;
        let ground = self
            .clip
            .as_ref()
            .and_then(|c| c.player.as_ref())
            .map_or([0; 3], Player::ground);
        self.canvas
            .set_draw_color(sdl2::pixels::Color::RGB(ground[0], ground[1], ground[2]));
        self.canvas.clear();
        if playing {
            let screen = Rect::new(0, 0, self.frame.width, self.frame.height);
            self.clip_copy(screen, true)?;
        }
        Ok(())
    }
    fn clip_copy(&mut self, area: Rect, whole: bool) -> Result<(), String> {
        let Some(texture) = self
            .clip
            .as_ref()
            .and_then(|c| c.textures[c.front].as_ref())
        else {
            return Ok(());
        };
        let query = texture.query();
        let (w, h) = (query.width as f32, query.height as f32);
        let fit = (area.width() as f32 / w).min(area.height() as f32 / h);
        let scale = if whole { fit.min(1.) } else { fit };
        let (w, h) = ((w * scale) as u32, (h * scale) as u32);
        let at = Rect::new(
            area.x() + (area.width() as i32 - w as i32) / 2,
            area.y() + (area.height() as i32 - h as i32) / 2,
            w,
            h,
        );
        self.canvas.copy(texture, None, at)
    }
}
