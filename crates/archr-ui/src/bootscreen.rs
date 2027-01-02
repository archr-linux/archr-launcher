//! Boot screens: the `.anim` files the system's player (archr-splash) shows
//! while the console starts, read here to preview one, to try it full screen
//! and to refuse what the player would not show or what would weigh on the
//! start. The format and the player are in archr-linux/archr-splash.
use std::io::Read;

/// The folder on the games card with the person's own screens.
pub const OWN_DIR: &str = "bootscreens";
/// The sizes a screen comes in and how big the art comes out in each (width
/// per view-box width, x1000), as the player has them: 16:9, then 4:3.
pub const SIZES: [(u32, u32, u32); 8] = [
    (480, 270, 300),
    (640, 360, 400),
    (720, 404, 450),
    (1024, 576, 640),
    (480, 360, 333),
    (640, 480, 444),
    (720, 540, 500),
    (1024, 768, 711),
];
/// A file, a second of it, each of its two parts, and how much of one core
/// it may take from a console that is starting (percent, `Cost::load`).
pub const FILE_LIMIT: u64 = 4 << 20;
pub const MAX_FPS: u32 = 30;
pub const MAX_SECONDS: u32 = 6;
pub const MAX_LOAD: f32 = 15.;
/// Frames decoded at once by a player that fell behind; the rest is skipped.
const LATE: u32 = 4;
const HEADER: usize = 26;
/// The encoder's window is 8 MiB at most; more is not one of ours.
const WINDOW: u64 = 8 << 20;

/// Why a file is refused, as a locale key.
pub type Problem = &'static str;
const INVALID: Problem = "screens.invalid";
const TOO_HEAVY: Problem = "screens.too_heavy";

/// The sizes that fit a `width` x `height` screen, the one the player would
/// choose first.
pub fn ranked(width: u32, height: u32) -> Vec<(u32, u32)> {
    let mut fit: Vec<_> = SIZES
        .into_iter()
        .filter(|(w, h, _)| *w <= width && *h <= height)
        .collect();
    fit.sort_by_key(|(w, h, zoom)| std::cmp::Reverse((*zoom, w * h)));
    fit.into_iter().map(|(w, h, _)| (w, h)).collect()
}
/// The file of a size as the player looks for it.
pub fn file_name((width, height): (u32, u32)) -> String {
    if height == (width * 9 / 16) & !1 {
        format!("archeros-{width}.anim")
    } else {
        format!("archeros-{width}x{height}.anim")
    }
}

/// One file in memory.
#[derive(Clone, Debug)]
pub struct Anim {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub intro: u32,
    pub looped: u32,
    bytes: Vec<u8>,
    /// Where the loop's stream starts and the file ends.
    at: (usize, usize),
}
impl Anim {
    /// The header, and the limits of a screen offered to everyone.
    pub fn parse(bytes: Vec<u8>) -> Result<Self, Problem> {
        let word = |at: usize| u32::from(bytes[at]) | u32::from(bytes[at + 1]) << 8;
        let long = |at: usize| (word(at) | word(at + 2) << 16) as usize;
        if bytes.len() < HEADER || &bytes[..4] != b"ARAN" || bytes[4] != 2 {
            return Err(INVALID);
        }
        let (width, height, fps) = (word(6), word(8), u32::from(bytes[5]));
        let (intro, looped) = (word(10), word(12));
        let middle = HEADER.checked_add(long(18)).ok_or(INVALID)?;
        let end = middle.checked_add(long(22)).ok_or(INVALID)?;
        let known = SIZES.iter().any(|(w, h, _)| (*w, *h) == (width, height));
        if !known || fps == 0 || looped == 0 || end > bytes.len() {
            return Err(INVALID);
        }
        let long = |frames: u32| frames > fps * MAX_SECONDS;
        if bytes.len() as u64 > FILE_LIMIT || fps > MAX_FPS || long(intro) || long(looped) {
            return Err(TOO_HEAVY);
        }
        Ok(Self {
            width,
            height,
            fps,
            intro,
            looped,
            bytes,
            at: (middle, end),
        })
    }
    /// Seconds of the intro and of a round of the loop, in tenths.
    pub fn tenths(&self) -> (u32, u32) {
        let tenths = |frames: u32| (frames * 10 + self.fps / 2) / self.fps;
        (tenths(self.intro), tenths(self.looped))
    }
    fn stream(&self, looped: bool) -> &[u8] {
        let (middle, end) = self.at;
        if looped {
            &self.bytes[middle..end]
        } else {
            &self.bytes[HEADER..middle]
        }
    }
}

type Stream =
    ruzstd::decoding::StreamingDecoder<std::io::Cursor<Vec<u8>>, ruzstd::decoding::FrameDecoder>;

/// Plays an `Anim`: the intro once, then the loop.
pub struct Player {
    anim: Anim,
    stream: Option<Stream>,
    looped: bool,
    /// Frames drawn since the start of this stream, and in all.
    within: u32,
    shown: u64,
    /// Frames that were due and never drawn (`until`).
    skipped: u64,
    /// The picture, RGB565.
    pub frame: Vec<u16>,
    /// Rows [0, 1) the last frame changed, and the pixels it wrote.
    pub dirty: (u32, u32),
    pub pixels: u64,
    buffer: Vec<u8>,
}
impl Player {
    pub fn new(anim: Anim) -> Self {
        let looped = anim.intro == 0;
        let frame = vec![0; (anim.width * anim.height) as usize];
        Self {
            anim,
            stream: None,
            looped,
            within: 0,
            shown: 0,
            skipped: 0,
            frame,
            dirty: (0, 0),
            pixels: 0,
            buffer: Vec::new(),
        }
    }
    pub fn anim(&self) -> &Anim {
        &self.anim
    }
    /// Draws the next frame into `frame`.
    pub fn step(&mut self) -> Result<(), Problem> {
        let length = if self.looped {
            self.anim.looped
        } else {
            self.anim.intro
        };
        if self.within == length {
            (self.looped, self.within, self.stream) = (true, 0, None);
        }
        let mut stream = match self.stream.take() {
            Some(stream) => stream,
            None => {
                let source = std::io::Cursor::new(self.anim.stream(self.looped).to_vec());
                Stream::new_with_max_window_size(source, WINDOW).map_err(|_| INVALID)?
            }
        };
        self.record(&mut stream)?;
        self.stream = Some(stream);
        self.within += 1;
        self.shown += 1;
        Ok(())
    }
    fn record(&mut self, stream: &mut Stream) -> Result<(), Problem> {
        let (width, height) = (self.anim.width as usize, self.anim.height as usize);
        let mut count = [0; 4];
        stream.read_exact(&mut count).map_err(|_| INVALID)?;
        let count = u32::from_le_bytes(count) as usize;
        if count > width * height {
            return Err(INVALID);
        }
        (self.dirty, self.pixels) = ((height as u32, 0), 0);
        for _ in 0..count {
            let mut span = [0; 6];
            stream.read_exact(&mut span).map_err(|_| INVALID)?;
            let part = |n: usize| usize::from(u16::from_le_bytes([span[n], span[n + 1]]));
            let (y, x, n) = (part(0), part(2), part(4));
            // An empty span, or a pixel written twice, is work that the
            // weight of a screen does not show.
            self.pixels += n as u64;
            if n == 0 || y >= height || x + n > width || self.pixels > (width * height) as u64 {
                return Err(INVALID);
            }
            self.buffer.resize(n * 2, 0);
            stream.read_exact(&mut self.buffer).map_err(|_| INVALID)?;
            let row = &mut self.frame[y * width + x..][..n];
            for (pixel, bytes) in row.iter_mut().zip(self.buffer.chunks_exact(2)) {
                *pixel = u16::from_le_bytes([bytes[0], bytes[1]]);
            }
            self.dirty = (self.dirty.0.min(y as u32), self.dirty.1.max(y as u32 + 1));
        }
        if count == 0 {
            self.dirty = (0, 0);
        }
        Ok(())
    }
    /// Draws the frames due `elapsed` after the first one; true when the
    /// picture moved on. One that fell far behind goes on from where it is.
    pub fn until(&mut self, elapsed: std::time::Duration) -> Result<bool, Problem> {
        let due = (elapsed.as_millis() * u128::from(self.anim.fps) / 1000) as u64 + 1;
        let due = due.saturating_sub(self.skipped);
        let late = due.saturating_sub(self.shown + u64::from(LATE));
        let due = due - late;
        self.skipped += late;
        let moved = self.shown < due;
        while self.shown < due {
            self.step()?;
        }
        Ok(moved)
    }
    /// When the next frame is due, counted from the first one.
    pub fn next_at(&self) -> std::time::Duration {
        std::time::Duration::from_micros(
            (self.shown + self.skipped) * 1_000_000 / u64::from(self.anim.fps),
        )
    }
    /// The colour around the art: its first pixel, as the player paints it.
    pub fn ground(&self) -> [u8; 3] {
        rgb(self.frame[0])
    }
}
/// A RGB565 pixel in 8 bits a channel.
pub fn rgb(pixel: u16) -> [u8; 3] {
    let (r, g, b) = (pixel >> 11, pixel >> 5 & 63, pixel & 31);
    [
        (r << 3 | r >> 2) as u8,
        (g << 2 | g >> 4) as u8,
        (b << 3 | b >> 2) as u8,
    ]
}

/// What a whole, good file costs the console while it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// A second of the heavier part (all of it, when shorter): pixels of the
    /// rows redrawn and pixels that changed.
    pub drawn: u64,
    pub changed: u64,
}
impl Cost {
    /// Percent of one core while it plays on an RK3326 with a 720 pixel
    /// panel, the largest it drives. From three screens timed on one at
    /// 640x480 (0.9%, 6.1% and 47%); the RK3562 at 1024x768 takes a little
    /// more of a faster core (9.2% where the R36S takes 6.1%).
    pub fn load(&self, anim: &Anim) -> f32 {
        let screens = |pixels: u64| pixels as f32 / (anim.width * anim.height) as f32;
        screens(self.drawn) * 0.49 + screens(self.changed) * 1.89
    }
}
/// Plays the file through once. Refused: what does not decode to the end,
/// or weighs too much, as soon as it does.
pub fn check(bytes: Vec<u8>) -> Result<(Anim, Cost), Problem> {
    let mut player = Player::new(Anim::parse(bytes)?);
    let mut cost = Cost::default();
    for frames in [player.anim.intro, player.anim.looped] {
        let (mut drawn, mut changed) = (0u64, 0u64);
        let fps = player.anim.fps;
        let second = |sum: u64| sum * u64::from(fps) / u64::from(frames.max(fps));
        for _ in 0..frames {
            player.step()?;
            drawn += u64::from((player.dirty.1 - player.dirty.0) * player.anim.width);
            changed += player.pixels;
            cost.drawn = cost.drawn.max(second(drawn));
            cost.changed = cost.changed.max(second(changed));
            if cost.load(&player.anim) > MAX_LOAD {
                return Err(TOO_HEAVY);
            }
        }
    }
    Ok((player.anim, cost))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// One zstd frame of raw blocks.
    fn zstd(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x28, 0xB5, 0x2F, 0xFD, 0xA0];
        out.extend((data.len() as u32).to_le_bytes());
        let blocks: Vec<&[u8]> = data.chunks(1 << 16).collect();
        for (n, block) in blocks.iter().enumerate() {
            let header = (block.len() as u32) << 3 | u32::from(n + 1 == blocks.len());
            out.extend(&header.to_le_bytes()[..3]);
            out.extend(*block);
        }
        out
    }
    type Spans = Vec<(u16, u16, Vec<u16>)>;
    /// A file of `size` whose frames are the given spans (y, x, pixels).
    pub(crate) fn anim(size: (u16, u16), fps: u8, intro: &[Spans], looped: &[Spans]) -> Vec<u8> {
        let pack = |frames: &[Spans]| {
            let mut out = Vec::new();
            for spans in frames {
                out.extend((spans.len() as u32).to_le_bytes());
                for (y, x, pixels) in spans {
                    out.extend(y.to_le_bytes());
                    out.extend(x.to_le_bytes());
                    out.extend((pixels.len() as u16).to_le_bytes());
                    pixels.iter().for_each(|p| out.extend(p.to_le_bytes()));
                }
            }
            zstd(&out)
        };
        let (a, b) = (pack(intro), pack(looped));
        let mut out = b"ARAN\x02".to_vec();
        out.push(fps);
        for v in [size.0, size.1, intro.len() as u16, looped.len() as u16] {
            out.extend(v.to_le_bytes());
        }
        out.extend([0; 4]);
        out.extend((a.len() as u32).to_le_bytes());
        out.extend((b.len() as u32).to_le_bytes());
        out.extend(a);
        out.extend(b);
        out
    }
    fn small() -> Vec<u8> {
        anim(
            (480, 270),
            25,
            &[vec![(0, 0, vec![7])], vec![(1, 2, vec![8, 9])]],
            &[vec![(0, 0, vec![1])], vec![(269, 479, vec![2])], vec![]],
        )
    }

    #[test]
    fn plays_the_intro_once_and_the_loop_for_ever() {
        let mut player = Player::new(Anim::parse(small()).unwrap());
        player.step().unwrap();
        assert_eq!(
            (player.frame[0], player.dirty, player.pixels),
            (7, (0, 1), 1)
        );
        player.step().unwrap();
        assert_eq!((player.frame[482], player.frame[483]), (8, 9));
        for _ in 0..5 {
            player.step().unwrap();
            assert_eq!(player.frame[0], 1);
            player.step().unwrap();
            assert_eq!(player.frame[480 * 270 - 1], 2);
            player.step().unwrap();
            assert_eq!(player.dirty, (0, 0));
        }
    }
    #[test]
    fn the_clock_says_which_frame_shows() {
        use std::time::Duration;
        let mut player = Player::new(Anim::parse(small()).unwrap());
        assert_eq!(player.until(Duration::ZERO), Ok(true));
        assert_eq!(player.next_at(), Duration::from_millis(40));
        assert_eq!(player.until(Duration::from_millis(39)), Ok(false));
        // Two frames late: both are decoded, the second is what shows.
        assert_eq!(player.until(Duration::from_millis(85)), Ok(true));
        assert_eq!((player.frame[0], player.shown), (1, 3));
    }
    #[test]
    fn a_long_delay_is_skipped_not_caught_up_with() {
        use std::time::Duration;
        let mut player = Player::new(Anim::parse(small()).unwrap());
        player.until(Duration::ZERO).unwrap();
        // The launcher stood still for ten seconds.
        let late = Duration::from_secs(10);
        assert_eq!(player.until(late), Ok(true));
        assert_eq!(player.shown, 1 + u64::from(LATE));
        assert_eq!(player.until(late), Ok(false));
        // And goes on from there at its own pace.
        assert_eq!(player.next_at(), late + Duration::from_millis(40));
        assert_eq!(player.until(late + Duration::from_millis(40)), Ok(true));
        assert_eq!(player.shown, 2 + u64::from(LATE));
    }
    #[test]
    fn a_broken_file_is_refused() {
        assert!(check(small()).is_ok());
        for cut in [0, 10, 26, 60, small().len() - 4] {
            assert_eq!(
                check(small()[..cut].to_vec()).unwrap_err(),
                INVALID,
                "{cut}"
            );
        }
        for (at, value) in [(0, b'X'), (4, 1), (5, 0), (6, 9), (12, 0)] {
            let mut bad = small();
            bad[at] = value;
            assert_eq!(check(bad).unwrap_err(), INVALID, "byte {at}");
        }
        // Spans outside the art.
        for span in [(270, 0, vec![1]), (0, 479, vec![1, 2]), (0, 65535, vec![1])] {
            let bad = anim((480, 270), 25, &[], &[vec![span]]);
            assert_eq!(check(bad).unwrap_err(), INVALID);
        }
        // Empty spans and pixels written twice: work the weight does not show.
        for spans in [vec![(0, 0, vec![])], vec![(0, 0, vec![1; 480]); 271]] {
            let bad = anim((480, 270), 25, &[], &[spans]);
            assert_eq!(check(bad).unwrap_err(), INVALID);
        }
        // More loop frames announced than there are.
        let mut bad = small();
        bad[12] = 4;
        assert_eq!(check(bad).unwrap_err(), INVALID);
    }
    #[test]
    fn what_weighs_on_the_start_is_refused() {
        let frames = |n: usize| vec![Vec::new(); n];
        assert!(check(anim((480, 270), 30, &frames(180), &frames(180))).is_ok());
        for bad in [
            anim((480, 270), 31, &[], &frames(1)),
            anim((480, 270), 30, &frames(181), &frames(1)),
            anim((480, 270), 30, &[], &frames(181)),
        ] {
            assert_eq!(Anim::parse(bad.clone()).unwrap_err(), TOO_HEAVY);
            assert_eq!(check(bad).unwrap_err(), TOO_HEAVY);
        }
        let mut long = small();
        long.resize(FILE_LIMIT as usize + 1, 0);
        assert_eq!(check(long).unwrap_err(), TOO_HEAVY);
    }
    #[test]
    fn the_cost_is_a_second_of_the_heavier_part() {
        let line = || vec![(0, 0, vec![1; 480]), (9, 0, vec![1; 10])];
        let intro: Vec<Spans> = (0..20)
            .map(|n| if n % 2 == 0 { line() } else { vec![] })
            .collect();
        let (_, cost) = check(anim((480, 270), 10, &intro, &[vec![]])).unwrap();
        // Ten rows redrawn in one frame of two, ten frames a second.
        assert_eq!((cost.drawn, cost.changed), (24_000, 2_450));
        // A part shorter than a second costs what it draws, once.
        let (_, cost) = check(anim((480, 270), 10, &[line()], &[vec![]])).unwrap();
        assert_eq!((cost.drawn, cost.changed), (4_800, 490));
    }
    #[test]
    fn sizes_rank_as_the_player_picks_them() {
        assert_eq!(ranked(640, 480)[..2], [(640, 480), (640, 360)]);
        assert_eq!(ranked(720, 720)[0], (720, 540));
        assert_eq!(ranked(854, 480)[..2], [(720, 404), (640, 480)]);
        assert_eq!(ranked(1280, 720)[0], (1024, 576));
        assert_eq!(ranked(480, 320), [(480, 270)]);
        assert!(ranked(320, 240).is_empty());
        assert_eq!(file_name((1024, 576)), "archeros-1024.anim");
        assert_eq!(file_name((720, 404)), "archeros-720.anim");
        assert_eq!(file_name((640, 480)), "archeros-640x480.anim");
    }
    #[test]
    fn colours_fill_both_ends() {
        assert_eq!(rgb(0xffff), [255, 255, 255]);
        assert_eq!(rgb(0xf800), [255, 0, 0]);
        assert_eq!(rgb(0), [0, 0, 0]);
    }
    #[test]
    fn a_film_over_the_whole_screen_weighs_too_much() {
        let row = |y: u16, colour: u16| (y, 0, vec![colour; 480]);
        let all = |colour: u16| (0..270).map(|y| row(y, colour)).collect::<Spans>();
        // Every pixel new in every frame.
        let film: Vec<Spans> = (0..25).map(all).collect();
        assert_eq!(
            check(anim((480, 270), 25, &[], &film)).unwrap_err(),
            TOO_HEAVY
        );
        // Refused as soon as it is too much: the rest is not even decoded.
        let mut cut = anim((480, 270), 30, &[], &(0..60).map(all).collect::<Vec<_>>());
        cut[12] = 180;
        assert_eq!(check(cut).unwrap_err(), TOO_HEAVY);
        // The whole screen once and then a line that runs over it: light,
        // though every row is redrawn.
        let mut line = vec![all(0)];
        line.extend((1..25).map(|n| vec![row(0, n), row(269, n)]));
        let (anim, cost) = check(anim((480, 270), 25, &[], &line)).unwrap();
        let load = cost.load(&anim);
        assert!((12.0..MAX_LOAD).contains(&load), "{load}");
    }
}
