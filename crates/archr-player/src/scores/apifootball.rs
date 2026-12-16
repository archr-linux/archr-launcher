//! API-Football v3 (F112), the option: the user's own key, sent in the
//! `x-apisports-key` header through the keyed client and nowhere else.
//! One request lists the day for every league, one gives a match's events,
//! lineups and statistics, and a prediction (asked once per match, kept 24
//! hours in memory) gives only the form.
use super::{
    arrange, build_stat, clean, logo, Detail, Event, EventKind, Lineup, Match, MatchId, Provider,
    ScoresError, ScoresSource, Status, Team, BODY_LIMIT, LEAGUES, MAX_EVENTS, QUOTA_FLOOR,
    STAT_KEYS,
};
use crate::news::parse_date;
use archr_scraper::keyed::{KeyedHttp, Method, Req, Secret};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BASE: &str = "https://v3.football.api-sports.io";
const FORM_TTL: Duration = Duration::from_secs(24 * 3600);
const FORMS_KEPT: usize = 64;
/// No answer has said yet.
const UNKNOWN: u32 = u32::MAX;

pub struct ApiFootball {
    http: Arc<dyn KeyedHttp>,
    key: Secret,
    forms: Mutex<HashMap<u64, (Instant, [String; 2])>>,
    remaining: AtomicU32,
}

impl ApiFootball {
    pub fn new(http: Arc<dyn KeyedHttp>, key: Secret) -> Self {
        ApiFootball {
            http,
            key,
            forms: Mutex::new(HashMap::new()),
            remaining: AtomicU32::new(UNKNOWN),
        }
    }

    /// One GET; the body of a 200 and the requests left. A refusal is an
    /// error: by the answer's `errors`, else by the status.
    fn call(&self, path: &str, cancel: &AtomicBool) -> Result<Vec<u8>, ScoresError> {
        let url = format!("{BASE}{path}");
        let req = Req {
            method: Method::Get,
            url: &url,
            headers: &[("x-apisports-key", &self.key)],
            plain_headers: &[("Accept", "application/json")],
            body: None,
            limit: BODY_LIMIT,
        };
        let resp = self
            .http
            .send(&req, cancel)
            .map_err(|_| ScoresError::Network)?;
        if let Some(n) = resp
            .header("x-ratelimit-requests-remaining")
            .and_then(|v| v.trim().parse::<u32>().ok())
        {
            self.remaining.store(n, Ordering::Relaxed);
        }
        if resp.status == 200 {
            return Ok(resp.body);
        }
        if let Some(e) = serde_json::from_slice::<Value>(&resp.body)
            .ok()
            .and_then(|v| errors_of(&v))
        {
            return Err(e);
        }
        Err(match resp.status {
            401 | 403 => ScoresError::BadKey,
            429 => ScoresError::Quota,
            _ => ScoresError::Network,
        })
    }

    fn remaining(&self) -> Option<u32> {
        match self.remaining.load(Ordering::Relaxed) {
            UNKNOWN => None,
            n => Some(n),
        }
    }
}

/// What the answer's `errors` says: an empty list (or object) is nothing.
fn errors_of(v: &Value) -> Option<ScoresError> {
    let errors = v.get("errors")?.as_object()?;
    if errors.is_empty() {
        return None;
    }
    Some(
        if errors.contains_key("token") || errors.contains_key("access") {
            ScoresError::BadKey
        } else if errors.contains_key("requests") || errors.contains_key("rateLimit") {
            ScoresError::Quota
        } else if errors.contains_key("plan") {
            ScoresError::Season
        } else {
            ScoresError::Format
        },
    )
}

fn parse(body: &[u8]) -> Result<Value, ScoresError> {
    let v: Value = serde_json::from_slice(body).map_err(|_| ScoresError::Format)?;
    if !v.is_object() {
        return Err(ScoresError::Format);
    }
    match errors_of(&v) {
        Some(e) => Err(e),
        None => Ok(v),
    }
}

fn text<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or("")
}

/// A time zone name as the API takes it, nothing else.
fn tz_ok(tz: &str) -> bool {
    (1..=40).contains(&tz.len())
        && !tz.contains("..")
        && tz
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'/' | b'+' | b'-'))
}

/// Today's date in `tz` (`YYYY-MM-DD`): the system's `date` knows the
/// zones; UTC's when it cannot say.
fn today(tz: &str) -> String {
    let said = std::process::Command::new("date")
        .env_clear()
        .env("TZ", tz)
        .arg("+%F")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| {
            s.len() == 10
                && s.bytes().enumerate().all(|(i, b)| {
                    if i == 4 || i == 7 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                })
        });
    said.unwrap_or_else(|| {
        let days = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() / 86_400) as i64;
        let (y, m, d) = civil_from_days(days);
        format!("{y:04}-{m:02}-{d:02}")
    })
}

/// Howard Hinnant's days to (year, month, day).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

impl ScoresSource for ApiFootball {
    fn provider(&self) -> Provider {
        Provider::ApiFootball
    }

    fn day(&self, tz: &str, cancel: &AtomicBool) -> Result<(Vec<Match>, Option<u32>), ScoresError> {
        if !tz_ok(tz) {
            return Err(ScoresError::Format);
        }
        let body = self.call(
            &format!("/fixtures?date={}&timezone={tz}", today(tz)),
            cancel,
        )?;
        let matches = arrange(parse_apifootball_day(&body)?);
        Ok((matches, self.remaining()))
    }

    fn detail(&self, id: &MatchId, cancel: &AtomicBool) -> Result<Detail, ScoresError> {
        if id.provider != Provider::ApiFootball {
            return Err(ScoresError::Format);
        }
        let fixture = self.call(&format!("/fixtures?id={}", id.id), cancel)?;
        let known = self
            .forms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id.id)
            .filter(|(at, _)| at.elapsed() < FORM_TTL)
            .map(|(_, f)| f.clone());
        if let Some(form) = known {
            let mut d = parse_apifootball_detail(&fixture, None)?;
            d.form = form;
            return Ok(d);
        }
        // The form is a nicety: not worth the last requests of the day,
        // and its failure is not the detail's.
        let spare = self.remaining().is_none_or(|n| n > QUOTA_FLOOR);
        let prediction = spare
            .then(|| {
                self.call(&format!("/predictions?fixture={}", id.id), cancel)
                    .ok()
            })
            .flatten();
        let d = parse_apifootball_detail(&fixture, prediction.as_deref())?;
        if prediction.is_some() {
            let mut forms = self.forms.lock().unwrap_or_else(|e| e.into_inner());
            if forms.len() >= FORMS_KEPT {
                forms.clear();
            }
            forms.insert(id.id, (Instant::now(), d.form.clone()));
        }
        Ok(d)
    }
}

fn minute(status: &Value) -> String {
    let elapsed = status.get("elapsed").and_then(Value::as_u64);
    let extra = status
        .get("extra")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0);
    match (elapsed, extra) {
        (Some(e), Some(x)) => format!("{e}'+{x}'"),
        (Some(e), None) => format!("{e}'"),
        _ => String::new(),
    }
}

fn round(r: &str) -> String {
    match r.rsplit_once(" - ") {
        Some((_, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            format!("{n}ª rodada")
        }
        _ => clean(r, 40),
    }
}

fn team(t: &Value) -> Team {
    Team {
        id: t
            .get("id")
            .and_then(Value::as_u64)
            .map(|n| n.to_string())
            .unwrap_or_default(),
        name: clean(text(t, "/name"), 60),
        logo: logo(text(t, "/logo")),
    }
}

/// The matches of a `fixtures?date=` answer that belong to the ten
/// leagues, in the answer's order.
pub fn parse_apifootball_day(body: &[u8]) -> Result<Vec<Match>, ScoresError> {
    let v = parse(body)?;
    let mut out = Vec::new();
    for item in v
        .get("response")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(league) = item
            .pointer("/league/id")
            .and_then(Value::as_u64)
            .and_then(|id| LEAGUES.iter().position(|l| u64::from(l.apifootball) == id))
        else {
            continue;
        };
        let Some(id) = item.pointer("/fixture/id").and_then(Value::as_u64) else {
            continue;
        };
        let st = item.pointer("/fixture/status").unwrap_or(&Value::Null);
        let kickoff = item
            .pointer("/fixture/timestamp")
            .and_then(Value::as_u64)
            .map(|s| UNIX_EPOCH + Duration::from_secs(s))
            .or_else(|| parse_date(text(item, "/fixture/date")))
            .unwrap_or(UNIX_EPOCH);
        let status = match text(st, "/short") {
            "1H" | "2H" | "ET" | "BT" | "P" | "LIVE" | "SUSP" | "INT" => {
                Status::Live { minute: minute(st) }
            }
            "HT" => Status::HalfTime,
            "FT" | "AET" | "PEN" => Status::Finished,
            "PST" | "CANC" | "ABD" | "AWD" | "WO" => Status::Postponed,
            _ => Status::Scheduled { kickoff },
        };
        let goals = match status {
            Status::Scheduled { .. } | Status::Postponed => None,
            _ => {
                let g = |side: &str| {
                    item.pointer(&format!("/goals/{side}"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .min(255) as u8
                };
                Some((g("home"), g("away")))
            }
        };
        out.push(Match {
            id: MatchId {
                provider: Provider::ApiFootball,
                league,
                id,
            },
            round: round(text(item, "/league/round")),
            home: team(item.pointer("/teams/home").unwrap_or(&Value::Null)),
            away: team(item.pointer("/teams/away").unwrap_or(&Value::Null)),
            goals,
            status,
        });
    }
    Ok(out)
}

fn stat_text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Null => Some("0".into()),
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// API-Football's name for each of KPlayer's stat keys.
fn stat_name(key: &str) -> &'static str {
    match key {
        "possessionPct" => "Ball Possession",
        "totalShots" => "Total Shots",
        "shotsOnTarget" => "Shots on Goal",
        "wonCorners" => "Corner Kicks",
        "foulsCommitted" => "Fouls",
        "yellowCards" => "Yellow Cards",
        "redCards" => "Red Cards",
        "saves" => "Goalkeeper Saves",
        "offsides" => "Offsides",
        _ => "Passes accurate",
    }
}

fn kind_of(item: &Value) -> Option<EventKind> {
    let detail = text(item, "/detail").to_ascii_lowercase();
    match text(item, "/type").to_ascii_lowercase().as_str() {
        "goal" => Some(if detail.contains("own") {
            EventKind::OwnGoal
        } else if detail.contains("missed") {
            EventKind::MissedPenalty
        } else if detail.contains("penalty") {
            EventKind::Penalty
        } else {
            EventKind::Goal
        }),
        "card" => Some(
            if detail.contains("red") || detail.contains("second yellow") {
                EventKind::Red
            } else {
                EventKind::Yellow
            },
        ),
        "subst" => Some(EventKind::Sub),
        "var" => Some(EventKind::Var),
        _ => None,
    }
}

/// The side of `list` (lineups, statistics) for team `id`, else the
/// `index`th.
fn side(list: &Value, id: u64, index: usize) -> Option<&Value> {
    let list = list.as_array()?;
    list.iter()
        .find(|e| e.pointer("/team/id").and_then(Value::as_u64) == Some(id))
        .or_else(|| list.get(index))
}

fn lineup(l: Option<&Value>) -> Lineup {
    let Some(l) = l else {
        return Lineup::default();
    };
    let players = |key: &str| -> Vec<(String, String)> {
        l.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let name = clean(text(p, "/player/name"), 48);
                let number = p
                    .pointer("/player/number")
                    .and_then(Value::as_u64)
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                (!name.is_empty()).then_some((number, name))
            })
            .take(15)
            .collect()
    };
    Lineup {
        formation: clean(text(l, "/formation"), 20),
        start: players("startXI").into_iter().take(11).collect(),
        subs: players("substitutes"),
        coach: clean(text(l, "/coach/name"), 48),
    }
}

/// The detail of a `fixtures?id=` answer; `prediction` (the answer of
/// `predictions?fixture=`) gives only the form, the last five results of
/// each side. There is no attendance.
pub fn parse_apifootball_detail(
    fixture: &[u8],
    prediction: Option<&[u8]>,
) -> Result<Detail, ScoresError> {
    let v = parse(fixture)?;
    let item = v.pointer("/response/0").ok_or(ScoresError::Format)?;
    let id_of = |s: &str| {
        item.pointer(&format!("/teams/{s}/id"))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    let (home_id, away_id) = (id_of("home"), id_of("away"));

    let stats = item.get("statistics").cloned().unwrap_or(Value::Null);
    let (home_stats, away_stats) = (side(&stats, home_id, 0), side(&stats, away_id, 1));
    let value = |s: Option<&Value>, key: &str| {
        let name = stat_name(key);
        let entry = s?
            .get("statistics")?
            .as_array()?
            .iter()
            .find(|e| text(e, "/type") == name)?;
        stat_text(entry.get("value"))
    };
    let stats = STAT_KEYS
        .into_iter()
        .filter_map(|k| build_stat(k, value(home_stats, k), value(away_stats, k)))
        .collect();

    let events = item
        .get("events")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_EVENTS)
        .filter_map(|e| {
            let kind = kind_of(e)?;
            let (player, other) = (
                clean(text(e, "/player/name"), 48),
                clean(text(e, "/assist/name"), 48),
            );
            // A substitution names who went off as the player and who came
            // on as the assist: ours is the other way round.
            let (player, assist) = if kind == EventKind::Sub {
                (other, player)
            } else {
                (player, other)
            };
            let mut minute = minute(e.get("time").unwrap_or(&Value::Null));
            if minute.is_empty() {
                minute = "--".into();
            }
            Some(Event {
                minute,
                kind,
                home: home_id != 0
                    && e.pointer("/team/id").and_then(Value::as_u64) == Some(home_id),
                player,
                assist,
            })
        })
        .collect();

    let lineups = item
        .get("lineups")
        .filter(|l| l.as_array().is_some_and(|l| !l.is_empty()))
        .map(|l| [lineup(side(l, home_id, 0)), lineup(side(l, away_id, 1))]);

    let form = prediction
        .and_then(|p| serde_json::from_slice::<Value>(p).ok())
        .map(|p| {
            let last5 = |s: &str| {
                let all: Vec<char> = text(&p, &format!("/response/0/teams/{s}/league/form"))
                    .chars()
                    .filter(|c| matches!(c, 'W' | 'D' | 'L'))
                    .collect();
                all[all.len().saturating_sub(5)..]
                    .iter()
                    .collect::<String>()
            };
            [last5("home"), last5("away")]
        })
        .unwrap_or_default();

    let referee = text(item, "/fixture/referee");
    Ok(Detail {
        venue: clean(text(item, "/fixture/venue/name"), 70),
        city: clean(text(item, "/fixture/venue/city"), 40),
        attendance: None,
        // "Anderson Daronco, Brazil": the name.
        referee: clean(referee.split(',').next().unwrap_or(""), 60),
        stats,
        events,
        lineups,
        form,
    })
}
