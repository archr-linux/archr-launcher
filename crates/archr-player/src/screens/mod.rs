//! The screens, one file per group of mock-ups. Registered screens are the
//! ones built so far: `--screen`, `--capture` and tests/captures.rs use
//! this list.
use crate::app::Cx;
use crate::library::{Index, MediaKind};
use crate::nav::{Nav, Screen, ScreenId, Stack};
use archr_player_proto::{Command, Item, Kind, MAX_QUEUE};
use std::path::{Path, PathBuf};

pub mod adult;
pub mod archive;
pub mod commands;
pub mod diag;
pub mod empty;
pub mod files;
mod folders;
pub mod home;
pub mod icons;
pub mod iptv;
pub mod keys;
pub mod library;
pub mod medialist;
pub mod music;
pub mod news;
pub mod notices;
pub mod onboarding;
pub mod options;
pub mod pickers;
pub mod pin;
pub mod playlists;
mod queue;
pub mod radio;
pub mod scores;
pub mod screensaver;
pub(crate) mod search;
pub mod smart;
pub mod spotify;
pub mod spotify_lib;
pub mod spotify_play;
pub mod text_page;
pub mod transfer;
pub mod ui;
pub mod video;
pub mod visualizer;
pub mod vod;
pub mod weather;

pub use folders::{Folder, Places};
pub use library::{Album, Grid, Songs};
pub use music::{MusicScreen, MusicTab};
pub use search::{key_rects as search_key_rects, Search};
pub use visualizer::Visualizer;

/// Every screen that can be opened and captured.
pub const REGISTERED: &[ScreenId] = &[
    ScreenId::S00,
    ScreenId::S01,
    ScreenId::S02,
    ScreenId::S03a,
    ScreenId::S03b,
    ScreenId::S03c,
    ScreenId::S03d,
    ScreenId::S03e,
    ScreenId::S03f,
    ScreenId::S04(0),
    ScreenId::S04(1),
    ScreenId::S04(2),
    ScreenId::S04(3),
    ScreenId::S04(4),
    ScreenId::S04(5),
    ScreenId::S04(6),
    ScreenId::S04(7),
    ScreenId::S04(8),
    ScreenId::S04(9),
    ScreenId::S04(10),
    ScreenId::S04(11),
    ScreenId::S04(12),
    ScreenId::S04(13),
    ScreenId::S04(14),
    ScreenId::S04(15),
    ScreenId::S04(16),
    ScreenId::S04(17),
    ScreenId::S05,
    ScreenId::S06a,
    ScreenId::S06b,
    ScreenId::S07a,
    ScreenId::S07b,
    ScreenId::S07c,
    ScreenId::S07d,
    ScreenId::S07e,
    ScreenId::S07f,
    ScreenId::S07g,
    ScreenId::S07h,
    ScreenId::S07i,
    ScreenId::S08a,
    ScreenId::S08b,
    ScreenId::S08c,
    ScreenId::S08d,
    ScreenId::S08e,
    ScreenId::S08f,
    ScreenId::S08g,
    ScreenId::S09a,
    ScreenId::S09b,
    ScreenId::S09c,
    ScreenId::S09d,
    ScreenId::S09e,
    ScreenId::S09f,
    ScreenId::S09g,
    ScreenId::S09h,
    ScreenId::S09i,
    ScreenId::S10a,
    ScreenId::S10b,
    ScreenId::S10c,
    ScreenId::S10d,
    ScreenId::S10e,
    ScreenId::S10f,
    ScreenId::S10h,
    ScreenId::S10i,
    ScreenId::S10j,
    ScreenId::S10k,
    ScreenId::S10l,
    ScreenId::S10m,
    ScreenId::S10n,
    ScreenId::S11a,
    ScreenId::S11b,
    ScreenId::S11c,
    ScreenId::S12a,
    ScreenId::S12b,
    ScreenId::S12c,
    ScreenId::S12d,
    ScreenId::S12e,
    ScreenId::S12f,
    ScreenId::S12g,
    ScreenId::S12h,
    ScreenId::S12i,
    ScreenId::S12j,
    ScreenId::S12k,
    ScreenId::S12l,
    ScreenId::S13a,
    ScreenId::S13b,
    ScreenId::S14a,
    ScreenId::S14b,
    ScreenId::S14c,
    ScreenId::S15a,
    ScreenId::S15b,
    ScreenId::S15c,
    ScreenId::S16a,
    ScreenId::S16b,
    ScreenId::S16d,
    ScreenId::S16f,
    ScreenId::S16g,
    ScreenId::S16h,
    ScreenId::S16i,
    ScreenId::S16j,
    ScreenId::S16k,
    ScreenId::S18a,
    ScreenId::S18b,
    ScreenId::S18c,
    ScreenId::S18d,
    ScreenId::S17,
    ScreenId::S19,
    ScreenId::S20,
    ScreenId::S21,
    ScreenId::S21c,
    ScreenId::S22,
    ScreenId::S22b,
    ScreenId::S22bConfirm,
    ScreenId::S30a,
    ScreenId::S30b,
    ScreenId::S31a,
    ScreenId::S31b,
    ScreenId::S31c,
    ScreenId::S31d,
    ScreenId::S31e,
    ScreenId::S31f,
    ScreenId::S34a,
    ScreenId::S34b,
    ScreenId::S32a,
    ScreenId::S32b,
    ScreenId::S32c,
    ScreenId::S34c,
    ScreenId::S34d,
    ScreenId::S34e,
    ScreenId::S33a,
    ScreenId::S33b,
    ScreenId::S33c,
    ScreenId::S33d,
    ScreenId::S33e,
    ScreenId::S33f,
    ScreenId::S33g,
    ScreenId::S33h,
    ScreenId::S33i,
    ScreenId::S33j,
    ScreenId::S33k,
    ScreenId::S33l,
    ScreenId::S33m,
    ScreenId::S33n,
    ScreenId::S40a,
    ScreenId::S40b,
    ScreenId::S40c,
    ScreenId::S40d,
    ScreenId::S40e,
    ScreenId::S40f,
    ScreenId::S40g,
    ScreenId::S40i,
    ScreenId::S40j,
    ScreenId::S40k,
    ScreenId::S40l,
    ScreenId::S40o,
    ScreenId::S40h,
    ScreenId::S40m,
    ScreenId::S40q,
    ScreenId::S40n,
];

/// What a pushed screen opens, handed over in [`Cx::pending`].
#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    /// S07e with an album's tracks.
    Album { artist: String, album: String },
    /// S07e with an artist's tracks.
    Artist(String),
    /// S07f at this folder (its root: B there goes back to Locais).
    Folder(PathBuf),
    /// S07i, B going back to `from`, with `query` typed.
    Search { from: ScreenId, query: String },
    /// S08e or S17 showing these bands, standing still (captures of the
    /// mock-ups).
    Bands(Box<[f32; crate::viz::BANDS]>),
    /// A notice (S03) and the screen it leads to once accepted.
    Then(ScreenId),
    /// S20 with the focus on "Criar backup" (Options › Backup e
    /// restauração).
    Backup,
    /// S12b/S12c with this group of channels (its key).
    IptvGroup(String),
    /// S12g with this address typed.
    Url(String),
    /// S22/S22b: why the PIN is asked (and the first entry to confirm).
    Pin(pin::PinStep),
    /// S02 on `page` (from 0), opened from `from` (its crumb).
    Terms { page: usize, from: ScreenId },
    /// S00 standing still with its first chips lit (the mock-up).
    SplashAt(usize),
    /// The Spotify setup at this view (S31a-S31f, S34a, S34b).
    Spotify(spotify::SetupView),
    /// S31c with this typed (the mock-up's capture).
    SpotifyTyped(String),
    /// S33b with the liked songs.
    SpotifyLiked,
    /// S33b with a playlist's tracks.
    SpotifyPlaylist(crate::spotify::webapi::Playlist),
    /// S33c with these words searched (empty: nothing yet).
    SpotifySearch(String),
    /// S33f with an album's tracks.
    SpotifyAlbum(crate::spotify::webapi::Album),
    /// S33e with an artist's page.
    SpotifyArtist(crate::spotify::webapi::Artist),
    /// S10m for this service's key.
    Service(crate::keys::Service),
    /// S16i standing at this progress (the mock-up's capture: nothing is
    /// copied).
    FileProgress(crate::files::ops::Progress),
    /// S16b or S16d on this compressed file or media list.
    File(PathBuf),
    /// S18b for this device (its id).
    SmartDevice(String),
    /// S18c or S18d with this user code (typed, or being linked).
    SmartCode(String),
    /// S16b standing at this listing of `path` (the mock-up's capture: 7-Zip
    /// is not run).
    ArchiveListed {
        path: PathBuf,
        size: u64,
        entries: Vec<crate::files::archive::ArchiveEntry>,
    },
    /// An Arquivos screen (S40b-S40q) over the panes, on their state.
    Arquivos(crate::arquivos::Shared),
}

/// The screen of `id`. Ids not built yet open the library (S07a).
pub fn build(id: ScreenId, cx: &mut Cx) -> Box<dyn Screen> {
    use ScreenId::*;
    match id {
        S00 => match cx.pending.take() {
            Some(Open::SplashAt(lit)) => Box::new(onboarding::Splash::frozen(lit)),
            other => {
                cx.pending = other;
                Box::new(onboarding::Splash::for_app(cx))
            }
        },
        S01 => Box::new(onboarding::Welcome::new(cx)),
        S02 => {
            let (page, from) = match cx.pending.take() {
                Some(Open::Terms { page, from }) => (page, from),
                other => {
                    cx.pending = other;
                    (0, S10a)
                }
            };
            Box::new(text_page::TextPage::terms(cx, page, from))
        }
        S04(page) => Box::new(commands::Commands::new(usize::from(page))),
        S05 => Box::new(onboarding::NewsScreen::new(options::VERSION)),
        S03a | S03b | S03c | S03e | S03f => {
            let n = notices::Notice::of(id).expect("a notice");
            let then = match cx.pending.take() {
                Some(Open::Then(then)) => then,
                other => {
                    cx.pending = other;
                    n.target()
                }
            };
            notices::notice_screen(cx, n, then)
        }
        // The layout is `preferences.json`'s (F154); S06b shows the
        // inverted one whatever it says (`--screen s06b`, captures).
        S06a => Box::new(home::Home::new(cx)),
        S06b => Box::new(home::Home::inverted(cx)),
        S07b => Box::new(Grid::new(cx, S07b)),
        S07c => Box::new(Grid::new(cx, S07c)),
        S07d => Box::new(Grid::new(cx, S07d)),
        S07e => Box::new(Album::new(cx)),
        S07f => Box::new(Folder::new(cx)),
        S07g => Box::new(Places::new(cx)),
        S07h => Box::new(Songs::new(cx, S07h)),
        S07i => Box::new(Search::new(cx)),
        S07a => Box::new(Songs::new(cx, S07a)),
        // S11b is S11a while a station connects (the daemon's state says).
        S11a | S11b => Box::new(radio::RadioScreen::new(cx)),
        S03d => Box::new(adult::AgeScreen::new(cx)),
        S22 | S22b | S22bConfirm => Box::new(pin::PinScreen::open(cx, id)),
        S12a | S12b | S12c | S12d | S12e | S12f | S12g | S12h | S12i | S12j | S12l => {
            Box::new(iptv::IptvScreen::open(cx, id))
        }
        S12k => {
            if !matches!(cx.pending, Some(Open::Search { .. })) {
                cx.pending = Some(Open::Search {
                    from: S12a,
                    query: String::new(),
                });
            }
            Box::new(iptv::IptvScreen::open(cx, id))
        }
        S11c => {
            if !matches!(cx.pending, Some(Open::Search { .. })) {
                cx.pending = Some(Open::Search {
                    from: S11a,
                    query: String::new(),
                });
            }
            Box::new(radio::RadioScreen::new(cx))
        }
        S08a | S08b | S08c | S08d => MusicScreen::open(cx, MusicTab::of(id)),
        S08e => Box::new(Visualizer::new(cx)),
        S08f => Box::new(pickers::Equalizer::new(cx)),
        S08g => Box::new(pickers::SleepTimer::new(cx)),
        S10a => options::Options::open(cx, options::Section::General),
        S10b => options::Options::open(cx, options::Section::Video),
        S10c => options::Options::open(cx, options::Section::Music),
        S10d => options::Options::open(cx, options::Section::Iptv),
        S10e => options::Options::open(cx, options::Section::Radio),
        S10f => options::Options::open(cx, options::Section::Weather),
        S10h => options::Options::open(cx, options::Section::Screensaver),
        S17 => Box::new(screensaver::Screensaver::new(cx)),
        S19 => Box::new(transfer::TransferScreen::new(cx)),
        S20 => Box::new(diag::DiagScreen::new(cx)),
        S10i => options::Options::open(cx, options::Section::About),
        S10j => Box::new(text_page::TextPage::credits(cx)),
        S21 => Box::new(playlists::Playlists::new(cx)),
        S21c => options::Options::naming_open(cx, crate::fixture::TAKEN_PLAYLIST),
        S09a | S09b | S09c | S09d | S09e | S09f | S09g | S09h | S09i => {
            Box::new(video::VideoScreen::new(cx, id))
        }
        S30a | S30b => Box::new(spotify::SpotifyTab::new(cx, id)),
        S31a | S31b | S31c | S31d | S31e | S31f | S34a | S34b => {
            Box::new(spotify::SpotifySetup::open(cx, id))
        }
        S32a | S32b | S32c | S34c | S34d | S34e => {
            Box::new(spotify_play::SpotifyPlayer::open(cx, id))
        }
        S10k => options::Options::open(cx, options::Section::Spotify),
        S10l => options::Options::open(cx, options::Section::Accounts),
        S10m => Box::new(keys::KeyPage::open(cx)),
        S10n => Box::new(options::Options::for_news(cx)),
        S13a | S13b => Box::new(news::NewsScreen::open(cx, id)),
        S14a => Box::new(scores::ScoresScreen::open(cx, S14a)),
        // A match needs the row A picked: without one (a direct open), the list.
        S14b | S14c if cx.scores_link.pick.is_none() => {
            Box::new(scores::ScoresScreen::open(cx, S14a))
        }
        S14b | S14c => Box::new(scores::MatchScreen::open(cx, id)),
        S15a | S15b | S15c => Box::new(weather::WeatherScreen::open(cx, id)),
        S16b => Box::new(archive::ArchiveScreen::open(cx)),
        S16d => Box::new(medialist::MediaListScreen::open(cx)),
        S16a | S16f | S16g | S16h | S16i | S16j | S16k => {
            Box::new(files::FilesScreen::open(cx, id))
        }
        S18a | S18b => Box::new(smart::SmartScreen::open(cx, id)),
        S18c | S18d => Box::new(smart::SmartLink::open(cx, id)),
        S33a | S33b | S33c | S33d | S33e | S33f | S33g | S33h | S33i | S33j | S33k | S33l
        | S33m | S33n => spotify_lib::build(id, cx),
        S40a => Box::new(crate::arquivos::PanesScreen::build(cx)),
        S40b => Box::new(crate::arquivos::PlacesScreen::build(cx)),
        S40c | S40d => Box::new(crate::arquivos::ActionsScreen::build(cx, id)),
        S40l => Box::new(crate::arquivos::ViewScreen::build(cx)),
        S40o => Box::new(crate::arquivos::NameScreen::build(cx)),
        S40e => Box::new(crate::arquivos::TransferScreen::build(cx)),
        S40f => Box::new(crate::arquivos::ConflictScreen::build(cx)),
        S40g => Box::new(crate::arquivos::DeleteScreen::build(cx)),
        S40j => Box::new(crate::arquivos::TrashScreen::build(cx)),
        S40i => Box::new(crate::arquivos::PropsScreen::build(cx)),
        S40k => Box::new(crate::arquivos::SearchScreen::build(cx)),
        S40h | S40m | S40q => crate::arquivos::editor::build(cx, id),
        S40n => Box::new(crate::arquivos::OutputScreen::build(cx)),
    }
}

/// The library tabs in the mock-ups' order (`media.js`, LIB_TABS, and
/// Spotify before the search: `spotify.js`, `tabsSp`); the Pastas tab
/// opens on Locais (S07g), its folders (S07f) inside it; the Spotify tab
/// opens on what [`spotify::spotify_tab`] says.
pub const TABS: [ScreenId; 8] = [
    ScreenId::S07a,
    ScreenId::S07b,
    ScreenId::S07c,
    ScreenId::S07d,
    ScreenId::S07g,
    ScreenId::S07h,
    ScreenId::S30a,
    ScreenId::S07i,
];

/// Position of `id` in the tab bar (S07f is the Pastas tab too; S30b and
/// the Spotify screens the Spotify tab).
pub fn tab_of(id: ScreenId) -> usize {
    let id = match id {
        ScreenId::S07f => ScreenId::S07g,
        ScreenId::S30b
        | ScreenId::S32a
        | ScreenId::S32b
        | ScreenId::S34c
        | ScreenId::S34d
        | ScreenId::S34e
        | ScreenId::S33a
        | ScreenId::S33d
        | ScreenId::S33g
        | ScreenId::S33h
        | ScreenId::S33i
        | ScreenId::S33j
        | ScreenId::S33m
        | ScreenId::S33n => ScreenId::S30a,
        id => id,
    };
    TABS.iter().position(|t| *t == id).unwrap_or(0)
}

/// L1 (`step` -1) or R1 (+1) from the tab of `from`: the next tab replaces
/// this one, so the stack keeps its depth.
pub fn tab_step(cx: &mut Cx, from: ScreenId, step: i32) -> Nav {
    let n = TABS.len() as i32;
    let at = (tab_of(from) as i32 + step).rem_euclid(n) as usize;
    let mut to = TABS[at];
    if to == ScreenId::S30a {
        to = spotify::spotify_tab(cx);
    }
    if to == ScreenId::S07i {
        cx.pending = Some(Open::Search {
            from,
            query: String::new(),
        });
    }
    Nav::Replace(to)
}

/// The stack the app starts with: the home at the root and `start` over
/// it (the player of `--open FILE`, a `--screen`), so B there goes home
/// and B on the home leaves the app.
pub fn stack_on(start: ScreenId, cx: &mut Cx) -> Stack {
    let mut stack = Stack::new(build(ScreenId::S06a, cx));
    if !matches!(start, ScreenId::S06a | ScreenId::S06b) {
        stack.apply(Nav::Push(start), cx, &mut |id, cx| build(id, cx));
    }
    stack
}

/// The terms (S02) from `from`, on the page that screen opens them on.
pub fn open_terms(cx: &mut Cx, from: ScreenId) -> Nav {
    cx.pending = Some(Open::Terms {
        page: text_page::terms_page_for(from),
        from,
    });
    Nav::Push(ScreenId::S02)
}

/// Push `id` when it is built, stay otherwise (the player, the options).
pub fn open(id: ScreenId) -> Nav {
    if REGISTERED.contains(&id) {
        Nav::Push(id)
    } else {
        Nav::Stay
    }
}

/// X on the library, L1/R1 on the home: the player of what is open
/// (music and radio S08a, a video S09a, a live channel S09f).
pub fn to_player(cx: &Cx) -> Nav {
    let Some(snap) = cx.now_playing.as_ref().filter(|s| s.item.is_some()) else {
        return Nav::Stay;
    };
    open(match snap.kind {
        Some(Kind::Video) => ScreenId::S09a,
        Some(Kind::Stream) => ScreenId::S09f,
        _ => ScreenId::S08a,
    })
}

/// The entries of `index` in the folder of `entry` with its kind, in index
/// order (name order: KPlayer's `build_queue`), and where `entry` is in it.
pub fn folder_queue(index: &Index, entry: usize) -> (Vec<usize>, usize) {
    let Some(e) = index.entries.get(entry) else {
        return (Vec::new(), 0);
    };
    let dir = e.path.parent();
    let list: Vec<usize> = index
        .entries
        .iter()
        .enumerate()
        .filter(|(_, o)| o.kind == e.kind && o.path.parent() == dir)
        .map(|(i, _)| i)
        .collect();
    let at = list.iter().position(|&i| i == entry).unwrap_or(0);
    (list, at)
}

/// Plays `entries[start]` with the entries of the same type around it
/// (F011): the queue is `entries` of that kind, in their order, at most
/// [`MAX_QUEUE`] around the start, sent to the daemon as one `Load`. The
/// library passes the folder's entries ([`folder_queue`]), an album its
/// tracks. False (and a toast) when the daemon is away or refuses.
pub fn play_from(cx: &mut Cx, entries: &[usize], start: usize) -> bool {
    let (kind, items, at) = {
        let index = cx.library.index();
        let Some(first) = entries.get(start).and_then(|&i| index.entries.get(i)) else {
            return false;
        };
        let kind = first.kind;
        if kind == MediaKind::Playlist {
            let path = first.path.clone();
            drop(index);
            return play_playlist(cx, &path);
        }
        let same: Vec<usize> = entries
            .iter()
            .copied()
            .filter(|&i| index.entries.get(i).is_some_and(|e| e.kind == kind))
            .collect();
        let at = same.iter().position(|&i| i == entries[start]).unwrap_or(0);
        let from = at
            .saturating_sub(MAX_QUEUE / 2)
            .min(same.len().saturating_sub(MAX_QUEUE));
        let items: Vec<Item> = same[from..same.len().min(from + MAX_QUEUE)]
            .iter()
            .map(|&i| {
                let e = &index.entries[i];
                Item {
                    path: e.path.to_string_lossy().into_owned(),
                    title: Some(e.title.clone()),
                    artist: e.artist.clone(),
                    album: e.album.clone(),
                    headers: Vec::new(),
                    variants: Vec::new(),
                }
            })
            .collect();
        (kind, items, at - from)
    };
    let kind = if kind == MediaKind::Video {
        Kind::Video
    } else {
        Kind::Music
    };
    load(cx, kind, items, at)
}

/// One `Load`; false and a toast when it did not reach the daemon.
pub fn load(cx: &mut Cx, kind: Kind, items: Vec<Item>, start: usize) -> bool {
    if items.is_empty() {
        return false;
    }
    // F077: a video watched before goes on where it stopped (the daemon's
    // history), and a toast says from where.
    let at = match (kind, items.get(start)) {
        (Kind::Video, Some(item)) => {
            archr_playerd::resume::ResumeStore::load(&cx.at(library::RESUME_PATH))
                .video_at(&item.path)
        }
        _ => None,
    };
    let sent = cx.daemon.send(Command::Load {
        kind,
        items,
        start,
        at,
        lang: Some(cx.i18n.language().to_owned()),
        max_height: matches!(kind, Kind::Video | Kind::Stream)
            .then(|| crate::quality::cap(cx))
            .flatten(),
        live: false,
    });
    match sent {
        Ok(()) => {
            if let Some(at) = at {
                let time = ui::duration(at.max(0.) as u32);
                cx.say(cx.i18n.format("player.video.resume", &[("time", &time)]));
            }
            true
        }
        Err(error) => {
            log::warn!("Archer Player: load: {error}");
            let key = if cx.daemon.connected() {
                "player.toast.play_failed"
            } else {
                "player.daemon.away"
            };
            cx.say(cx.t(key));
            false
        }
    }
}

/// A command for the daemon (START: pause); a toast when it is away.
pub fn command(cx: &mut Cx, cmd: Command) {
    if cx.daemon.send(cmd).is_err() && !cx.daemon.connected() {
        cx.say(cx.t("player.daemon.away"));
    }
}

/// F044: a local `.m3u`/`.m3u8` as a music queue: its lines that name an
/// audio file on this device (relative to the list or absolute) that
/// exists ([`crate::playlists::load`]); URLs, video and missing files are
/// left out.
pub fn playlist_items(list: &Path) -> Vec<Item> {
    let mut items = crate::playlists::load(list).unwrap_or_default();
    items.retain(|i| !crate::playlists::missing(i));
    items
}

/// Loads a playlist file; a toast when it holds nothing playable.
pub fn play_playlist(cx: &mut Cx, list: &Path) -> bool {
    let items = playlist_items(list);
    if items.is_empty() {
        cx.say(cx.t("player.toast.playlist_empty"));
        return false;
    }
    load(cx, Kind::Music, items, 0)
}
