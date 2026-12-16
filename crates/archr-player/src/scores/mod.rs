//! Scores (plan 5, Task 5; F111, F112): the data behind Placar (S14a, S14b).
//!
//! The default source is KPlayer's: ESPN's public JSON, no key (ten
//! scoreboards, `summary` for one match). API-Football is an option the
//! user turns on by saving their own key (Contas e chaves); the key goes in
//! the `x-apisports-key` header through the keyed client, never in a URL,
//! argv, a log line or a cache file name. When an API-Football call fails
//! for the key, the quota or the season, the same call is made once on
//! ESPN and the answer says so ([`Day::fell_back`]).
//!
//! Every request runs on a job thread, never the render thread. The cache
//! is a folder of small JSON files named by the SHA-256 of provider and
//! path (never a URL, never a key); an answer older than its TTL is asked
//! again, and when the network fails the older copy is served as stale.
mod apifootball;
mod espn;

pub use apifootball::{parse_apifootball_day, parse_apifootball_detail, ApiFootball};
pub use espn::{parse_espn_scoreboard, parse_espn_summary, Espn};

use crate::keys::{Keys, Service};
use archr_scraper::keyed::{CurlKeyed, KeyedHttp};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Provider {
    Espn,
    ApiFootball,
}

impl Provider {
    fn tag(self) -> &'static str {
        match self {
            Provider::Espn => "espn",
            Provider::ApiFootball => "apifootball",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Region {
    SouthAmerica,
    Europe,
}

pub struct League {
    pub espn: &'static str,
    pub apifootball: u32,
    pub name: &'static str,
    pub region: Region,
}

/// KPlayer's ten leagues, in its order.
pub const LEAGUES: [League; 10] = [
    League {
        espn: "bra.1",
        apifootball: 71,
        name: "Brasileirão Série A",
        region: Region::SouthAmerica,
    },
    League {
        espn: "bra.2",
        apifootball: 72,
        name: "Brasileirão Série B",
        region: Region::SouthAmerica,
    },
    League {
        espn: "bra.copa_do_brasil",
        apifootball: 73,
        name: "Copa do Brasil",
        region: Region::SouthAmerica,
    },
    League {
        espn: "conmebol.libertadores",
        apifootball: 13,
        name: "Libertadores",
        region: Region::SouthAmerica,
    },
    League {
        espn: "conmebol.sudamericana",
        apifootball: 11,
        name: "Sul-Americana",
        region: Region::SouthAmerica,
    },
    League {
        espn: "eng.1",
        apifootball: 39,
        name: "Premier League",
        region: Region::Europe,
    },
    League {
        espn: "esp.1",
        apifootball: 140,
        name: "La Liga",
        region: Region::Europe,
    },
    League {
        espn: "ita.1",
        apifootball: 135,
        name: "Serie A",
        region: Region::Europe,
    },
    League {
        espn: "ger.1",
        apifootball: 78,
        name: "Bundesliga",
        region: Region::Europe,
    },
    League {
        espn: "uefa.champions",
        apifootball: 2,
        name: "Champions League",
        region: Region::Europe,
    },
];

/// S14a's chips; Brazil is `Region::SouthAmerica`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    All,
    Live,
    Brazil,
    Europe,
}

pub const FILTERS: [Filter; 4] = [Filter::All, Filter::Live, Filter::Brazil, Filter::Europe];

impl Filter {
    /// Whether the chip shows `m`.
    pub fn keeps(self, m: &Match) -> bool {
        match self {
            Filter::All => true,
            Filter::Live => matches!(m.status, Status::Live { .. } | Status::HalfTime),
            Filter::Brazil => LEAGUES[m.id.league].region == Region::SouthAmerica,
            Filter::Europe => LEAGUES[m.id.league].region == Region::Europe,
        }
    }
}

pub const MAX_MATCHES: usize = 150;
pub const PER_LEAGUE: usize = 18;
pub const MAX_EVENTS: usize = 40;
/// KPlayer's read cap.
pub const BODY_LIMIT: u64 = 2 * 1024 * 1024;
pub const LIST_TTL: Duration = Duration::from_secs(10 * 60);
pub const LIVE_TTL: Duration = Duration::from_secs(60);
pub const DONE_DETAIL_TTL: Duration = Duration::from_secs(24 * 3600);
/// Match details kept on disk.
pub const DETAILS_KEPT: usize = 8;
/// At or below this many requests left, only Y asks API-Football again.
pub const QUOTA_FLOOR: u32 = 5;
/// KPlayer's pool for the ten scoreboards.
pub const ESPN_PARALLEL: usize = 5;
/// The hosts the keyed client may reach for scores.
pub const SCORES_HOSTS: &[&str] = &["site.api.espn.com", "v3.football.api-sports.io"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchId {
    pub provider: Provider,
    /// Index in [`LEAGUES`].
    pub league: usize,
    pub id: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Scheduled {
        kickoff: SystemTime,
    },
    /// `"67'"`, `"90'+3'"`.
    Live {
        minute: String,
    },
    HalfTime,
    Finished,
    Postponed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub id: String,
    pub name: String,
    pub logo: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Match {
    pub id: MatchId,
    pub round: String,
    pub home: Team,
    pub away: Team,
    pub goals: Option<(u8, u8)>,
    pub status: Status,
}

/// KPlayer's stat keys, in its order.
pub const STAT_KEYS: [&str; 10] = [
    "possessionPct",
    "totalShots",
    "shotsOnTarget",
    "wonCorners",
    "foulsCommitted",
    "yellowCards",
    "redCards",
    "saves",
    "offsides",
    "accuratePasses",
];

/// One of [`STAT_KEYS`] (an alias, so serde does not try to borrow it).
pub type StatKey = &'static str;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stat {
    #[serde(
        serialize_with = "stat_key::serialize",
        deserialize_with = "stat_key::deserialize"
    )]
    pub key: StatKey,
    pub home: String,
    pub away: String,
    /// Each side's part of the two, for the bar.
    pub share: (f32, f32),
}

mod stat_key {
    use super::STAT_KEYS;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(k: &&'static str, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(k)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
        let text = String::deserialize(d)?;
        STAT_KEYS
            .into_iter()
            .find(|k| *k == text)
            .ok_or_else(|| serde::de::Error::custom("unknown stat"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    Goal,
    OwnGoal,
    Penalty,
    MissedPenalty,
    Yellow,
    Red,
    Sub,
    Var,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub minute: String,
    pub kind: EventKind,
    pub home: bool,
    /// For a substitution, who came on.
    pub player: String,
    /// The assist of a goal; for a substitution, who went off.
    pub assist: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lineup {
    pub formation: String,
    /// (number, name)
    pub start: Vec<(String, String)>,
    pub subs: Vec<(String, String)>,
    pub coach: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Detail {
    pub venue: String,
    pub city: String,
    /// API-Football gives none.
    pub attendance: Option<u32>,
    pub referee: String,
    pub stats: Vec<Stat>,
    pub events: Vec<Event>,
    pub lineups: Option<[Lineup; 2]>,
    /// Last results, newest last ("WDLWW"); empty when unknown.
    pub form: [String; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScoresError {
    /// API-Football refused the key.
    BadKey,
    /// API-Football's requests for the day (or minute) are spent.
    Quota,
    /// The season is not in the key's plan.
    Season,
    Network,
    Format,
    /// An API-Football detail failed for the key, the quota or the season
    /// and ESPN cannot stand in (its event ids differ): the screen reloads
    /// the day, which falls back to ESPN.
    ReloadDay,
}

impl ScoresError {
    /// An API-Football answer ESPN can stand in for.
    fn is_provider_fault(self) -> bool {
        matches!(
            self,
            ScoresError::BadKey | ScoresError::Quota | ScoresError::Season
        )
    }
}

pub trait ScoresSource: Send + Sync {
    fn provider(&self) -> Provider;
    /// Today's matches of the ten leagues and, when the provider says so,
    /// the requests left.
    fn day(&self, tz: &str, cancel: &AtomicBool) -> Result<(Vec<Match>, Option<u32>), ScoresError>;
    fn detail(&self, id: &MatchId, cancel: &AtomicBool) -> Result<Detail, ScoresError>;
}

/// The keyed client of scores: https to [`SCORES_HOSTS`] only, temporary
/// files in `tmp`. One time limit serves both providers (the longest of
/// KPlayer's, 9 s).
pub fn keyed_client(tmp: PathBuf) -> CurlKeyed {
    CurlKeyed::new(SCORES_HOSTS, tmp, Duration::from_secs(9))
        .with_user_agent(crate::net::user_agent())
}

/// API-Football when a key is saved, else ESPN.
pub fn choose(keys: &Keys, http: Arc<dyn KeyedHttp>) -> Box<dyn ScoresSource> {
    match keys.get(Service::ApiFootball) {
        Some(key) => Box::new(ApiFootball::new(http, key.clone())),
        None => Box::new(Espn::new(http)),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub matches: Vec<Match>,
    /// The network failed and this is an older copy.
    pub stale: bool,
    pub remaining: Option<u32>,
    pub provider: Provider,
    /// API-Football failed this way and ESPN answered instead.
    pub fell_back: Option<ScoresError>,
}

/// Live matches first, then finished ones, then the rest (KPlayer's
/// order); each group keeps the leagues' order. At most [`MAX_MATCHES`].
pub(crate) fn arrange(mut matches: Vec<Match>) -> Vec<Match> {
    let group = |m: &Match| match m.status {
        Status::Live { .. } | Status::HalfTime => 0,
        Status::Finished => 1,
        Status::Scheduled { .. } | Status::Postponed => 2,
    };
    matches.sort_by_key(group);
    matches.truncate(MAX_MATCHES);
    matches
}

/// Text from a remote answer: control characters dropped, white space
/// folded, at most `limit` characters.
pub(crate) fn clean(text: &str, limit: usize) -> String {
    let mut out = String::new();
    for word in text.split(|c: char| c.is_whitespace() || c.is_control()) {
        if word.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out.chars().take(limit).collect()
}

/// The first number of a stat's text ("58.3%", "12").
fn number(s: &str) -> Option<f32> {
    s.trim().trim_end_matches('%').parse::<f32>().ok()
}

/// One row of the stats table: `None` on both sides leaves it out; a side
/// without a value reads "0"; possession is whole percent ("58%"); the
/// shares are each side's part of the two (a tie at nothing is half and
/// half).
pub(crate) fn build_stat(
    key: &'static str,
    home: Option<String>,
    away: Option<String>,
) -> Option<Stat> {
    if home.is_none() && away.is_none() {
        return None;
    }
    let show = |v: Option<String>| {
        let v = v.unwrap_or_else(|| "0".into());
        if key == "possessionPct" {
            match number(&v) {
                Some(n) => format!("{}%", n.round() as i64),
                None => clean(&v, 20),
            }
        } else {
            clean(&v, 20)
        }
    };
    let (home, away) = (show(home), show(away));
    let (h, a) = (number(&home).unwrap_or(0.0), number(&away).unwrap_or(0.0));
    let share = if h + a > 0.0 {
        (h / (h + a), a / (h + a))
    } else {
        (0.5, 0.5)
    };
    Some(Stat {
        key,
        home,
        away,
        share,
    })
}

/// A logo URL, only when it is a public one.
pub(crate) fn logo(url: &str) -> Option<String> {
    (!url.is_empty() && crate::net::public_url(url)).then(|| url.to_owned())
}

// ---- the disk cache ----

#[derive(Serialize, Deserialize)]
struct DayRec {
    matches: Vec<Match>,
    remaining: Option<u32>,
}

fn hashed(parts: &str) -> String {
    Sha256::digest(parts.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn day_file(p: Provider, tz: &str) -> String {
    format!(
        "scores-day-{}.json",
        hashed(&format!("{}|day|{tz}", p.tag()))
    )
}

fn detail_file(id: &MatchId) -> String {
    format!(
        "scores-detail-{}.json",
        hashed(&format!(
            "{}|detail|{}|{}",
            id.provider.tag(),
            LEAGUES[id.league].espn,
            id.id
        ))
    )
}

fn read_rec<T: for<'de> Deserialize<'de>>(dir: &Path, name: &str) -> Option<(T, Duration)> {
    let file = fs::File::open(dir.join(name)).ok()?;
    let modified = file.metadata().ok()?.modified().ok()?;
    let body = archr_io::read_bounded(&file, BODY_LIMIT).ok()?;
    let rec = serde_json::from_slice(&body).ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default();
    Some((rec, age))
}

/// Written through a temporary file renamed over the entry; a failure only
/// costs the copy.
fn write_rec<T: Serialize>(dir: &Path, name: &str, rec: &T) {
    let Ok(body) = serde_json::to_vec(rec) else {
        return;
    };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let part = dir.join(format!("{name}.part"));
    let written = fs::File::create(&part)
        .and_then(|mut f| f.write_all(&body))
        .and_then(|()| fs::rename(&part, dir.join(name)));
    if let Err(e) = written {
        let _ = fs::remove_file(&part);
        log::warn!("Archer Player: scores cache write: {e}");
    }
}

/// Keeps the [`DETAILS_KEPT`] newest details.
fn trim_details(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with("scores-detail-") && n.ends_with(".json")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if files.len() <= DETAILS_KEPT {
        return;
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, path) in files.into_iter().skip(DETAILS_KEPT) {
        let _ = fs::remove_file(path);
    }
}

/// Puts a day in the cache as a fresh answer of `provider` (captures: the
/// mock-up's matches without a network).
pub fn seed_day(cache: &Path, provider: Provider, tz: &str, matches: &[Match]) {
    let rec = DayRec {
        matches: matches.to_vec(),
        remaining: None,
    };
    write_rec(cache, &day_file(provider, tz), &rec);
}

/// Puts one match's detail in the cache (captures).
pub fn seed_detail(cache: &Path, id: &MatchId, detail: &Detail) {
    write_rec(cache, &detail_file(id), detail);
}

fn day_ttl(matches: &[Match]) -> Duration {
    if matches
        .iter()
        .any(|m| matches!(m.status, Status::Live { .. } | Status::HalfTime))
    {
        LIVE_TTL
    } else {
        LIST_TTL
    }
}

/// One source's day through the cache.
fn load_day(
    src: &dyn ScoresSource,
    cache: &Path,
    tz: &str,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Day, ScoresError> {
    let provider = src.provider();
    let name = day_file(provider, tz);
    let kept: Option<(DayRec, Duration)> = read_rec(cache, &name);
    let from = |rec: &DayRec, stale: bool| Day {
        matches: rec.matches.clone(),
        stale,
        remaining: rec.remaining,
        provider,
        fell_back: None,
    };
    if let (Some((rec, age)), false) = (&kept, refresh) {
        let fresh = *age < day_ttl(&rec.matches);
        // Out of requests: only Y asks again.
        let floor = rec.remaining.is_some_and(|r| r <= QUOTA_FLOOR);
        if fresh || floor {
            return Ok(from(rec, !fresh));
        }
    }
    match src.day(tz, cancel) {
        Ok((matches, remaining)) => {
            let rec = DayRec { matches, remaining };
            write_rec(cache, &name, &rec);
            Ok(from(&rec, false))
        }
        // The caller decides what stands in for a provider's refusal.
        Err(e) if e.is_provider_fault() => Err(e),
        Err(e) => match kept {
            Some((rec, _)) => Ok(from(&rec, true)),
            None => Err(e),
        },
    }
}

/// Today's matches of the ten leagues. `src` is asked; when it is
/// API-Football and answers BadKey, Quota or Season, ESPN is asked once in
/// its place. Fresh cached answers are used without the network (TTL
/// [`LIVE_TTL`] while a match is live, else [`LIST_TTL`]; `refresh` skips
/// them); when the network fails, the older copy is served as stale.
/// Blocks: run it on a job.
pub fn day(
    src: &dyn ScoresSource,
    espn: &Espn,
    cache: &Path,
    tz: &str,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Day, ScoresError> {
    match load_day(src, cache, tz, refresh, cancel) {
        Err(e) if e.is_provider_fault() && src.provider() == Provider::ApiFootball => {
            let mut day = load_day(espn, cache, tz, refresh, cancel)?;
            day.fell_back = Some(e);
            Ok(day)
        }
        other => other,
    }
}

/// One match's detail. A [`MatchId`] is only opened with its own provider:
/// an API-Football id with ESPN chosen (the key was deleted) is `Format`,
/// and the screen reloads the day. `live` asks for [`LIVE_TTL`], else a
/// copy is good for [`DONE_DETAIL_TTL`]; when the network fails, the older
/// copy is served. Blocks: run it on a job.
pub fn detail(
    src: &dyn ScoresSource,
    espn: &Espn,
    cache: &Path,
    id: &MatchId,
    live: bool,
    cancel: &AtomicBool,
) -> Result<Detail, ScoresError> {
    if id.league >= LEAGUES.len() {
        return Err(ScoresError::Format);
    }
    let source: &dyn ScoresSource = match id.provider {
        Provider::Espn => espn,
        Provider::ApiFootball if src.provider() == Provider::ApiFootball => src,
        Provider::ApiFootball => return Err(ScoresError::Format),
    };
    let name = detail_file(id);
    let kept: Option<(Detail, Duration)> = read_rec(cache, &name);
    let ttl = if live { LIVE_TTL } else { DONE_DETAIL_TTL };
    if let Some((d, age)) = &kept {
        if *age < ttl {
            return Ok(d.clone());
        }
    }
    match source.detail(id, cancel) {
        Ok(d) => {
            write_rec(cache, &name, &d);
            trim_details(cache);
            Ok(d)
        }
        // ESPN has other event ids: the screen reloads the day instead.
        Err(e) if e.is_provider_fault() => Err(ScoresError::ReloadDay),
        Err(e) => match kept {
            Some((d, _)) => Ok(d),
            None => Err(e),
        },
    }
}
