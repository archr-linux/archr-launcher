//! `archr-player --now`: what the launcher's idle screen shows of the
//! player, one JSON line on stdout, with no window and no network:
//!
//! `{"weather": {"temp", "code", "sky", "city"} | null,
//!   "playing": {"title", "artist", "position", "length", "playing"} | null}`
//!
//! The weather is the forecast the player last fetched for the saved place
//! (the home's, else the weather app's), only while it is recent; `sky` is
//! its catalog key, which the launcher reads in its own language. The
//! music is a quick question to archr-playerd (its client's 500 ms
//! limits); a daemon that is not there is no music.
use crate::net::cached_in;
use crate::weather::{
    forecast_url, full_url, parse_full, parse_now, WeatherStore, FORECAST_LIMIT, FULL_LIMIT,
};
use archr_player_proto::{Kind, Snapshot};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// An older forecast says nothing of the sky now.
pub const MAX_AGE: Duration = Duration::from_secs(2 * 60 * 60);
/// The longest text sent, in characters.
const TEXT_MAX: usize = 96;

/// The saved place's weather from the cache in `cache`, or None.
pub fn weather(store: &Path, cache: &Path) -> Option<Value> {
    let place = WeatherStore::load(store).location?;
    let home = cached_in(cache, &forecast_url(&place), FORECAST_LIMIT)
        .filter(|f| f.age <= MAX_AGE)
        .and_then(|f| parse_now(&f.body));
    let now = home.or_else(|| {
        cached_in(cache, &full_url(&place), FULL_LIMIT)
            .filter(|f| f.age <= MAX_AGE)
            .and_then(|f| parse_full(&f.body))
            .map(|f| f.now)
    })?;
    Some(json!({
        "temp": now.temp_c,
        "code": now.code,
        "sky": crate::weather::condition_key(now.code),
        "city": short(&place.city),
    }))
}

fn short(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(TEXT_MAX)
        .collect()
}

/// The song or station archr-playerd has open, or None (nothing open, a
/// video, no daemon).
pub fn playing(state: Option<&Snapshot>) -> Option<Value> {
    let state = state.filter(|s| !s.stopped)?;
    let kind = state.kind?;
    if !matches!(kind, Kind::Music | Kind::Radio | Kind::Spotify) {
        return None;
    }
    let item = state.item.as_ref()?;
    let named = item.title.clone().filter(|t| !t.trim().is_empty());
    let (title, artist) = match (kind, &state.stream_title) {
        // A radio: what it plays now, then the station.
        (Kind::Radio, Some(now)) if !now.trim().is_empty() => {
            (now.clone(), named.unwrap_or_default())
        }
        _ => (
            named.unwrap_or_else(|| {
                Path::new(&item.path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }),
            item.artist.clone().unwrap_or_default(),
        ),
    };
    if title.trim().is_empty() {
        return None;
    }
    let length = state.dur.filter(|d| d.is_finite() && *d > 0.);
    Some(json!({
        "title": short(&title),
        "artist": short(&artist),
        "position": if state.pos.is_finite() { state.pos.max(0.) } else { 0. },
        "length": length,
        "playing": state.playing,
    }))
}

/// The daemon's state now, or None when it does not answer.
pub fn daemon_state() -> Option<Snapshot> {
    use archr_player_proto::{Client, Command, Reply};
    let mut client = Client::connect().ok()?;
    match client.call(Command::GetState).ok()? {
        Reply::State { state, .. } => Some(state),
        _ => None,
    }
}

/// The line `--now` prints.
pub fn report(store: &Path, cache: &Path, state: Option<&Snapshot>) -> String {
    json!({
        "weather": weather(store, cache),
        "playing": playing(state),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use archr_player_proto::Item;

    fn song(kind: Kind) -> Snapshot {
        Snapshot {
            kind: Some(kind),
            playing: true,
            item: Some(Item {
                path: "/storage/roms/music/Tom Jobim - Garota.mp3".into(),
                title: Some("Garota de Ipanema".into()),
                artist: Some("Tom Jobim".into()),
                album: None,
                headers: Vec::new(),
                variants: Vec::new(),
            }),
            pos: 102.0,
            dur: Some(303.0),
            ..Snapshot::default()
        }
    }

    #[test]
    fn no_daemon_and_no_cache_say_null() {
        let dir = tempfile::tempdir().unwrap();
        let line = report(
            &dir.path().join("weather.json"),
            &dir.path().join("cache"),
            None,
        );
        assert_eq!(line, r#"{"playing":null,"weather":null}"#);
        let value: Value = serde_json::from_str(&line).unwrap();
        assert!(value["weather"].is_null() && value["playing"].is_null());
    }

    #[test]
    fn a_song_reads_with_its_time() {
        let value = playing(Some(&song(Kind::Music))).unwrap();
        assert_eq!(value["title"], "Garota de Ipanema");
        assert_eq!(value["artist"], "Tom Jobim");
        assert_eq!(value["position"], 102.0);
        assert_eq!(value["length"], 303.0);
        assert_eq!(value["playing"], true);
        // Stopped, a video, nothing open: nothing.
        let stopped = Snapshot {
            stopped: true,
            ..song(Kind::Music)
        };
        assert!(playing(Some(&stopped)).is_none());
        assert!(playing(Some(&song(Kind::Video))).is_none());
        assert!(playing(Some(&Snapshot::default())).is_none());
        // A radio: the song it says, then the station; no end.
        let mut radio = song(Kind::Radio);
        radio.item.as_mut().unwrap().title = Some("Rádio USP".into());
        radio.stream_title = Some("Chega de Saudade".into());
        radio.dur = None;
        let value = playing(Some(&radio)).unwrap();
        assert_eq!(value["title"], "Chega de Saudade");
        assert_eq!(value["artist"], "Rádio USP");
        assert!(value["length"].is_null());
        // No tags: the file's name.
        let mut bare = song(Kind::Music);
        bare.item.as_mut().unwrap().title = None;
        assert_eq!(playing(Some(&bare)).unwrap()["title"], "Tom Jobim - Garota");
    }

    #[test]
    fn the_weather_comes_from_a_recent_forecast_of_the_saved_place_only() {
        use crate::weather::{LocSource, Location};
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("weather.json");
        let cache = dir.path().join("cache");
        let place = Location {
            city: "São Paulo".into(),
            lat: -23.55,
            lon: -46.63,
            tz: "America/Sao_Paulo".into(),
            source: LocSource::Manual,
        };
        // A place but no forecast yet: nothing.
        WeatherStore {
            location: Some(place.clone()),
            in_status_bar: false,
        }
        .save(&store)
        .unwrap();
        assert!(weather(&store, &cache).is_none());
        let body = r#"{"current":{"time":"2026-12-22T14:00","temperature_2m":24.2,"weather_code":2},
            "hourly":{"time":["2026-12-22T14:00","2026-12-22T15:00","2026-12-22T16:00","2026-12-22T17:00"],
                      "temperature_2m":[24,25,25,24],"weather_code":[2,2,3,3]},
            "daily":{"temperature_2m_max":[27],"temperature_2m_min":[18]}}"#;
        std::fs::create_dir_all(&cache).unwrap();
        let entry = cache.join(crate::net::file_name(&forecast_url(&place)));
        std::fs::write(&entry, body).unwrap();
        let value = weather(&store, &cache).expect("a forecast just cached");
        assert_eq!(value["temp"], 24);
        assert_eq!(value["sky"], "player.weather.wmo_partly");
        assert_eq!(value["city"], "São Paulo");
        // Hours old: nothing, and no network to ask.
        let old = std::time::SystemTime::now() - MAX_AGE - Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(&entry)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(weather(&store, &cache).is_none());
    }
}
