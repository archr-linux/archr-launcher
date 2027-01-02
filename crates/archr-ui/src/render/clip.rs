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
            // The same two textures go on with the next clip of this size: the
            // Mali driver keeps memory of each one let go while in use.
            let size = player.as_ref().map(|p| (p.anim().width, p.anim().height));
            let textures = self.clip.take().map_or([None, None], |old| {
                old.textures.map(|t| {
                    t.filter(|t| {
                        let has = t.query();
                        Some((has.width, has.height)) == size
                    })
                })
            });
            self.clip = Some(Clip {
                path: path.to_owned(),
                full,
                player,
                textures,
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
    /// As the console starts: the art at its own size in the middle, and its
    /// edges going on to those of the screen.
    pub(crate) fn clip_full(&mut self, path: &Path) -> Result<(), String> {
        let playing = self.clip_tick(path, true)?;
        self.canvas.set_draw_color(sdl2::pixels::Color::BLACK);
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
        if whole {
            // One pixel wide, from the art (x, y, height) to the screen
            // (x, y, width, height): over it, under it, left and right.
            let (wide, tall) = (area.width() as i32, area.height() as i32);
            let (right, low) = (query.width as i32 - 1, query.height as i32 - 1);
            for ((u, v, rows), (x, y, w, h)) in [
                ((0, 0, 1), (0, 0, wide, at.y())),
                ((0, low, 1), (0, at.bottom(), wide, tall - at.bottom())),
                ((0, 0, query.height), (0, at.y(), at.x(), h as i32)),
                (
                    (right, 0, query.height),
                    (at.right(), at.y(), wide - at.right(), h as i32),
                ),
            ] {
                if w > 0 && h > 0 {
                    self.canvas.copy(
                        texture,
                        Rect::new(u, v, 1, rows),
                        Rect::new(x, y, w as u32, h as u32),
                    )?;
                }
            }
        }
        self.canvas.copy(texture, None, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bootscreen::tests::anim, Theme};

    /// On a screen wider than the art each row goes on with the colour it
    /// ends in; over and under it, the colour of its left corners. As the
    /// console starts (archr-splash, `layout_edge_row`).
    #[test]
    fn the_scene_goes_on_to_the_edges_of_the_screen() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        const SKY: u16 = 0xf800;
        const SEA: u16 = 0x001f;
        let rows = (0..404)
            .map(|y| (y, 0, vec![if y < 200 { SKY } else { SEA }; 720]))
            .collect::<Vec<_>>();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("720x404.anim");
        std::fs::write(&file, anim((720, 404), 25, &[], &[rows])).unwrap();

        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let ttf;
        let creator;
        let mut ui = Ui::new(854, 480, true).unwrap();
        ttf = sdl2::ttf::init().unwrap();
        creator = ui.canvas.texture_creator();
        ui.configure(&ttf, &creator, &Theme::builtin(), None)
            .unwrap();
        ui.clip_full(&file).unwrap();
        let pixels = ui.canvas.read_pixels(None, PixelFormatEnum::RGB24).unwrap();
        let at = |x: usize, y: usize| -> [u8; 3] {
            pixels[(y * 854 + x) * 3..][..3].try_into().unwrap()
        };
        for x in [2, 427, 851] {
            assert_eq!(at(x, 10), rgb(SKY), "over the art, {x}");
            assert_eq!(at(x, 150), rgb(SKY), "the sky, {x}");
            assert_eq!(at(x, 300), rgb(SEA), "the sea, {x}");
            assert_eq!(at(x, 470), rgb(SEA), "under the art, {x}");
        }
    }

    /// Another screen of the same size draws on the textures of the one
    /// before, and never shows its picture; another size gets its own.
    #[test]
    fn the_next_screen_of_this_size_draws_on_the_same_textures() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, (w, h): (u16, u16), colour: u16| {
            let whole = (0..h)
                .map(|y| (y, 0, vec![colour; w as usize]))
                .collect::<Vec<_>>();
            let path = dir.path().join(name);
            let screen = anim((w, h), 10, &[], &[whole.clone(), whole]);
            std::fs::write(&path, screen).unwrap();
            path
        };
        let red = file("red", (640, 480), 0xf800);
        let blue = file("blue", (640, 480), 0x001f);
        let wide = file("wide", (720, 404), 0x001f);

        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let ttf;
        let creator;
        let mut ui = Ui::new(854, 480, true).unwrap();
        ttf = sdl2::ttf::init().unwrap();
        creator = ui.canvas.texture_creator();
        ui.configure(&ttf, &creator, &Theme::builtin(), None)
            .unwrap();
        let held = |ui: &Ui| {
            let clip = ui.clip.as_ref().unwrap();
            clip.textures.iter().flatten().count()
        };
        ui.clip_full(&red).unwrap();
        assert_eq!(held(&ui), 1);
        ui.frame.now += std::time::Duration::from_millis(110);
        ui.clip_full(&red).unwrap();
        assert_eq!(held(&ui), 2, "one drawn, one shown");

        ui.clip_full(&blue).unwrap();
        assert_eq!(held(&ui), 2, "the same two go on");
        let pixels = ui.canvas.read_pixels(None, PixelFormatEnum::RGB24).unwrap();
        assert_eq!(pixels[(240 * 854 + 427) * 3..][..3], rgb(0x001f));

        ui.clip_full(&wide).unwrap();
        assert_eq!(held(&ui), 1, "another size, textures of its own");
    }
}
