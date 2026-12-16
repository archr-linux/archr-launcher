//! ESPN's public JSON (F111), the default: no key, no account. KPlayer's
//! calls (`football_fetch.py`): one scoreboard per league, no date
//! parameter (ESPN answers its current day), and `summary?event=` for one
//! match.
use super::{
    arrange, build_stat, clean, logo, Detail, Event, EventKind, Lineup, Match, MatchId, Provider,
    ScoresError, ScoresSource, Status, Team, BODY_LIMIT, ESPN_PARALLEL, LEAGUES, MAX_EVENTS,
    PER_LEAGUE, STAT_KEYS,
};
use crate::news::parse_date;
use archr_scraper::keyed::{KeyedHttp, Method, Req};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

const BASE: &str = "https://site.api.espn.com/apis/site/v2/sports/soccer";

/// A scoreboard's index and what it gave.
type Answer = (usize, Result<Vec<Match>, ScoresError>);

pub struct Espn {
    http: Arc<dyn KeyedHttp>,
}

impl Espn {
    pub fn new(http: Arc<dyn KeyedHttp>) -> Self {
        Espn { http }
    }

    /// One GET of ESPN's, the answer as JSON. Carries no secret header.
    fn get(&self, url: &str, cancel: &AtomicBool) -> Result<Vec<u8>, ScoresError> {
        let req = Req {
            method: Method::Get,
            url,
            headers: &[],
            plain_headers: &[("Accept", "application/json")],
            body: None,
            limit: BODY_LIMIT,
        };
        let resp = self
            .http
            .send(&req, cancel)
            .map_err(|_| ScoresError::Network)?;
        if resp.status != 200 {
            return Err(ScoresError::Network);
        }
        Ok(resp.body)
    }

    /// The summary of event `event` in league `code`. Both are checked
    /// before a URL is built (KPlayer's patterns).
    pub fn summary(
        &self,
        code: &str,
        event: &str,
        cancel: &AtomicBool,
    ) -> Result<Detail, ScoresError> {
        let url = summary_url(code, event)?;
        parse_espn_summary(&self.get(&url, cancel)?)
    }
}

/// `[a-z0-9._-]{2,40}` and `[0-9]{4,16}`, then the URL.
fn summary_url(code: &str, event: &str) -> Result<String, ScoresError> {
    let code_ok = (2..=40).contains(&code.len())
        && code.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        });
    let event_ok = (4..=16).contains(&event.len()) && event.bytes().all(|b| b.is_ascii_digit());
    if !code_ok || !event_ok {
        return Err(ScoresError::Format);
    }
    Ok(format!("{BASE}/{code}/summary?event={event}"))
}

impl ScoresSource for Espn {
    fn provider(&self) -> Provider {
        Provider::Espn
    }

    /// The ten scoreboards, [`ESPN_PARALLEL`] at a time. A league that
    /// fails is left out (KPlayer's); when every one fails the day fails.
    fn day(
        &self,
        _tz: &str,
        cancel: &AtomicBool,
    ) -> Result<(Vec<Match>, Option<u32>), ScoresError> {
        let next = AtomicUsize::new(0);
        let answers: Mutex<Vec<Answer>> = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..ESPN_PARALLEL.min(LEAGUES.len()) {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= LEAGUES.len() || cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let url = format!("{BASE}/{}/scoreboard", LEAGUES[i].espn);
                    let answer = self
                        .get(&url, cancel)
                        .and_then(|body| parse_espn_scoreboard(&body, i));
                    answers
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((i, answer));
                });
            }
        });
        // Cancelled part-way: a partial day is not a day (and is never cached).
        if cancel.load(Ordering::Relaxed) {
            return Err(ScoresError::Network);
        }
        let mut answers = answers.into_inner().unwrap_or_else(|e| e.into_inner());
        answers.sort_by_key(|(i, _)| *i);
        let mut matches = Vec::new();
        let mut error = None;
        let mut any = false;
        for (_, answer) in answers {
            match answer {
                Ok(m) => {
                    any = true;
                    matches.extend(m);
                }
                Err(e) => error = Some(error.map_or(e, |old: ScoresError| old.max_by_blame(e))),
            }
        }
        if !any {
            return Err(error.unwrap_or(ScoresError::Network));
        }
        Ok((arrange(matches), None))
    }

    fn detail(&self, id: &MatchId, cancel: &AtomicBool) -> Result<Detail, ScoresError> {
        if id.provider != Provider::Espn || id.league >= LEAGUES.len() {
            return Err(ScoresError::Format);
        }
        self.summary(LEAGUES[id.league].espn, &id.id.to_string(), cancel)
    }
}

impl ScoresError {
    /// Of two failures, the one worth telling: a refused format over a
    /// plain network failure.
    fn max_by_blame(self, other: ScoresError) -> ScoresError {
        if self == ScoresError::Format || other == ScoresError::Format {
            ScoresError::Format
        } else {
            self
        }
    }
}

// ---- parsing ----

fn parse_json(body: &[u8]) -> Result<Value, ScoresError> {
    let v: Value = serde_json::from_slice(body).map_err(|_| ScoresError::Format)?;
    v.is_object().then_some(v).ok_or(ScoresError::Format)
}

fn text<'a>(v: &'a Value, path: &[&str]) -> &'a str {
    path.iter()
        .try_fold(v, |v, k| v.get(*k))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn find_side<'a>(list: Option<&'a Value>, side: &str) -> Option<&'a Value> {
    list?
        .as_array()?
        .iter()
        .find(|c| text(c, &["homeAway"]) == side)
}

fn team(c: &Value, fallback: &str) -> Team {
    let t = c.get("team").unwrap_or(&Value::Null);
    let name = [text(t, &["shortDisplayName"]), text(t, &["displayName"])]
        .into_iter()
        .find(|n| !n.is_empty())
        .unwrap_or(fallback);
    Team {
        id: clean(text(t, &["id"]), 24),
        name: clean(name, 60),
        logo: logo(text(t, &["logo"])),
    }
}

/// The matches of one ESPN scoreboard of league `league` (an index of
/// [`LEAGUES`]): the first [`PER_LEAGUE`] events, in the answer's order.
pub fn parse_espn_scoreboard(body: &[u8], league: usize) -> Result<Vec<Match>, ScoresError> {
    if league >= LEAGUES.len() {
        return Err(ScoresError::Format);
    }
    let payload = parse_json(body)?;
    let mut out = Vec::new();
    let events = payload.get("events").and_then(Value::as_array);
    for ev in events.into_iter().flatten().take(PER_LEAGUE) {
        let Some(id) = text(ev, &["id"]).parse::<u64>().ok() else {
            continue;
        };
        let Some(comp) = ev.pointer("/competitions/0") else {
            continue;
        };
        let (Some(home), Some(away)) = (
            find_side(comp.get("competitors"), "home"),
            find_side(comp.get("competitors"), "away"),
        ) else {
            continue;
        };
        let status = ev.get("status").or_else(|| comp.get("status"));
        let kind = status.and_then(|s| s.get("type")).unwrap_or(&Value::Null);
        let state = text(kind, &["state"]);
        let name = text(kind, &["name"]);
        let kickoff = parse_date(text(ev, &["date"])).unwrap_or(UNIX_EPOCH);
        let status = match (name, state) {
            (
                "STATUS_POSTPONED" | "STATUS_CANCELED" | "STATUS_ABANDONED" | "STATUS_SUSPENDED",
                _,
            ) => Status::Postponed,
            ("STATUS_HALFTIME", _) => Status::HalfTime,
            (_, "in") => Status::Live {
                minute: clean(text(status.unwrap_or(&Value::Null), &["displayClock"]), 12),
            },
            (_, "post") => Status::Finished,
            _ => Status::Scheduled { kickoff },
        };
        let goals = match status {
            Status::Scheduled { .. } | Status::Postponed => None,
            _ => {
                let g = |c: &Value| {
                    let s = c.get("score");
                    let n = s.and_then(Value::as_u64).or_else(|| {
                        s.and_then(Value::as_str)
                            .and_then(|s| s.trim().parse::<u64>().ok())
                    });
                    n.unwrap_or(0).min(255) as u8
                };
                Some((g(home), g(away)))
            }
        };
        let round = ev
            .pointer("/week/number")
            .and_then(Value::as_u64)
            .map(|n| format!("{n}ª rodada"))
            .unwrap_or_default();
        out.push(Match {
            id: MatchId {
                provider: Provider::Espn,
                league,
                id,
            },
            round,
            home: team(home, "Casa"),
            away: team(away, "Fora"),
            goals,
            status,
        });
    }
    Ok(out)
}

fn stat_value(stats: &Value, key: &str) -> Option<String> {
    let item = stats
        .as_array()?
        .iter()
        .find(|s| text(s, &["name"]) == key)?;
    let v = match item.get("displayValue") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    (!v.is_empty()).then_some(v)
}

fn roster_side(roster: &Value, side: &str, index: usize) -> Lineup {
    let list = roster.as_array();
    let r = list
        .and_then(|l| l.iter().find(|r| text(r, &["homeAway"]) == side))
        .or_else(|| list.and_then(|l| l.get(index)));
    let Some(r) = r else {
        return Lineup::default();
    };
    let players: Vec<&Value> = r
        .get("roster")
        .and_then(Value::as_array)
        .map(|l| l.iter().collect())
        .unwrap_or_default();
    let starter = |p: &&Value| p.get("starter").and_then(Value::as_bool) == Some(true);
    let named = |p: &Value| {
        let a = p.get("athlete").unwrap_or(&Value::Null);
        let name = [text(a, &["shortName"]), text(a, &["displayName"])]
            .into_iter()
            .find(|n| !n.is_empty())
            .unwrap_or("");
        let jersey = match p.get("jersey") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        (clean(&jersey, 8), clean(name, 48))
    };
    let flagged = players.iter().any(starter);
    let (start, rest): (Vec<&Value>, Vec<&Value>) = if flagged {
        players.iter().partition(|p| starter(p))
    } else {
        // KPlayer's: no one flagged, the first eleven.
        let n = players.len().min(11);
        (players[..n].to_vec(), players[n..].to_vec())
    };
    Lineup {
        formation: clean(text(r, &["formation"]), 20),
        start: start
            .into_iter()
            .map(named)
            .filter(|(_, n)| !n.is_empty())
            .take(11)
            .collect(),
        subs: rest
            .into_iter()
            .map(named)
            .filter(|(_, n)| !n.is_empty())
            .take(15)
            .collect(),
        coach: String::new(),
    }
}

fn event_kind(type_text: &str) -> Option<EventKind> {
    let low = type_text.to_ascii_lowercase();
    if low.starts_with("var") {
        Some(EventKind::Var)
    } else if low.contains("own") && low.contains("goal") {
        Some(EventKind::OwnGoal)
    } else if low.contains("penalt") {
        let missed = ["miss", "saved", "no goal", "off target"]
            .iter()
            .any(|w| low.contains(w));
        Some(if missed {
            EventKind::MissedPenalty
        } else {
            EventKind::Penalty
        })
    } else if low.contains("goal") {
        Some(EventKind::Goal)
    } else if low.contains("card") || low.contains("yellow") || low.contains("red") {
        // A second yellow is a red.
        Some(if low.contains("red") {
            EventKind::Red
        } else {
            EventKind::Yellow
        })
    } else if low.contains("substit") {
        Some(EventKind::Sub)
    } else {
        None
    }
}

/// The detail of an ESPN `summary` answer.
pub fn parse_espn_summary(body: &[u8]) -> Result<Detail, ScoresError> {
    let data = parse_json(body)?;
    let venue = data.pointer("/gameInfo/venue").unwrap_or(&Value::Null);
    let attendance = data
        .pointer("/gameInfo/attendance")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0)
        .map(|n| n.min(u32::MAX as u64) as u32);
    let referee = data
        .pointer("/gameInfo/officials/0")
        .map(|o| {
            [text(o, &["displayName"]), text(o, &["fullName"])]
                .into_iter()
                .find(|n| !n.is_empty())
                .unwrap_or("")
        })
        .unwrap_or("");

    let competitors = data.pointer("/header/competitions/0/competitors");
    let home_comp = find_side(competitors, "home");
    let away_comp = find_side(competitors, "away");
    let form_of = |c: Option<&Value>| {
        c.map(|c| {
            [text(c, &["form"]), text(c, &["team", "form"])]
                .into_iter()
                .find(|f| !f.is_empty())
                .unwrap_or("")
        })
        .map(|f| clean(f, 20))
        .unwrap_or_default()
    };
    let home_id = home_comp
        .map(|c| text(c, &["team", "id"]))
        .unwrap_or("")
        .to_owned();

    // Statistics, KPlayer's keys and order.
    let teams = data
        .pointer("/boxscore/teams")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let by_id = |id: &str, index: usize| {
        teams
            .iter()
            .find(|t| !id.is_empty() && text(t, &["team", "id"]) == id)
            .or_else(|| teams.get(index))
    };
    let away_id = away_comp
        .map(|c| text(c, &["team", "id"]))
        .unwrap_or("")
        .to_owned();
    let home_stats = by_id(&home_id, 0).and_then(|t| t.get("statistics"));
    let away_stats = by_id(&away_id, 1).and_then(|t| t.get("statistics"));
    let mut stats = Vec::new();
    for key in STAT_KEYS {
        let h = home_stats.and_then(|s| stat_value(s, key));
        let a = away_stats.and_then(|s| stat_value(s, key));
        if h.is_none() && a.is_none() {
            continue;
        }
        stats.extend(build_stat(key, h, a));
    }

    // Key events: the first MAX_EVENTS, then KPlayer's filter.
    let mut events = Vec::new();
    for ev in data
        .get("keyEvents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_EVENTS)
    {
        let Some(kind) = event_kind(text(ev, &["type", "text"])) else {
            continue;
        };
        let who = |i: usize| {
            ev.pointer(&format!("/participants/{i}/athlete/displayName"))
                .and_then(Value::as_str)
                .map(|n| clean(n, 48))
                .unwrap_or_default()
        };
        let minute = clean(text(ev, &["clock", "displayValue"]), 12);
        let team_id = text(ev, &["team", "id"]);
        events.push(Event {
            minute: if minute.is_empty() {
                "--".into()
            } else {
                minute
            },
            kind,
            home: !home_id.is_empty() && team_id == home_id,
            player: who(0),
            assist: who(1),
        });
    }

    let rosters = data.get("rosters");
    let lineups = rosters
        .filter(|r| r.as_array().is_some_and(|l| !l.is_empty()))
        .map(|r| [roster_side(r, "home", 0), roster_side(r, "away", 1)])
        .filter(|l| !l[0].start.is_empty() || !l[1].start.is_empty());

    Ok(Detail {
        venue: clean(text(venue, &["fullName"]), 70),
        city: clean(text(venue, &["address", "city"]), 40),
        attendance,
        referee: clean(referee, 60),
        stats,
        events,
        lineups,
        form: [form_of(home_comp), form_of(away_comp)],
    })
}
