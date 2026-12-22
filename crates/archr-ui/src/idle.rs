//! The idle screen (Inatividade): a lock screen the launcher shows after a
//! while with no button, until any button. What it shows and when
//! (`Prefs`, from Power › Idle screen), the timer that opens it (`Timer`)
//! and what the host hands the renderer (`View`).
//!
//! Only the launcher shows it: a game or the Arch Player runs in its own
//! process, with the launcher stopped. It sits above input_sense's
//! suspend (`idle.timeout`), which keeps its own clock: a delay as long as
//! the suspend's never shows before the console sleeps.
use crate::resume::Recent;
use crate::settings::Id;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The user's own background, "Imagem": a PNG, else a JPEG, in the ROMs
/// partition (seen from the PC). Missing, the screen stays black.
pub const IMAGES: [&str; 2] = [
    "/storage/roms/images/idlescreen.png",
    "/storage/roms/images/idlescreen.jpg",
];
/// The longest title, artist, city or game name kept, in characters.
const TEXT_MAX: usize = 96;
/// Woken just past the minute, so the clock never reads the old one.
const PAST_MINUTE_MS: u64 = 20;

/// What is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Background {
    #[default]
    Black,
    /// The last game's picture, darkened.
    Cover,
    /// The user's image (`IMAGES`).
    Image,
}

/// Power › Idle screen, as saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefs {
    /// None: it never opens by itself (Y on the page still shows it).
    pub after: Option<Duration>,
    /// The backlight while it shows, 5-100.
    pub brightness: u8,
    pub background: Background,
    pub clock: bool,
    pub date: bool,
    pub weather: bool,
    /// Battery and Wi-Fi, top right.
    pub status: bool,
    pub music: bool,
    pub last_game: bool,
}
impl Prefs {
    pub fn read<'a>(value: impl Fn(Id) -> &'a str) -> Self {
        let on = |id| value(id) != "0";
        let minutes = value(Id::IdleAfter)
            .parse::<u64>()
            .unwrap_or(2)
            .min(24 * 60);
        Self {
            after: (minutes > 0).then(|| Duration::from_secs(minutes * 60)),
            brightness: value(Id::IdleBrightness)
                .parse::<u8>()
                .unwrap_or(10)
                .clamp(5, 100),
            background: match value(Id::IdleBackground) {
                "cover" => Background::Cover,
                "image" => Background::Image,
                _ => Background::Black,
            },
            clock: on(Id::IdleClock),
            date: on(Id::IdleDate),
            weather: on(Id::IdleWeather),
            status: on(Id::IdleStatus),
            music: on(Id::IdleMusic),
            last_game: on(Id::IdleLastGame),
        }
    }
    /// The weather or the music: the host asks the player for them.
    pub fn wants_player(&self) -> bool {
        self.weather || self.music
    }
}
impl Default for Prefs {
    fn default() -> Self {
        Self::read(Id::default_value)
    }
}

/// When the idle screen opens and closes.
#[derive(Clone, Copy, Debug)]
pub struct Timer {
    /// The last press (or the last moment it could not open).
    last: Instant,
    shown: bool,
    /// Y on its settings page: open now, whatever the delay.
    asked: bool,
}
impl Timer {
    pub fn new(now: Instant) -> Self {
        Self {
            last: now,
            shown: false,
            asked: false,
        }
    }
    pub fn shown(&self) -> bool {
        self.shown
    }
    /// A press. True when the screen was up: it closes, and the press is
    /// spent on that alone.
    pub fn press(&mut self, now: Instant) -> bool {
        self.last = now;
        self.asked = false;
        std::mem::take(&mut self.shown)
    }
    /// Something that is not a new press but is someone there (a held
    /// button): the wait starts again.
    pub fn touch(&mut self, now: Instant) {
        if !self.shown {
            self.last = now;
        }
    }
    /// Y on the settings page: open on the next pass.
    pub fn ask(&mut self) {
        self.asked = true;
    }
    /// True once, when it opens. `allowed` is false while the launcher is
    /// busy with something that must stay in view; the wait then starts
    /// again from when it ends.
    pub fn open(&mut self, now: Instant, prefs: &Prefs, allowed: bool) -> bool {
        if self.shown {
            return false;
        }
        if !allowed {
            self.last = now;
            self.asked = false;
            return false;
        }
        let due = self.asked
            || prefs
                .after
                .is_some_and(|after| now.saturating_duration_since(self.last) >= after);
        if due {
            self.shown = true;
            self.asked = false;
        }
        due
    }
    /// How long the loop may sleep: while up, to just past the next minute
    /// of the wall clock (`unix_ms`), the only change it shows by itself;
    /// else until it is due.
    pub fn wait_ms(&self, now: Instant, unix_ms: u64, prefs: &Prefs) -> u32 {
        if self.shown {
            return (60_000 - unix_ms % 60_000 + PAST_MINUTE_MS) as u32;
        }
        if self.asked {
            return 0;
        }
        prefs.after.map_or(u32::MAX, |after| {
            (self.last + after)
                .saturating_duration_since(now)
                .as_millis()
                .min(u128::from(u32::MAX)) as u32
        })
    }
}

/// The sky where the user is, from the player's last forecast.
#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub temp: i16,
    /// The catalog key of the conditions (`player.weather.wmo_*`).
    pub sky: String,
    pub city: String,
}

/// What archr-playerd plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    /// Seconds in, when it was read (`at`).
    pub position: f64,
    /// None: live (a radio).
    pub length: Option<f64>,
    /// Not paused: the position moves on.
    pub running: bool,
    pub at: Instant,
}
impl Playing {
    /// The position `now`, moved on from the reading while it plays.
    pub fn position_at(&self, now: Instant) -> f64 {
        let moved = if self.running {
            now.saturating_duration_since(self.at).as_secs_f64()
        } else {
            0.
        };
        let at = self.position + moved;
        self.length.map_or(at, |length| at.min(length))
    }
}

/// `archr-player --now`'s answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub weather: Option<Weather>,
    pub playing: Option<Playing>,
}
impl Now {
    /// One JSON line: `{"weather": {"temp", "sky", "city"} | null,
    /// "playing": {"title", "artist", "position", "length", "playing"} |
    /// null}`. Anything else in it is ignored; None when it is not that.
    pub fn parse(text: &str, at: Instant) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
        let object = value.as_object()?;
        let text = |v: &serde_json::Value, key: &str| -> String {
            v.get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
                .take(TEXT_MAX)
                .collect()
        };
        let weather = object.get("weather").and_then(|w| {
            let temp = w.get("temp")?.as_i64()?.clamp(-99, 99) as i16;
            let sky = text(w, "sky");
            // Only a key of the conditions, never a text to show raw.
            let parts: Vec<&str> = sky.split('.').collect();
            let conditions = matches!(
                parts.as_slice(),
                ["player", "weather", name] if name.starts_with("wmo_")
                    && name.len() < 24
                    && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            );
            let sky = if conditions {
                sky
            } else {
                "player.weather.wmo_unknown".to_owned()
            };
            Some(Weather {
                temp,
                sky,
                city: text(w, "city"),
            })
        });
        let seconds = |v: Option<&serde_json::Value>| {
            v.and_then(serde_json::Value::as_f64)
                .filter(|s| s.is_finite() && *s >= 0.)
        };
        let playing = object.get("playing").and_then(|p| {
            let title = text(p, "title");
            (!title.is_empty()).then(|| Playing {
                artist: text(p, "artist"),
                position: seconds(p.get("position")).unwrap_or(0.),
                length: seconds(p.get("length")).filter(|l| *l > 0.),
                running: p
                    .get("playing")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                title,
                at,
            })
        });
        Some(Self { weather, playing })
    }
}

/// What the renderer draws, set by the host while the screen is up.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub prefs: Prefs,
    pub now: Now,
    /// The game played last.
    pub last: Option<Recent>,
    /// The picture behind it (the last game's or the user's), drawn when
    /// loaded.
    pub picture: Option<PathBuf>,
    /// A fixed clock and date (captures and golden frames, the same in
    /// any time zone); the wall clock's otherwise.
    pub fixed: Option<(String, String)>,
}

/// "1:42", "1:02:03".
pub fn duration_text(seconds: f64) -> String {
    let total = seconds.max(0.) as u64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// "terça-feira, 22 de dezembro", in the catalog's language.
pub fn date_text(catalog: &crate::i18n::I18n, unix: u64) -> String {
    let Some(tm) = crate::status::local_time(unix) else {
        return String::new();
    };
    let weekday = catalog.text(&format!("idle.weekday_{}", tm.tm_wday.clamp(0, 6)));
    let month = catalog.text(&format!("idle.month_{}", (tm.tm_mon + 1).clamp(1, 12)));
    catalog.format(
        "idle.date_format",
        &[
            ("weekday", &weekday),
            ("day", &tm.tm_mday.to_string()),
            ("month", &month),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefs(after: &str) -> Prefs {
        Prefs::read(|id| match id {
            Id::IdleAfter => after,
            id => id.default_value(),
        })
    }

    #[test]
    fn defaults_two_minutes_ten_percent_black_everything_on() {
        let p = Prefs::default();
        assert_eq!(p.after, Some(Duration::from_secs(120)));
        assert_eq!(p.brightness, 10);
        assert_eq!(p.background, Background::Black);
        assert!(p.clock && p.date && p.weather && p.status && p.music && p.last_game);
        assert_eq!(prefs("0").after, None);
        assert_eq!(prefs("10").after, Some(Duration::from_secs(600)));
        // A broken value falls back to the default, never to "always".
        assert_eq!(prefs("x").after, Some(Duration::from_secs(120)));
        let dim = Prefs::read(|id| match id {
            Id::IdleBrightness => "1",
            Id::IdleBackground => "image",
            Id::IdleMusic => "0",
            id => id.default_value(),
        });
        assert_eq!(dim.brightness, 5, "never darker than archr-levels' least");
        assert_eq!(dim.background, Background::Image);
        assert!(!dim.music && dim.weather);
    }

    #[test]
    fn opens_after_the_delay_and_any_press_closes_it_and_is_spent() {
        let start = Instant::now();
        let p = prefs("2");
        let mut timer = Timer::new(start);
        let at = |s| start + Duration::from_secs(s);
        assert!(!timer.open(at(119), &p, true));
        // A press restarts the wait and is not spent: nothing was shown.
        assert!(!timer.press(at(100)));
        assert!(!timer.open(at(219), &p, true));
        assert!(timer.open(at(220), &p, true));
        assert!(timer.shown());
        // Opens once.
        assert!(!timer.open(at(221), &p, true));
        // Any press: closed, and the host drops the press.
        assert!(timer.press(at(300)));
        assert!(!timer.shown());
        assert!(!timer.open(at(419), &p, true));
        assert!(timer.open(at(420), &p, true));
    }

    #[test]
    fn busy_or_off_it_never_opens_but_y_still_shows_it() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut timer = Timer::new(start);
        let p = prefs("1");
        // Busy (a resume countdown, an update): the wait starts again after.
        assert!(!timer.open(at(90), &p, false));
        assert!(!timer.open(at(149), &p, true));
        assert!(timer.open(at(150), &p, true));
        timer.press(at(151));
        // Off: never by itself.
        let off = prefs("0");
        assert!(!timer.open(at(100_000), &off, true));
        assert_eq!(timer.wait_ms(at(100_000), 0, &off), u32::MAX);
        timer.touch(at(100_000));
        timer.ask();
        assert_eq!(timer.wait_ms(at(100_000), 0, &off), 0);
        assert!(timer.open(at(100_000), &off, true));
    }

    #[test]
    fn a_held_button_keeps_it_away() {
        let start = Instant::now();
        let p = prefs("1");
        let mut timer = Timer::new(start);
        for s in (0..300).step_by(10) {
            timer.touch(start + Duration::from_secs(s));
            assert!(!timer.open(start + Duration::from_secs(s), &p, true));
        }
    }

    #[test]
    fn it_sleeps_until_due_then_minute_to_minute() {
        let start = Instant::now();
        let p = prefs("2");
        let mut timer = Timer::new(start);
        assert_eq!(timer.wait_ms(start, 0, &p), 120_000);
        let later = start + Duration::from_secs(30);
        assert_eq!(timer.wait_ms(later, 0, &p), 90_000);
        assert_eq!(timer.wait_ms(start + Duration::from_secs(500), 0, &p), 0);
        assert!(timer.open(start + Duration::from_secs(120), &p, true));
        // Up: just past the next minute of the clock, whatever the delay.
        let minute = 1_797_940_800_000_u64; // a whole minute
        assert_eq!(timer.wait_ms(later, minute, &p), 60_020);
        assert_eq!(timer.wait_ms(later, minute + 59_000, &p), 1_020);
        assert_eq!(timer.wait_ms(later, minute + 59_999, &p), 21);
    }

    #[test]
    fn the_players_answer_reads_and_nulls_are_nothing() {
        let at = Instant::now();
        let none = Now::parse(r#"{"weather":null,"playing":null}"#, at).unwrap();
        assert_eq!(none, Now::default());
        assert!(Now::parse("", at).is_none());
        assert!(Now::parse("not json", at).is_none());
        let full = Now::parse(
            r#"{"weather":{"temp":24,"code":2,"sky":"player.weather.wmo_partly","city":"São Paulo"},
               "playing":{"title":"Garota de Ipanema","artist":"Tom Jobim","position":102.4,"length":303,"playing":true}}"#,
            at,
        )
        .unwrap();
        let w = full.weather.unwrap();
        assert_eq!(
            (w.temp, w.sky.as_str(), w.city.as_str()),
            (24, "player.weather.wmo_partly", "São Paulo")
        );
        let p = full.playing.unwrap();
        assert_eq!(p.title, "Garota de Ipanema");
        assert_eq!(p.length, Some(303.));
        assert!((p.position_at(at + Duration::from_secs(10)) - 112.4).abs() < 1e-6);
        // Never past the end; a pause stays put; a radio has no end.
        assert_eq!(p.position_at(at + Duration::from_secs(1000)), 303.);
        let paused = Playing {
            running: false,
            ..p.clone()
        };
        assert_eq!(paused.position_at(at + Duration::from_secs(10)), 102.4);
        // A sky that is not a conditions key is never shown raw.
        let odd = Now::parse(
            r#"{"weather":{"temp":5,"sky":"<b>","city":"X"},"playing":{"title":""}}"#,
            at,
        )
        .unwrap();
        assert_eq!(odd.weather.unwrap().sky, "player.weather.wmo_unknown");
        assert!(odd.playing.is_none());
    }

    #[test]
    fn times_and_dates_read_as_in_the_mockup() {
        assert_eq!(duration_text(102.9), "1:42");
        assert_eq!(duration_text(303.), "5:03");
        assert_eq!(duration_text(3723.), "1:02:03");
        let pt = crate::i18n::I18n::load(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales")),
            Some("pt_BR"),
            None,
        );
        // Noon UTC on 2026-12-22, a Tuesday: the same day in any zone
        // within 11 hours.
        let text = date_text(&pt, 1_797_940_800);
        assert_eq!(text, "terça-feira, 22 de dezembro");
    }
}
