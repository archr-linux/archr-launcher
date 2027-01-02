//! Datagram protocol (`volume 60 [muted]`, `brightness 40`) and the icon it
//! selects; and the battery card (`battery-low 10 [nosave]`, `battery 3 LEFT TOTAL
//! game|menu`, a second of archr-battery-guard's countdown).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    VolumeX,
    Volume1,
    Volume2,
    Sun,
}

impl Icon {
    pub const ALL: [Self; 4] = [Self::VolumeX, Self::Volume1, Self::Volume2, Self::Sun];

    /// Unmodified Lucide source, shared with the launcher theme.
    pub fn svg(self) -> &'static str {
        match self {
            Self::VolumeX => include_str!("../../../themes/default/icons/volume-x.svg"),
            Self::Volume1 => include_str!("../../../themes/default/icons/volume-1.svg"),
            Self::Volume2 => include_str!("../../../themes/default/icons/volume-2.svg"),
            Self::Sun => include_str!("../../../themes/default/icons/sun.svg"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    pub icon: Icon,
    /// Percent, 0..=100.
    pub level: u8,
}

/// The battery card: the level, the countdown (seconds left of the total)
/// for the critical one, and whether a game is being saved; on the low
/// card (`battery-low 10 nosave`), `game` says the open game saves no state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub level: u8,
    pub left: Option<(u8, u8)>,
    pub game: bool,
}

/// The cards over the screen: the battery's, and "this emulator saves no
/// state" when the switcher's shortcut cannot save the game (`nostate`);
/// how to leave a port or a game, when the two buttons were let go before the time
/// (`port-exit`, from input_sense);
/// the diagnostic report's, as archr-report --osd starts and ends
/// (`report start|done|failed`); runemu.sh's, while it extracts a disc kept
/// in an archive or finds no room for it (`disc start|nospace`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    Battery(Battery),
    NoState,
    PortExit,
    Report(Report),
    Disc(Disc),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disc {
    Start,
    NoSpace,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    Start,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Level(Message),
    Alert(Alert),
}

/// A level pill or a battery card; anything else is `None`.
pub fn parse_notice(text: &str) -> Option<Notice> {
    let words: Vec<&str> = text.split_ascii_whitespace().collect();
    let number = |w: &str| w.parse::<u8>().ok().filter(|n| *n <= 100);
    match words[..] {
        ["nostate"] => Some(Notice::Alert(Alert::NoState)),
        ["port-exit"] => Some(Notice::Alert(Alert::PortExit)),
        ["report", step] => Some(Notice::Alert(Alert::Report(match step {
            "start" => Report::Start,
            "done" => Report::Done,
            "failed" => Report::Failed,
            _ => return None,
        }))),
        ["disc", step] => Some(Notice::Alert(Alert::Disc(match step {
            "start" => Disc::Start,
            "nospace" => Disc::NoSpace,
            _ => return None,
        }))),
        ["battery-low", level] => Some(Notice::Alert(Alert::Battery(Battery {
            level: number(level)?,
            left: None,
            game: false,
        }))),
        // The open game saves no state on the way out: save it in-game now.
        ["battery-low", level, "nosave"] => Some(Notice::Alert(Alert::Battery(Battery {
            level: number(level)?,
            left: None,
            game: true,
        }))),
        ["battery", level, left, total, game @ ("game" | "menu")] => {
            let (left, total) = (number(left)?, number(total)?);
            (left >= 1 && left <= total).then_some(())?;
            Some(Notice::Alert(Alert::Battery(Battery {
                level: number(level)?,
                left: Some((left, total)),
                game: game == "game",
            })))
        }
        _ => parse(text).map(Notice::Level),
    }
}

/// Parses one message; anything else (unknown kind, missing or non-numeric
/// level, extra words) is `None`. Levels above 100 are clamped.
pub fn parse(text: &str) -> Option<Message> {
    let mut words = text.split_ascii_whitespace();
    let kind = words.next()?;
    let level = words.next()?.parse::<u32>().ok()?.min(100) as u8;
    let flag = words.next();
    if words.next().is_some() {
        return None;
    }
    let icon = match (kind, flag) {
        ("volume", None) => volume_icon(level, false),
        ("volume", Some("muted")) => volume_icon(level, true),
        ("brightness", None) => Icon::Sun,
        _ => return None,
    };
    Some(Message { icon, level })
}

fn volume_icon(level: u8, muted: bool) -> Icon {
    match level {
        _ if muted => Icon::VolumeX,
        0 => Icon::VolumeX,
        1..=49 => Icon::Volume1,
        _ => Icon::Volume2,
    }
}

/// Remote support's pill over a game (archr-remote-support): `support wait
/// MINUTES` while the team has not joined, `support ok` once it has,
/// `support off` to take it away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Wait(u8),
    Connected,
    Off,
}
pub fn parse_support(text: &str) -> Option<Support> {
    let words: Vec<&str> = text.split_ascii_whitespace().collect();
    match words[..] {
        ["support", "off"] => Some(Support::Off),
        ["support", "ok"] => Some(Support::Connected),
        ["support", "wait", minutes] => minutes
            .parse::<u8>()
            .ok()
            .filter(|m| *m <= 99)
            .map(Support::Wait),
        _ => None,
    }
}

/// The screen before a game while it fetches or unpacks what it needs the
/// first time (archr-prepare): `prepare TITLE STEPS CURRENT DONE TOTAL
/// SPEED CANCEL`, tab separated, sent whole every half second. STEPS are
/// `|` separated: `debian`, `runtime:NAME`, `rtp:VERSION`, `disc`; the ones
/// before CURRENT are done. `prepare end` takes the screen away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prepare {
    pub title: String,
    pub steps: Vec<Step>,
    pub current: usize,
    /// Bytes so far and expected (0: unknown), and per second (0: not yet).
    pub done: u64,
    pub total: u64,
    pub per_second: u64,
    /// B stops it and goes back to the launcher.
    pub cancel: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Debian,
    Runtime(String),
    Rtp(String),
    Disc,
}
impl Step {
    fn parse(word: &str) -> Option<Self> {
        // A long name is cut, not refused: the screen still shows.
        let named =
            |name: &str| Some(name.chars().take(40).collect::<String>()).filter(|n| !n.is_empty());
        match word.split_once(':') {
            None if word == "debian" => Some(Self::Debian),
            None if word == "disc" => Some(Self::Disc),
            Some(("runtime", name)) => named(name).map(Self::Runtime),
            Some(("rtp", name)) => named(name).map(Self::Rtp),
            _ => None,
        }
    }
    /// It unpacks instead of downloading.
    pub fn unpacks(&self) -> bool {
        matches!(self, Self::Disc)
    }
}

/// `Some(None)` takes the screen away; `None` is not a prepare message.
pub fn parse_prepare(text: &str) -> Option<Option<Prepare>> {
    if text.trim() == "prepare end" {
        return Some(None);
    }
    let fields: Vec<&str> = text.strip_prefix("prepare\t")?.split('\t').collect();
    let [title, steps, current, done, total, speed, cancel] = fields[..] else {
        return None;
    };
    let steps: Vec<Step> = steps.split('|').map(Step::parse).collect::<Option<_>>()?;
    let current: usize = current.parse().ok()?;
    if steps.is_empty() || steps.len() > 6 || current >= steps.len() {
        return None;
    }
    let title: String = title.chars().filter(|c| !c.is_control()).take(80).collect();
    Some(Some(Prepare {
        title,
        steps,
        current,
        done: done.parse().ok()?,
        total: total.parse().ok()?,
        per_second: speed.parse().ok()?,
        cancel: cancel == "1",
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn prepare_messages_carry_the_whole_screen() {
        let text = "prepare\tThe Binding of Isaac\tdebian|runtime:mono-6.12\t0\t45000000\t72839168\t2100000\t1";
        let shown = parse_prepare(text).unwrap().unwrap();
        assert_eq!(shown.title, "The Binding of Isaac");
        assert_eq!(
            shown.steps,
            [Step::Debian, Step::Runtime("mono-6.12".into())]
        );
        assert_eq!(
            (shown.current, shown.done, shown.total),
            (0, 45000000, 72839168)
        );
        assert!(shown.cancel);
        assert_eq!(parse_prepare("prepare end"), Some(None));
        for bad in [
            "prepare\tX\tdebian\t1\t0\t0\t0\t1",
            "prepare\tX\tnetflix\t0\t0\t0\t0\t1",
            "prepare\tX\truntime:\t0\t0\t0\t0\t1",
            "prepare\tX\tdisc\t0\t-1\t0\t0\t0",
            "prepare X disc 0 0 0 0 0",
            "volume 10",
        ] {
            assert_eq!(parse_prepare(bad), None, "{bad}");
        }
    }

    use super::*;

    #[test]
    fn support_messages_say_the_minutes_the_team_or_off() {
        assert_eq!(parse_support("support wait 54"), Some(Support::Wait(54)));
        assert_eq!(parse_support("support ok"), Some(Support::Connected));
        assert_eq!(parse_support("support off"), Some(Support::Off));
        for bad in [
            "support",
            "support wait",
            "support wait 100",
            "support wait -1",
            "support on",
            "volume 10",
        ] {
            assert_eq!(parse_support(bad), None, "{bad}");
        }
        // Not a level or a card.
        assert_eq!(parse_notice("support ok"), None);
    }

    fn msg(icon: Icon, level: u8) -> Option<Message> {
        Some(Message { icon, level })
    }

    #[test]
    fn parses_volume_and_brightness() {
        assert_eq!(parse("volume 60"), msg(Icon::Volume2, 60));
        assert_eq!(parse("  volume\t49\n"), msg(Icon::Volume1, 49));
        assert_eq!(parse("volume 60 muted"), msg(Icon::VolumeX, 60));
        assert_eq!(parse("brightness 40"), msg(Icon::Sun, 40));
        assert_eq!(parse("brightness 0"), msg(Icon::Sun, 0));
        assert_eq!(parse("volume 250"), msg(Icon::Volume2, 100));
    }

    #[test]
    fn icon_follows_level_and_mute() {
        assert_eq!(volume_icon(0, false), Icon::VolumeX);
        assert_eq!(volume_icon(1, false), Icon::Volume1);
        assert_eq!(volume_icon(49, false), Icon::Volume1);
        assert_eq!(volume_icon(50, false), Icon::Volume2);
        assert_eq!(volume_icon(100, false), Icon::Volume2);
        assert_eq!(volume_icon(100, true), Icon::VolumeX);
    }

    #[test]
    fn rejects_malformed_input() {
        for text in [
            "",
            "volume",
            "volume -5",
            "volume 6.5",
            "volume sixty",
            "volume 60 loud",
            "volume 60 muted now",
            "brightness 40 muted",
            "Volume 60",
            "wifi 3",
            "\u{0}\u{ff}",
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn parses_battery_cards() {
        let battery =
            |level, left, game| Some(Notice::Alert(Alert::Battery(Battery { level, left, game })));
        assert_eq!(parse_notice("nostate"), Some(Notice::Alert(Alert::NoState)));
        assert_eq!(
            parse_notice("port-exit"),
            Some(Notice::Alert(Alert::PortExit))
        );
        assert_eq!(
            parse_notice("report done"),
            Some(Notice::Alert(Alert::Report(Report::Done)))
        );
        assert_eq!(
            parse_notice("disc nospace"),
            Some(Notice::Alert(Alert::Disc(Disc::NoSpace)))
        );
        assert_eq!(parse_notice("disc"), None);
        assert_eq!(parse_notice("disc later"), None);
        assert_eq!(parse_notice("battery-low 10"), battery(10, None, false));
        assert_eq!(parse_notice("battery-low 5 nosave"), battery(5, None, true));
        assert_eq!(parse_notice("battery-low 5 later"), None);
        assert_eq!(
            parse_notice("battery 3 8 8 game"),
            battery(3, Some((8, 8)), true)
        );
        assert_eq!(
            parse_notice("battery 3 1 8 menu"),
            battery(3, Some((1, 8)), false)
        );
        assert_eq!(
            parse_notice("volume 60"),
            Some(Notice::Level(Message {
                icon: Icon::Volume2,
                level: 60
            }))
        );
        for text in [
            "battery 3 9 8 game",
            "battery 3 0 8 game",
            "battery 3 8 8",
            "battery-low",
            "battery-low 300",
            "battery 3 8 8 other",
            "report",
            "report later",
            "report done now",
        ] {
            assert_eq!(parse_notice(text), None, "{text}");
        }
    }

    #[test]
    fn icons_are_unmodified_lucide() {
        for icon in Icon::ALL {
            assert!(icon
                .svg()
                .starts_with("<!-- @license lucide-static v0.468.0 - ISC -->"));
            assert!(icon.svg().contains("stroke=\"currentColor\""));
        }
    }
}
