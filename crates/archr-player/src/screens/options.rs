//! S10b, S10c and S10f, the options of the video, of the music and of the
//! weather (KPlayer's "Opções", section 2.12 of `paridade.md`): the eight
//! sections at the left (owner's decision 6 took Atualização out), the
//! section's rows at the right, exactly as the mock-ups list them. A
//! changes a row, Left/Right adjust it, B, Y and SELECT close
//! (`controls.js`, `options`). A changed value goes to the daemon and to
//! the settings file at once; nothing is written while only moving.
//!
//! "Protetor de tela" (S10c, S10e) opens S10h in the section's place,
//! as "Configurações gerais" of every section opens Geral (S10a). "Salvar fila como playlist" opens the name keyboard and saves
//! the queue under the name typed; "Carregar playlist salva" opens S21.
//!
//! S10a (Geral): brightness and the sleep timer as elsewhere, Adaptação de
//! tela (F153, applied by the app loop at once), the home's layout (F154),
//! the mini-player switch (F006: S03e or S03f asks first, archr-osd reads
//! it, nothing restarts), Sons das teclas (F156), Idioma and Tema (the
//! system's: a toast says where they change), Clima e localização (S10f),
//! phase-6 rows that toast "Em breve", and Sair (closes the app; music and
//! radio go on: the daemon owns them).
//!
//! S10f (F114, F116): "Usar localização do meu IP" looks the place up on a
//! worker ([`Jobs`]) and says the city in a toast; "Abrir o Clima" and
//! "Pesquisar cidade" open the weather app (S15c, S15b).
//!
//! S10h (Protetor de tela, F065, F062-F064, F066): when it starts, the
//! style (Automático or one of the eleven), the clock and lyrics
//! overlays, all saved in `preferences.json`, and "Iniciar agora" (S17).
//!
//! S10i (Sobre), reached from S10a's "Sobre o Archer Player" (before Sair,
//! where KPlayer's root had "Verificar atualizações": the player is
//! updated with the system): the version, KPlayer's author, the licence,
//! and "Créditos e licenças" (S10j, [`crate::screens::text_page`]).
// `archr-levels` prints and sets the backlight level (the launcher's
// Settings use it); `archr-osd` shows the pill.
use crate::app::{Cx, Frame, LEVELS};
use crate::chrome::{self, line_h, style, title_style, white};
use crate::keys::Service;
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::Jobs;
use crate::screens::iptv::IptvRequest;
use crate::screens::notices::Notice;
use crate::screens::pickers::{eq_name, sleep_label};
use crate::screens::screensaver as saver;
use crate::screens::ui::{self, Icon, Row, Scroll, Trail};
use crate::screens::Open;
use crate::settings::{next_aspect, next_repeat, step_speed, BRIGHTNESS_MIN, BRIGHTNESS_STEP};
use crate::weather::{locate_by_ip, Location};
use archr_player_proto::{Aspect, Command, Item, Kind, Repeat, Track};
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Align, Face, Glyph, Keyboard, Rgba};
use sdl2::rect::Rect;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    General,
    Video,
    Music,
    Iptv,
    Radio,
    Weather,
    /// S10h: the screensaver.
    Screensaver,
    /// S10i: the version, KPlayer, the licence, the credits (S10j).
    About,
    /// S10k: Spotify, after Rádio, once Spotify is set up.
    Spotify,
    /// S10l: Contas e chaves (the optional service keys), from Geral;
    /// its sidebar entry shows only here, after Clima.
    Accounts,
    /// S10n: Notícias, one switch per source of the language (plan 5);
    /// reached from the news list's SELECT, its sidebar entry shows only
    /// here, after Clima.
    News,
}

/// One option (KPlayer's OPT ids in `paridade.md` 2.12).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Opt {
    Shuffle,
    Eq,
    Favorite,
    MyFavorites,
    SaveQueue,
    LoadPlaylist,
    Pocket,
    Brightness,
    Repeat,
    Resume,
    Speed,
    Screensaver,
    Sleep,
    General,
    Aspect,
    /// S10b: Qualidade padrão (Automática, Até 720p, Até 480p).
    Quality,
    AudioTrack,
    Subtitles,
    Lock,
    WeatherOpen,
    WeatherIp,
    WeatherSearch,
    WeatherStatusBar,
    WeatherClear,
    RadioFavorite,
    RadioCategory,
    RadioRefresh,
    IptvSearch,
    IptvClearSearch,
    IptvSource,
    IptvRefresh,
    IptvAddList,
    /// The +18 section (Liberada / Bloqueada: A locks it or starts the
    /// gate) and its PIN (a toggle: on defines one, off asks it first).
    AdultSection,
    AdultPin,
    Terms,
    /// S10a's own rows.
    SleepAction,
    Display,
    HomeLayout,
    MiniPlayer,
    KeySounds,
    Language,
    Theme,
    WeatherSettings,
    /// S10a's way to Contas e chaves (S10l).
    Accounts,
    WifiTransfer,
    Diagnostics,
    Backup,
    Commands,
    /// S10a's way to Sobre (S10i), where KPlayer's root had
    /// "Verificar atualizações" (owner's decision 6 took that out).
    About,
    Quit,
    /// S10i's rows: values that change nothing, and the credits (S10j).
    AboutVersion,
    AboutKplayer,
    AboutLicence,
    Credits,
    /// S10h's rows.
    SaverAfter,
    SaverStyle,
    SaverClock,
    SaverLyrics,
    SaverStart,
    /// S10k's rows (`spotify.js`, s10k-opcoes-spotify).
    SpotifyName,
    /// "Continuar tocando nos jogos" (owner's decision: off by default).
    SpotifyKeep,
    SpotifyLibrary,
    SpotifyRenew,
    SpotifyVersion,
    SpotifyForget,
    /// S10l's rows (`online.js`, s10l-opcoes-contas): the optional keys.
    KeyNews,
    KeyScores,
    /// S10n's rows: the `n`th source of [`crate::news::source_names`].
    NewsSource(u8),
}

/// `media.js`, s10a-opcoes-geral, and the way to Sobre before Sair.
pub const GENERAL_ROWS: [Opt; 18] = [
    Opt::Brightness,
    Opt::Sleep,
    Opt::SleepAction,
    Opt::Display,
    Opt::HomeLayout,
    Opt::MiniPlayer,
    Opt::KeySounds,
    Opt::Language,
    Opt::Theme,
    Opt::WeatherSettings,
    Opt::Accounts,
    Opt::WifiTransfer,
    Opt::Diagnostics,
    Opt::Backup,
    Opt::Commands,
    Opt::Terms,
    Opt::About,
    Opt::Quit,
];

/// `media.js`, s10i-opcoes-sobre.
pub const ABOUT_ROWS: [Opt; 4] = [
    Opt::AboutVersion,
    Opt::AboutKplayer,
    Opt::AboutLicence,
    Opt::Credits,
];

/// What Sobre says: the player's version (the crate's, the workspace's),
/// KPlayer's author and the licence both share (`data/CREDITS` has it in
/// full: GPL-2.0-or-later).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const KPLAYER_AUTHOR: &str = "kaiaum01";
pub const LICENCE: &str = "GPL-2.0";

/// `media.js`, s10h-opcoes-protetor.
pub const SAVER_ROWS: [Opt; 5] = [
    Opt::SaverAfter,
    Opt::SaverStyle,
    Opt::SaverClock,
    Opt::SaverLyrics,
    Opt::SaverStart,
];

/// `media.js`, s10c-opcoes-musica.
pub const MUSIC_ROWS: [Opt; 14] = [
    Opt::Shuffle,
    Opt::Eq,
    Opt::Favorite,
    Opt::MyFavorites,
    Opt::SaveQueue,
    Opt::LoadPlaylist,
    Opt::Pocket,
    Opt::Brightness,
    Opt::Repeat,
    Opt::Resume,
    Opt::Speed,
    Opt::Screensaver,
    Opt::Sleep,
    Opt::General,
];

/// `media.js`, s10b-opcoes-video-qualidade (Qualidade padrão after the
/// picture's format, owner 2026-12-11).
pub const VIDEO_ROWS: [Opt; 11] = [
    Opt::Speed,
    Opt::Aspect,
    Opt::Quality,
    Opt::AudioTrack,
    Opt::Subtitles,
    Opt::Brightness,
    Opt::Lock,
    Opt::Repeat,
    Opt::Resume,
    Opt::Sleep,
    Opt::General,
];

/// `media.js`, s10d-opcoes-iptv.
pub const IPTV_ROWS: [Opt; 9] = [
    Opt::IptvSearch,
    Opt::IptvClearSearch,
    Opt::IptvSource,
    Opt::IptvRefresh,
    Opt::IptvAddList,
    Opt::AdultSection,
    Opt::AdultPin,
    Opt::Terms,
    Opt::General,
];

/// `media.js`, s10e-opcoes-radio.
pub const RADIO_ROWS: [Opt; 9] = [
    Opt::RadioFavorite,
    Opt::RadioCategory,
    Opt::RadioRefresh,
    Opt::Pocket,
    Opt::Brightness,
    Opt::Screensaver,
    Opt::Sleep,
    Opt::Terms,
    Opt::General,
];

/// `media.js`, s10f-opcoes-clima.
pub const WEATHER_ROWS: [Opt; 5] = [
    Opt::WeatherOpen,
    Opt::WeatherIp,
    Opt::WeatherSearch,
    Opt::WeatherStatusBar,
    Opt::WeatherClear,
];

/// `spotify.js`, s10k-opcoes-spotify.
pub const SPOTIFY_ROWS: [Opt; 6] = [
    Opt::SpotifyName,
    Opt::SpotifyKeep,
    Opt::SpotifyLibrary,
    Opt::SpotifyRenew,
    Opt::SpotifyVersion,
    Opt::SpotifyForget,
];

/// `online.js`, s10l-opcoes-contas.
pub const ACCOUNT_ROWS: [Opt; 2] = [Opt::KeyNews, Opt::KeyScores];

/// S10n's rows: at most the four sources of pt_BR (g1, ge, Agência Brasil,
/// NewsData); the others have DW and NewsData.
pub const NEWS_ROWS: [Opt; 4] = [
    Opt::NewsSource(0),
    Opt::NewsSource(1),
    Opt::NewsSource(2),
    Opt::NewsSource(3),
];

/// How often the screen looks for the IP lookup's answer.
const POLL_EVERY: Duration = Duration::from_millis(100);

/// The sidebar (`OPT_SECTIONS`): label key, icon, tile colour.
/// S10k's name in the sidebar (the brand's, in every language).
const SPOTIFY_KEY: &str = "player.tab.spotify";
/// S10l's name in the sidebar.
const ACCOUNTS_KEY: &str = "player.options.accounts";
/// S10n's name in the sidebar.
const NEWS_KEY: &str = "player.nws.title";

pub const SECTIONS: [(&str, Icon, u32); 8] = [
    ("player.options.general", Icon::Glyph(Glyph::Gear), 0x8E8E93),
    (
        "player.options.video",
        Icon::Svg(crate::screens::icons::FILM),
        0x0A84FF,
    ),
    (
        "player.options.music",
        Icon::Svg(crate::screens::icons::MUSIC),
        0xFF375F,
    ),
    (
        "player.options.iptv",
        Icon::Svg(crate::screens::icons::TV),
        0x30B0C7,
    ),
    (
        "player.options.radio",
        Icon::Svg(crate::screens::icons::RADIO),
        0xFF9F0A,
    ),
    (
        "player.options.weather",
        Icon::Svg(crate::screens::icons::CLOUD_SUN),
        0x5E5CE6,
    ),
    (
        "player.options.screensaver",
        Icon::Svg(crate::screens::icons::MONITOR_PLAY),
        0xBF5AF2,
    ),
    ("player.options.about", Icon::Glyph(Glyph::Info), 0x636366),
];

const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.change"),
    (Hint::LR, "player.hint.adjust"),
    (Hint::L1R1, "player.hint.section"),
    (Hint::B, "player.hint.back"),
];
/// S10f's and S10i's footer: no row there has steps (`media.js`, hints A
/// and B).
const WEATHER_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.change"),
    (Hint::L1R1, "player.hint.section"),
    (Hint::B, "player.hint.back"),
];
/// The name keyboard (`controls.js`, `kbfm`).
const NAME_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::B, "player.hint.back"),
];

/// The daemon's resume file (`archr-playerd`, `$HOME/.config/...`).
const RESUME_PATH: &str = "/storage/.config/arch-player/resume.json";
fn rgb(c: u32) -> Rgba {
    Rgba {
        r: (c >> 16) as u8,
        g: (c >> 8) as u8,
        b: c as u8,
        a: 0xFF,
    }
}

/// What sits at the right of a row.
enum Right {
    Value(String),
    Toggle(bool),
    Stepper(String),
    Go(Option<String>),
    /// `danger`: the title in red, nothing at the right (Sair).
    Danger,
}

pub struct Options {
    section: Section,
    scroll: Scroll,
    /// The name keyboard of "Salvar fila como playlist".
    naming: Option<Keyboard>,
    /// The last name typed and confirmed (the queue was saved under it).
    named: Option<String>,
    /// "Substituir a playlist?": the name confirmed on the keyboard, which
    /// a saved list already has, and whether "Substituir" (true) or
    /// "Cancelar" has the focus. The keyboard stays open under it.
    replace: Option<(String, bool)>,
    /// "Apagar tela": the screen is black until a button (the level to
    /// set back is kept by `cx.tools`, which sets it back however the app
    /// ends, and by the daemon, armed for a death that runs nothing).
    pocket: bool,
    /// The backlight level as `archr-levels` printed it (0 until known).
    level: Arc<AtomicU8>,
    level_drawn: u8,
    asked_level: bool,
    /// S10k's "Esquecer chave e desligar?": open, and whether Esquecer
    /// (true) or Cancelar has the focus.
    forget: Option<bool>,
    /// S10k's "Desconectar a biblioteca?" (as `forget`).
    unlink: Option<bool>,
    /// S10l's "Chave do <serviço>" on a configured row: the service, and
    /// whether Apagar (true) or Trocar has the focus.
    key_ask: Option<(Service, bool)>,
    /// S10n's rows: how many sources the language has.
    news_n: usize,
    /// "Usar localização do meu IP"'s worker (made on first use).
    locating: Option<Jobs<Result<Location, String>>>,
    /// Its answer has not come yet.
    looking: bool,
    dirty: bool,
}

/// `target` (the radio or IPTV) in Options' place, behind its notice when
/// that text was never accepted: B there goes back to what Options was
/// opened from.
fn in_place(cx: &mut Cx, notice: Notice, target: ScreenId) -> Nav {
    match crate::screens::notices::gate(cx, notice, target) {
        Nav::Push(id) => Nav::Replace(id),
        other => other,
    }
}

/// S10b (`Section::Video`) or S10c (`Section::Music`).
pub fn options_screen(section: Section) -> Box<dyn Screen> {
    Box::new(Options::new(section))
}

impl Options {
    pub fn new(section: Section) -> Self {
        Options {
            section,
            scroll: Scroll::default(),
            naming: None,
            named: None,
            replace: None,
            pocket: false,
            level: Arc::new(AtomicU8::new(0)),
            level_drawn: 0,
            asked_level: false,
            forget: None,
            unlink: None,
            key_ask: None,
            news_n: NEWS_ROWS.len(),
            locating: None,
            looking: false,
            dirty: true,
        }
    }

    /// The screen, asking the system for the backlight level it shows.
    pub fn open(cx: &mut Cx, section: Section) -> Box<dyn Screen> {
        Box::new(Self::asking(cx, section))
    }

    /// [`Options::open`]'s screen itself.
    pub fn asking(cx: &mut Cx, section: Section) -> Self {
        let mut s = Self::new(section);
        s.ask_level(cx);
        s
    }

    /// S10n for the language of `cx`: a row per source it reads, NewsData
    /// last.
    pub fn for_news(cx: &Cx) -> Self {
        let mut s = Self::new(Section::News);
        s.news_n = crate::news::source_names(cx.i18n.language())
            .len()
            .min(NEWS_ROWS.len());
        s
    }

    /// S10c with "Salvar fila como playlist" focused and its name
    /// keyboard open, `text` typed (S21c's capture).
    pub fn naming_open(cx: &mut Cx, text: &str) -> Box<dyn Screen> {
        let mut s = Self::new(Section::Music);
        s.ask_level(cx);
        s.scroll.focus = MUSIC_ROWS
            .iter()
            .position(|o| *o == Opt::SaveQueue)
            .unwrap_or(0);
        s.naming = Some(Keyboard::new(Mode::Text, text.to_owned()));
        Box::new(s)
    }

    pub fn rows(&self) -> &'static [Opt] {
        match self.section {
            Section::General => &GENERAL_ROWS,
            Section::Video => &VIDEO_ROWS,
            Section::Music => &MUSIC_ROWS,
            Section::Iptv => &IPTV_ROWS,
            Section::Radio => &RADIO_ROWS,
            Section::Weather => &WEATHER_ROWS,
            Section::About => &ABOUT_ROWS,
            Section::Screensaver => &SAVER_ROWS,
            Section::Spotify => &SPOTIFY_ROWS,
            Section::Accounts => &ACCOUNT_ROWS,
            Section::News => &NEWS_ROWS[..self.news_n.clamp(1, NEWS_ROWS.len())],
        }
    }

    /// The sidebar: [`SECTIONS`], and Spotify after Rádio once Spotify is
    /// set up (its icon drawn without a tile: Spotify's colour rule).
    pub fn sections(cx: &Cx) -> Vec<(&'static str, Icon, Option<u32>)> {
        let mut all: Vec<_> = SECTIONS
            .iter()
            .map(|(k, i, c)| (*k, *i, Some(*c)))
            .collect();
        if crate::spotify::configured(&cx.at(crate::spotify::ROOT_PATH)) {
            all.insert(
                5,
                (
                    SPOTIFY_KEY,
                    Icon::Svg(crate::screens::icons::SPOTIFY_ICON),
                    None,
                ),
            );
        }
        all
    }

    /// The sidebar of this screen: [`Options::sections`], and Contas e
    /// chaves after Clima on its own screen (S10l only: the other nine
    /// mock-ups keep their eight sections).
    fn sidebar(&self, cx: &Cx) -> Vec<(&'static str, Icon, Option<u32>)> {
        let mut all = Self::sections(cx);
        let own = match self.section {
            Section::Accounts => Some((
                ACCOUNTS_KEY,
                Icon::Svg(crate::screens::icons::KEY_ROUND),
                Some(0xFF9F0A),
            )),
            Section::News => Some((
                NEWS_KEY,
                Icon::Svg(crate::screens::icons::NEWSPAPER),
                Some(0x30D158),
            )),
            _ => None,
        };
        if let Some(own) = own {
            let at = all
                .iter()
                .position(|(k, ..)| *k == SECTIONS[5].0)
                .map_or(all.len(), |i| i + 1);
            all.insert(at, own);
        }
        all
    }

    /// S10l's open question, if any (tests).
    pub fn key_ask(&self) -> Option<(Service, bool)> {
        self.key_ask
    }

    fn section_key(&self) -> &'static str {
        match self.section {
            Section::General => SECTIONS[0].0,
            Section::Video => SECTIONS[1].0,
            Section::Music => SECTIONS[2].0,
            Section::Iptv => SECTIONS[3].0,
            Section::Radio => SECTIONS[4].0,
            Section::Weather => SECTIONS[5].0,
            Section::Screensaver => SECTIONS[6].0,
            Section::About => SECTIONS[7].0,
            Section::Spotify => SPOTIFY_KEY,
            Section::Accounts => ACCOUNTS_KEY,
            Section::News => NEWS_KEY,
        }
    }

    /// Spotify's snapshot (S10k's values).
    fn spotify_info(cx: &Cx) -> Option<&archr_player_proto::SpotifyInfo> {
        cx.now_playing.as_ref()?.spotify.as_ref()
    }

    /// Esquecer chave e desligar: Soloist off, its build and key gone;
    /// back to the Spotify screen, which turns into S30a.
    fn forget_spotify(&mut self, cx: &mut Cx) -> Nav {
        crate::screens::command(cx, Command::SpotifyEnable { on: false });
        let root = cx.at(crate::spotify::ROOT_PATH);
        if let Err(e) = archr_playerd::spotify::install::forget(&root) {
            log::warn!("Archer Player: forget Spotify: {e}");
            cx.say(cx.t("player.spotify.forget_failed"));
            return Nav::Stay;
        }
        cx.spotify.web.reload();
        cx.say(cx.t("player.spotify.forgotten"));
        Nav::Pop
    }

    /// Apagar: the key gone from memory and from `keys.json`; the default
    /// source is used again.
    fn erase_key(&mut self, cx: &mut Cx, service: Service) {
        cx.keys.set(service, None);
        match cx.keys.save(&cx.at(crate::keys::KEYS_PATH)) {
            Ok(()) => cx.say(cx.t("player.keys.deleted")),
            Err(e) => {
                log::warn!("Archer Player: keys.json: {}", e.kind());
                cx.say(cx.t("player.keys.save_failed"));
            }
        }
    }

    /// Desconectar: the library's login gone; Spotify stays set up.
    fn unlink_library(&mut self, cx: &mut Cx) -> Nav {
        let root = cx.at(crate::spotify::ROOT_PATH);
        if let Err(e) = crate::spotify::webapi::forget(&root) {
            log::warn!("Archer Player: unlink the Spotify library: {}", e.kind());
            cx.say(cx.t("player.spotify.forget_failed"));
            return Nav::Stay;
        }
        cx.spotify.web.reload();
        cx.say(cx.t("player.spotify.unlinked"));
        Nav::Stay
    }

    /// The focused row's index (tests).
    pub fn scroll_focus(&self) -> usize {
        self.scroll.focus
    }

    /// The section a sidebar key names.
    fn section_of(key: &str) -> Option<Section> {
        Some(match key {
            k if k == SECTIONS[0].0 => Section::General,
            k if k == SECTIONS[1].0 => Section::Video,
            k if k == SECTIONS[2].0 => Section::Music,
            k if k == SECTIONS[3].0 => Section::Iptv,
            k if k == SECTIONS[4].0 => Section::Radio,
            k if k == SECTIONS[5].0 => Section::Weather,
            k if k == SECTIONS[6].0 => Section::Screensaver,
            k if k == SECTIONS[7].0 => Section::About,
            k if k == SPOTIFY_KEY => Section::Spotify,
            k if k == ACCOUNTS_KEY => Section::Accounts,
            k if k == NEWS_KEY => Section::News,
            _ => return None,
        })
    }

    /// L1/R1: the previous or next section of the sidebar (wrapping), its
    /// first row focused. The owner could not reach the sidebar's
    /// sections on the console (2026-12-16).
    fn step_section(&mut self, cx: &mut Cx, step: isize) {
        let all = self.sidebar(cx);
        if all.is_empty() {
            return;
        }
        let n = all.len() as isize;
        let at = (self.section_index(cx) as isize + step).rem_euclid(n) as usize;
        if let Some(section) = Self::section_of(all[at].0) {
            self.section = section;
            self.scroll = Scroll::default();
            self.forget = None;
            self.unlink = None;
            self.key_ask = None;
            if section == Section::News {
                self.news_n = crate::news::source_names(cx.i18n.language())
                    .len()
                    .min(NEWS_ROWS.len());
            }
            self.dirty = true;
        }
    }

    /// The section's place in [`Options::sections`].
    fn section_index(&self, cx: &Cx) -> usize {
        let key = self.section_key();
        self.sidebar(cx)
            .iter()
            .position(|(k, ..)| *k == key)
            .unwrap_or(0)
    }

    /// F114: the place from the console's IP, looked up on a worker.
    fn locate(&mut self, cx: &mut Cx) {
        if self.looking {
            return;
        }
        let jobs = self.locating.get_or_insert_with(Jobs::new);
        let net = Arc::clone(&cx.net);
        let cancel = jobs.token();
        if jobs.spawn(0, move || locate_by_ip(&net, &cancel)) {
            self.looking = true;
            cx.say(cx.t("player.weather.locating"));
        }
    }

    pub fn focused(&self) -> Opt {
        self.rows()[self.scroll.focus.min(self.rows().len() - 1)]
    }

    /// The name keyboard, while open.
    pub fn naming(&self) -> Option<&Keyboard> {
        self.naming.as_ref()
    }

    /// Whether the overwrite question is open over the name keyboard.
    pub fn replacing(&self) -> bool {
        self.replace.is_some()
    }

    /// The playlist name last confirmed on the keyboard.
    pub fn named(&self) -> Option<&str> {
        self.named.as_deref()
    }

    /// The value a row shows at its right (empty for toggles and rows
    /// that open something).
    pub fn value_of(&self, cx: &Cx, opt: Opt) -> String {
        match self.right(cx, opt, false) {
            Right::Value(v) | Right::Stepper(v) | Right::Go(Some(v)) => v,
            Right::Toggle(_) | Right::Go(None) | Right::Danger => String::new(),
        }
    }

    /// Whether a toggle row is on (None for other rows).
    pub fn toggle_of(&self, cx: &Cx, opt: Opt) -> Option<bool> {
        match self.right(cx, opt, false) {
            Right::Toggle(on) => Some(on),
            _ => None,
        }
    }

    /// Whether the screen is off ("Apagar tela").
    pub fn pocket(&self) -> bool {
        self.pocket
    }

    fn ask_level(&mut self, cx: &mut Cx) {
        if !self.asked_level {
            self.asked_level = true;
            // What the backlight is at now, on the system's scale, until
            // archr-levels answers (settings.json's copy can be stale).
            if let Some(v) = archr_ui::sysinfo::backlight_level(&cx.at("/")) {
                self.level.store(v, Ordering::Release);
            }
            cx.tools
                .read_then(&[LEVELS, "brightness"], &self.level, &[]);
        }
    }

    /// The backlight level shown: the system's (archr-levels' answer, the
    /// backlight read at open before it), or the last one set here.
    fn brightness(&self, cx: &Cx) -> u8 {
        match self.level.load(Ordering::Acquire) {
            0 => cx.settings.brightness,
            v => v,
        }
    }

    fn set_brightness(&mut self, cx: &mut Cx, v: u8) {
        let text = v.to_string();
        cx.tools.run(&[
            &[LEVELS, "brightness", &text],
            &["archr-osd", "send", "brightness", &text],
        ]);
        self.level.store(v, Ordering::Release);
        if cx.settings.brightness != v {
            cx.settings.brightness = v;
            cx.save_settings();
        }
    }

    /// F079: the screen goes black and the backlight to its lowest; any
    /// button brings both back. Music plays on.
    ///
    /// The daemon is armed with the level shown (the one read lands on
    /// the tools thread later): if the app dies without running anything
    /// (SIGKILL, abort), its socket closes and the daemon sets it back.
    fn pocket_on(&mut self, cx: &mut Cx) {
        cx.tools.pocket_on(self.brightness(cx));
        self.pocket = true;
        let level = cx.tools.pocket_level();
        if let Err(e) = cx.daemon.send(Command::Pocket { level }) {
            log::warn!("Archer Player: pocket not armed in the daemon: {e}");
        }
    }

    fn pocket_off(&mut self, cx: &mut Cx) {
        if std::mem::take(&mut self.pocket) {
            cx.tools.pocket_off();
            if let Err(e) = cx.daemon.send(Command::Pocket { level: None }) {
                log::debug!("Archer Player: pocket: {e}");
            }
        }
    }

    /// F048: plays the last media again where it stopped.
    fn resume(&mut self, cx: &mut Cx) -> Nav {
        let store = archr_playerd::resume::ResumeStore::load(&cx.at(RESUME_PATH));
        let Some((item, kind, pos)) = store.last().map(|(i, k, p)| (i.clone(), k, p)) else {
            cx.say(cx.t("player.toast.nothing_to_resume"));
            return Nav::Stay;
        };
        // The last station: played again on the radio screen (behind its
        // notice, when that text was never accepted).
        if kind == Kind::Radio {
            if crate::radio::stream_url(&item.path).is_none() {
                cx.say(cx.t("player.toast.nothing_to_resume"));
                return Nav::Stay;
            }
            let notice = crate::screens::notices::Notice::Radio;
            if !notice.accepted(&cx.prefs) {
                return crate::screens::notices::gate(cx, notice, ScreenId::S11a);
            }
            let station = crate::radio::Station {
                uuid: None,
                name: item.title.clone().unwrap_or_else(|| item.path.clone()),
                url: item.path.clone(),
                tags: String::new(),
                country: String::new(),
                codec: String::new(),
                bitrate: 0,
                favicon: None,
            };
            crate::screens::radio::play_station(cx, &[station], 0);
            return crate::screens::open(ScreenId::S11a);
        }
        if !Path::new(&item.path).is_file() {
            cx.say(cx.t("player.toast.nothing_to_resume"));
            return Nav::Stay;
        }
        let sent = cx.daemon.send(Command::Load {
            kind,
            items: vec![item],
            start: 0,
            at: Some(pos),
            lang: Some(cx.i18n.language().to_owned()),
            max_height: matches!(kind, Kind::Video | Kind::Stream)
                .then(|| crate::quality::cap(cx))
                .flatten(),
            live: false,
        });
        match sent {
            Ok(()) => crate::screens::open(if kind == Kind::Video {
                ScreenId::S09a
            } else {
                ScreenId::S08a
            }),
            Err(e) => {
                log::warn!("Archer Player: resume: {e}");
                cx.say(cx.t("player.toast.play_failed"));
                Nav::Stay
            }
        }
    }

    /// Whether a saved list (or anything else) already has the file
    /// `name` would be saved as.
    fn taken(&self, cx: &Cx, name: &str) -> bool {
        crate::playlists::file_name(name).is_some_and(|file| {
            cx.at(crate::playlists::DIR)
                .join(file)
                .symlink_metadata()
                .is_ok()
        })
    }

    /// F043: the daemon's queue as `<name>.m3u` in the playlists folder
    /// (S21 lists it); a toast says how it went.
    fn save_queue(&mut self, cx: &mut Cx, name: &str) {
        let items = cx.daemon.queue().to_vec();
        if items.is_empty() {
            cx.say(cx.t("player.music.queue_empty"));
            return;
        }
        let dir = cx.at(crate::playlists::DIR);
        match crate::playlists::save_in(&dir, name, &items) {
            Ok(file) => {
                let shown = file
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                cx.say(
                    cx.i18n
                        .format("player.toast.playlist_saved", &[("name", &shown)]),
                );
            }
            Err(e) => {
                log::warn!("Archer Player: save playlist {name:?}: {e}");
                cx.say(cx.t("player.toast.playlist_save_failed"));
            }
        }
    }

    /// F086: the station that plays in or out of the favourites.
    fn favorite_station(&mut self, cx: &mut Cx) {
        let item = cx
            .now_playing
            .as_ref()
            .filter(|s| s.kind == Some(Kind::Radio))
            .and_then(|s| s.item.clone());
        let Some(item) = item else {
            cx.say(cx.t("player.radio.nothing"));
            return;
        };
        let station = crate::radio::Station {
            uuid: None,
            name: item.title.clone().unwrap_or_else(|| item.path.clone()),
            url: item.path.clone(),
            tags: String::new(),
            country: String::new(),
            codec: String::new(),
            bitrate: 0,
            favicon: None,
        };
        let key = match cx.radio_favorites.toggle(&station) {
            crate::radio::favorites::Toggle::Added => "player.toast.favorite_added",
            crate::radio::favorites::Toggle::Removed => "player.toast.favorite_removed",
            crate::radio::favorites::Toggle::Full => "player.toast.favorites_full",
        };
        crate::screens::radio::save_favorites(cx);
        cx.say(cx.t(key));
    }

    /// F037: marks or unmarks what plays.
    fn favorite(&mut self, cx: &mut Cx) {
        let Some(item): Option<Item> = cx.now_playing.as_ref().and_then(|s| s.item.clone()) else {
            cx.say(cx.t("player.music.nothing"));
            return;
        };
        let path = Path::new(&item.path);
        let was = cx.favorites.contains(path);
        let now = cx.favorites.toggle(path);
        let key = if now {
            "player.toast.favorite_added"
        } else if was {
            "player.toast.favorite_removed"
        } else {
            "player.toast.favorites_full"
        };
        if now != was {
            let file = cx.at(crate::library::favorites::FAVORITES_PATH);
            if let Err(e) = cx.favorites.save(&file) {
                log::warn!("Archer Player: {}: {e}", file.display());
            }
        }
        cx.say(cx.t(key));
    }

    /// A (`up` true), Right (true) or Left (false) on `opt`.
    fn change(&mut self, cx: &mut Cx, opt: Opt, b: Button) -> Nav {
        let up = b != Button::Left;
        let lr = matches!(b, Button::Left | Button::Right);
        match opt {
            Opt::Shuffle => {
                cx.settings.shuffle = !cx.settings.shuffle;
                let on = cx.settings.shuffle;
                crate::screens::command(cx, Command::SetShuffle { on });
                cx.save_settings();
            }
            Opt::Lock => cx.settings.locked = !cx.settings.locked,
            Opt::Speed => {
                cx.settings.speed = step_speed(cx.settings.speed, up);
                let speed = cx.settings.speed;
                crate::screens::command(cx, Command::SetSpeed { speed });
                cx.save_settings();
            }
            Opt::Repeat => {
                cx.settings.repeat = next_repeat(cx.settings.repeat, up);
                let mode = cx.settings.repeat;
                crate::screens::command(cx, Command::SetRepeat { mode });
                cx.save_settings();
            }
            Opt::Aspect => {
                cx.settings.aspect = next_aspect(cx.settings.aspect, up);
                let aspect = cx.settings.aspect;
                crate::screens::command(cx, Command::SetAspect { aspect });
                cx.save_settings();
            }
            Opt::Quality => {
                // The next video's or channel's (the Load's cap); what
                // plays keeps its size until Qualidade on the dock.
                cx.prefs.quality = Some(crate::quality::effective(cx).step(up));
                cx.save_prefs();
            }
            Opt::Brightness => {
                let now = self.brightness(cx);
                let v = if lr {
                    let step = i16::from(BRIGHTNESS_STEP) * if up { 1 } else { -1 };
                    (i16::from(now) + step).clamp(i16::from(BRIGHTNESS_MIN), 100) as u8
                } else if now >= 100 {
                    BRIGHTNESS_MIN
                } else {
                    (now / BRIGHTNESS_STEP + 1) * BRIGHTNESS_STEP
                };
                if v != now {
                    self.set_brightness(cx, v);
                }
            }
            Opt::AudioTrack => crate::screens::command(
                cx,
                Command::CycleTrack {
                    track: Track::Audio,
                },
            ),
            Opt::Subtitles => {
                crate::screens::command(cx, Command::CycleTrack { track: Track::Sub })
            }
            Opt::WeatherStatusBar => {
                cx.weather.in_status_bar = !cx.weather.in_status_bar;
                cx.save_weather();
            }
            // The seven tabs of Rádio Online (A steps forward).
            Opt::RadioCategory => {
                let all = crate::radio::RadioTab::ALL;
                let at = all.iter().position(|t| *t == cx.radio_tab).unwrap_or(0) as i32;
                let step = if up { 1 } else { -1 };
                cx.radio_tab = all[(at + step).rem_euclid(all.len() as i32) as usize];
            }
            // IPTV's five sources (A steps forward).
            Opt::IptvSource => {
                let all = crate::screens::iptv::IptvTab::ALL;
                let at = all.iter().position(|t| *t == cx.iptv_tab).unwrap_or(0) as i32;
                let step = if up { 1 } else { -1 };
                cx.iptv_tab = all[(at + step).rem_euclid(all.len() as i32) as usize];
            }
            // S10a: what the sleep timer does when it ends. A timer that
            // runs is set again with the minutes it has left.
            Opt::SleepAction => {
                use archr_player_proto::SleepAction;
                let action = match cx.settings.sleep_action {
                    SleepAction::Pause => SleepAction::PowerOff,
                    SleepAction::PowerOff => SleepAction::Pause,
                };
                cx.settings.sleep_action = action;
                cx.save_settings();
                let left = cx.now_playing.as_ref().and_then(|n| n.sleep_left);
                if let Some(minutes) = left.filter(|m| *m > 0) {
                    crate::screens::command(cx, Command::SetSleep { minutes, action });
                }
            }
            // F153: Automática, Preencher tela, Clássico 4:3 (the app loop
            // draws the next frame with it).
            Opt::Display => {
                let all = crate::layout::Display::ALL;
                let at = all.iter().position(|d| *d == cx.prefs.display).unwrap_or(0) as i32;
                let step = if up { 1 } else { -1 };
                cx.prefs.display = all[(at + step).rem_euclid(all.len() as i32) as usize];
                cx.save_prefs();
            }
            // F154: the weather card under the grid or over it.
            Opt::HomeLayout => {
                cx.prefs.home_inverted = !cx.prefs.home_inverted;
                cx.save_prefs();
            }
            // F006: asked first (S03e to turn it on, S03f to turn it off);
            // the question saves it.
            Opt::MiniPlayer => {
                return Nav::Push(if cx.prefs.mini_player {
                    ScreenId::S03f
                } else {
                    ScreenId::S03e
                })
            }
            Opt::KeySounds => {
                cx.prefs.key_sounds = !cx.prefs.key_sounds;
                cx.save_prefs();
            }
            // The daemon keeps it (`<root>/keep_in_games`); shown at once.
            Opt::SpotifyKeep => {
                let on = !Self::spotify_info(cx).is_some_and(|i| i.keep_in_games);
                crate::screens::command(cx, Command::SpotifyKeepInGames { on });
                if let Some(i) = cx.now_playing.as_mut().and_then(|s| s.spotify.as_mut()) {
                    i.keep_in_games = on;
                }
            }
            // F065: Desativado, 30 s, 60 s, 2 min, 5 min (A steps forward).
            Opt::SaverAfter => {
                cx.prefs.saver.after = saver::step_after(cx.prefs.saver.after, up);
                cx.save_prefs();
            }
            // F062: Automático and the eleven styles (A steps forward).
            Opt::SaverStyle => {
                cx.prefs.saver.style = saver::step_style(cx.prefs.saver.style, up);
                cx.save_prefs();
            }
            Opt::SaverClock => {
                cx.prefs.saver.clock = !cx.prefs.saver.clock;
                cx.save_prefs();
            }
            Opt::SaverLyrics => {
                cx.prefs.saver.lyrics = !cx.prefs.saver.lyrics;
                cx.save_prefs();
            }
            // The rest open something: A only.
            _ if lr => {}
            Opt::Language | Opt::Theme => cx.say(cx.t("player.options.system_owned")),
            Opt::WeatherSettings => return crate::screens::open(ScreenId::S10f),
            Opt::Accounts => return crate::screens::open(ScreenId::S10l),
            Opt::WifiTransfer => return crate::screens::open(ScreenId::S19),
            // Both rows open S20 (Diagnóstico e backup); Backup focuses
            // "Criar backup".
            Opt::Diagnostics => return crate::screens::open(ScreenId::S20),
            Opt::Backup => {
                cx.pending = Some(crate::screens::Open::Backup);
                return crate::screens::open(ScreenId::S20);
            }
            // F007: S04 again; any of A, B, X, Y comes back here.
            Opt::Commands => return Nav::Push(ScreenId::S04(0)),
            // The app closes; the daemon keeps music and radio playing
            // (video and IPTV stop with their owner).
            Opt::Quit => return Nav::Exit,
            Opt::About => return Nav::Push(ScreenId::S10i),
            Opt::Credits => return Nav::Push(ScreenId::S10j),
            // Sobre's values: nothing to change.
            Opt::AboutVersion | Opt::AboutKplayer | Opt::AboutLicence => {}
            Opt::General => return Nav::Replace(ScreenId::S10a),
            Opt::Eq => return crate::screens::open(ScreenId::S08f),
            Opt::Sleep => return crate::screens::open(ScreenId::S08g),
            Opt::Favorite => self.favorite(cx),
            Opt::MyFavorites => return crate::screens::open(ScreenId::S07h),
            Opt::SaveQueue => self.naming = Some(Keyboard::new(Mode::Text, String::new())),
            Opt::LoadPlaylist => return crate::screens::open(ScreenId::S21),
            Opt::Pocket => self.pocket_on(cx),
            Opt::Resume => return self.resume(cx),
            Opt::RadioFavorite => self.favorite_station(cx),
            // Back to the radio, which asks the directory again; opened
            // from elsewhere (the home), the radio opens in Options'
            // place and asks it as it starts.
            Opt::RadioRefresh => {
                cx.radio_reload = true;
                if cx.under.is_some_and(ScreenId::radio) {
                    return Nav::Pop;
                }
                return in_place(cx, Notice::Radio, ScreenId::S11a);
            }
            // Back to IPTV, which does what was asked; opened from
            // elsewhere (the home), IPTV opens in Options' place and does
            // it there.
            Opt::IptvSearch | Opt::IptvRefresh | Opt::IptvAddList => {
                cx.iptv_request = Some(match opt {
                    Opt::IptvSearch => IptvRequest::Search,
                    Opt::IptvRefresh => IptvRequest::Refresh,
                    _ => IptvRequest::AddList,
                });
                if cx.under.is_some_and(ScreenId::iptv) {
                    return Nav::Pop;
                }
                return in_place(cx, Notice::Iptv, ScreenId::S12a);
            }
            Opt::IptvClearSearch => {
                cx.iptv_request = Some(IptvRequest::ClearSearch);
                cx.say(cx.t("player.iptv.search_cleared"));
            }
            // The +18 gate: open, A locks it (no question); locked, the
            // way in (S22 when a PIN is set, S03c, S03d).
            Opt::AdultSection => {
                if cx.prefs.adult.open() {
                    crate::screens::adult::lock(cx);
                } else {
                    return crate::screens::adult::start_unlock(cx, true);
                }
            }
            Opt::AdultPin => return crate::screens::adult::toggle_pin(cx),
            // F003: S02, on Transparência from Rádio and IPTV.
            Opt::Terms => return crate::screens::open_terms(cx, self.id()),
            Opt::WeatherOpen => return Nav::Push(ScreenId::S15c),
            Opt::WeatherSearch => return Nav::Push(ScreenId::S15b),
            Opt::WeatherIp => self.locate(cx),
            Opt::WeatherClear => {
                cx.weather.clear();
                cx.save_weather();
                cx.say(cx.t("player.weather.cleared"));
            }
            // S10h in the section's place, as "Configurações gerais".
            Opt::Screensaver => return Nav::Replace(ScreenId::S10h),
            // F066: S17 now, whatever plays.
            Opt::SaverStart => return Nav::Push(ScreenId::S17),
            // S32c on its own; B comes back here.
            Opt::SpotifyName => return Nav::Push(ScreenId::S32c),
            // Task 8 (S33a, S33d).
            Opt::SpotifyLibrary => {
                if crate::spotify::webapi::linked(&cx.at(crate::spotify::ROOT_PATH)) {
                    self.unlink = Some(true);
                } else {
                    return Nav::Push(ScreenId::S33d);
                }
            }
            // Back to the Spotify screen: S34c follows the state.
            Opt::SpotifyRenew => {
                crate::screens::command(cx, Command::SpotifyRenew);
                return Nav::Pop;
            }
            Opt::SpotifyVersion => {}
            Opt::SpotifyForget => self.forget = Some(true),
            // S10n: a switch per source; NewsData with no key leads to
            // Contas e chaves, where the key is put.
            Opt::NewsSource(n) => {
                if Self::news_unavailable(cx, opt) {
                    return Nav::Push(ScreenId::S10l);
                }
                let name = Self::news_name(cx, n);
                let on = cx.prefs.news.is_off(name);
                cx.prefs.news.set(name, on);
                cx.save_prefs();
            }
            // A key set offers Trocar or Apagar; none set, its page (S10m).
            Opt::KeyNews | Opt::KeyScores => {
                let service = Self::service_of(opt);
                if cx.keys.get(service).is_some() {
                    self.key_ask = Some((service, false));
                } else {
                    cx.pending = Some(Open::Service(service));
                    return Nav::Push(ScreenId::S10m);
                }
            }
        }
        Nav::Stay
    }

    /// The row's catalog key.
    pub fn label(opt: Opt) -> &'static str {
        match opt {
            Opt::Shuffle => "player.opt.shuffle",
            Opt::Eq => "player.opt.eq",
            Opt::Favorite => "player.opt.favorite",
            Opt::MyFavorites => "player.opt.my_favorites",
            Opt::SaveQueue => "player.opt.save_queue",
            Opt::LoadPlaylist => "player.opt.load_playlist",
            Opt::Pocket => "player.opt.pocket",
            Opt::Brightness => "player.opt.brightness",
            Opt::Repeat => "player.opt.repeat",
            Opt::Resume => "player.opt.resume",
            Opt::Speed => "player.opt.speed",
            Opt::Screensaver => "player.opt.screensaver",
            Opt::Sleep => "player.opt.sleep",
            Opt::General => "player.opt.general",
            Opt::Aspect => "player.opt.aspect",
            Opt::Quality => "player.opt.quality",
            Opt::AudioTrack => "player.opt.audio_track",
            Opt::Subtitles => "player.opt.subtitles",
            Opt::Lock => "player.opt.lock",
            Opt::WeatherOpen => "player.opt.weather_open",
            Opt::WeatherIp => "player.opt.weather_ip",
            Opt::WeatherSearch => "player.opt.weather_search",
            Opt::WeatherStatusBar => "player.opt.weather_status_bar",
            Opt::WeatherClear => "player.opt.weather_clear",
            Opt::RadioFavorite => "player.opt.radio_favorite",
            Opt::RadioCategory => "player.opt.radio_category",
            Opt::RadioRefresh => "player.opt.radio_refresh",
            Opt::IptvSearch => "player.opt.iptv_search",
            Opt::IptvClearSearch => "player.opt.iptv_clear_search",
            Opt::IptvSource => "player.opt.iptv_source",
            Opt::IptvRefresh => "player.opt.iptv_refresh",
            Opt::IptvAddList => "player.opt.iptv_add_list",
            Opt::AdultSection => "player.opt.adult_section",
            Opt::AdultPin => "player.opt.adult_pin",
            Opt::Terms => "player.opt.terms",
            Opt::SleepAction => "player.opt.sleep_action",
            Opt::Display => "player.opt.display",
            Opt::HomeLayout => "player.opt.home_layout",
            Opt::MiniPlayer => "player.opt.mini_player",
            Opt::KeySounds => "player.opt.key_sounds",
            Opt::Language => "player.opt.language",
            Opt::Theme => "player.opt.theme",
            Opt::WeatherSettings => "player.opt.weather_settings",
            Opt::WifiTransfer => "player.opt.wifi_transfer",
            Opt::Diagnostics => "player.opt.diagnostics",
            Opt::Backup => "player.opt.backup",
            Opt::Commands => "player.opt.commands",
            Opt::About => "player.opt.about",
            Opt::Quit => "player.opt.quit",
            Opt::AboutVersion => "player.about.version",
            Opt::AboutKplayer => "player.about.kplayer",
            Opt::AboutLicence => "player.about.licence",
            Opt::Credits => "player.about.credits",
            Opt::SaverAfter => "player.saver.after",
            Opt::SaverStyle => "player.saver.style",
            Opt::SaverClock => "player.saver.clock",
            Opt::SaverLyrics => "player.saver.lyrics",
            Opt::SaverStart => "player.saver.start",
            Opt::SpotifyName => "player.spotify.name",
            Opt::SpotifyKeep => "player.spotify.keep_in_games",
            Opt::SpotifyLibrary => "player.spotify.library",
            Opt::SpotifyRenew => "player.spotify.renew_now",
            Opt::SpotifyVersion => "player.spotify.version",
            Opt::SpotifyForget => "player.spotify.forget",
            Opt::Accounts => "player.opt.accounts",
            Opt::KeyNews => "player.keys.newsdata",
            Opt::KeyScores => "player.keys.apifootball",
            // The source's own name: see [`Options::title_of`].
            Opt::NewsSource(_) => "player.nws.title",
        }
    }

    /// The row's title: its catalog text, or a news source's own name.
    pub fn title_of(cx: &Cx, opt: Opt) -> String {
        match opt {
            Opt::NewsSource(n) => Self::news_name(cx, n).to_owned(),
            _ => cx.t(Self::label(opt)),
        }
    }

    /// The name of S10n's `n`th source.
    fn news_name(cx: &Cx, n: u8) -> &'static str {
        crate::news::source_names(cx.i18n.language())
            .get(usize::from(n))
            .copied()
            .unwrap_or("")
    }

    /// NewsData with no key to ask it with: its row is greyed.
    fn news_unavailable(cx: &Cx, opt: Opt) -> bool {
        matches!(opt, Opt::NewsSource(n) if Self::news_name(cx, n) == crate::news::NEWSDATA_NAME)
            && cx.keys.newsdata.is_none()
    }

    fn right(&self, cx: &Cx, opt: Opt, focus: bool) -> Right {
        let s = &cx.settings;
        match opt {
            Opt::Shuffle => Right::Toggle(s.shuffle),
            Opt::Lock => Right::Toggle(s.locked),
            Opt::Speed => {
                let v = speed_text(cx, s.speed);
                // A stepper on the video's focused row (`step`), a value
                // on the music's (`val`), as the mock-ups draw them.
                if focus && self.section == Section::Video {
                    Right::Stepper(v)
                } else {
                    Right::Value(v)
                }
            }
            Opt::Repeat => Right::Value(cx.t(match s.repeat {
                Repeat::Off => "player.repeat.off",
                Repeat::One => "player.repeat.one",
                Repeat::All => "player.repeat.all",
            })),
            Opt::Aspect => Right::Value(cx.t(match s.aspect {
                Aspect::Original => "player.aspect.original",
                Aspect::Fill => "player.aspect.fill",
                Aspect::Stretch => "player.aspect.stretch",
            })),
            Opt::Quality => {
                let v = cx.t(crate::quality::effective(cx).label_key());
                // s10b-opcoes-video-qualidade's `step`, drawn as Velocidade.
                if focus {
                    Right::Stepper(v)
                } else {
                    Right::Value(v)
                }
            }
            Opt::Brightness => {
                let v = cx.i18n.format(
                    "player.percent",
                    &[("value", &self.brightness(cx).to_string())],
                );
                // A stepper on Geral's focused row (s10a `step`).
                if focus && self.section == Section::General {
                    Right::Stepper(v)
                } else {
                    Right::Value(v)
                }
            }
            Opt::SleepAction => Right::Value(cx.t(match s.sleep_action {
                archr_player_proto::SleepAction::Pause => "player.sleep.pause",
                archr_player_proto::SleepAction::PowerOff => "player.sleep.power_off",
            })),
            Opt::Display => Right::Value(cx.t(match cx.prefs.display {
                crate::layout::Display::Auto => "player.display.auto",
                crate::layout::Display::Fill => "player.display.fill",
                crate::layout::Display::Classic43 => "player.display.classic",
            })),
            Opt::HomeLayout => Right::Value(cx.t(if cx.prefs.home_inverted {
                "player.home_layout.weather_above"
            } else {
                "player.home_layout.weather_below"
            })),
            Opt::MiniPlayer => Right::Toggle(cx.prefs.mini_player),
            Opt::KeySounds => Right::Toggle(cx.prefs.key_sounds),
            Opt::Language | Opt::Theme => Right::Go(Some(cx.t("player.options.system"))),
            Opt::Quit => Right::Danger,
            Opt::AboutVersion => Right::Value(VERSION.to_owned()),
            Opt::AboutKplayer => Right::Value(KPLAYER_AUTHOR.to_owned()),
            Opt::AboutLicence => Right::Value(LICENCE.to_owned()),
            Opt::Sleep => {
                let left = cx.now_playing.as_ref().map(|n| n.sleep_left);
                let minutes = match left {
                    Some(None) => 0,
                    Some(Some(_)) if s.sleep_minutes > 0 => s.sleep_minutes,
                    Some(Some(left)) => left,
                    None => s.sleep_minutes,
                };
                Right::Value(sleep_label(cx, minutes))
            }
            // What plays, as the video's pickers name it (S09d, S09e);
            // nothing while the daemon lists no tracks.
            Opt::AudioTrack => Right::Value(
                crate::screens::video::selected_track(cx, Track::Audio).unwrap_or_default(),
            ),
            Opt::Subtitles => Right::Value(
                crate::screens::video::selected_track(cx, Track::Sub).unwrap_or_default(),
            ),
            Opt::Eq => Right::Go(Some(eq_name(cx, &s.eq))),
            Opt::WeatherStatusBar => Right::Toggle(cx.weather.in_status_bar),
            Opt::RadioCategory => {
                let v = crate::screens::radio::tab_label(
                    cx,
                    crate::screens::radio::Tab::List(cx.radio_tab),
                );
                if focus {
                    Right::Stepper(v)
                } else {
                    Right::Value(v)
                }
            }
            Opt::IptvSource => {
                let v = crate::screens::iptv::tab_label(
                    cx,
                    crate::screens::iptv::Tab::Source(cx.iptv_tab),
                );
                if focus {
                    Right::Stepper(v)
                } else {
                    Right::Value(v)
                }
            }
            Opt::AdultSection => Right::Value(cx.t(if cx.prefs.adult.open() {
                "player.iptv.adult_state_open"
            } else {
                "player.iptv.adult_state_locked"
            })),
            Opt::AdultPin => Right::Toggle(cx.prefs.adult.pin_on_open),
            // A stepper on the focused row (s10h `step`).
            Opt::SaverAfter => {
                let v = saver::after_label(cx, cx.prefs.saver.after);
                if focus {
                    Right::Stepper(v)
                } else {
                    Right::Value(v)
                }
            }
            Opt::SaverStyle => Right::Value(saver::style_label(cx, cx.prefs.saver.style)),
            Opt::SaverClock => Right::Toggle(cx.prefs.saver.clock),
            Opt::SaverLyrics => Right::Toggle(cx.prefs.saver.lyrics),
            Opt::SpotifyName => Right::Go(Some(
                Self::spotify_info(cx)
                    .map(|i| i.device.clone())
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(|| {
                        archr_playerd::spotify::supervisor::device_name(
                            &cx.at(crate::spotify::ROOT_PATH),
                        )
                    }),
            )),
            Opt::SpotifyKeep => {
                Right::Toggle(Self::spotify_info(cx).is_some_and(|i| i.keep_in_games))
            }
            Opt::SpotifyLibrary => Right::Go(Some(cx.t(
                if crate::spotify::webapi::linked(&cx.at(crate::spotify::ROOT_PATH)) {
                    "player.spotify.library_on"
                } else {
                    "player.spotify.library_off"
                },
            ))),
            Opt::SpotifyVersion => Right::Value(
                Self::spotify_info(cx)
                    .and_then(|i| i.valid_until)
                    .map(|s| std::time::UNIX_EPOCH + Duration::from_secs(s))
                    .or_else(|| {
                        archr_playerd::spotify::install::current(&cx.at(crate::spotify::ROOT_PATH))
                            .map(|b| b.valid_until())
                    })
                    .map(|t| crate::screens::spotify::valid_until(cx, t))
                    .unwrap_or_default(),
            ),
            Opt::SpotifyForget => Right::Danger,
            Opt::NewsSource(n) => Right::Toggle(
                !Self::news_unavailable(cx, opt) && !cx.prefs.news.is_off(Self::news_name(cx, n)),
            ),
            // The saved city (the mock-up's "Belo Horizonte").
            Opt::WeatherSearch => Right::Go(cx.weather.location.as_ref().map(|l| l.city.clone())),
            _ => Right::Go(None),
        }
    }

    fn draw_sidebar(&self, f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
        let m = &cx.m;
        let s = m.scale;
        let square = m.class == Class::Square;
        f.panel(area, 22. * s, chrome::glass(cx))?;
        let current = self.section_index(cx);
        let (row_h, tile, icon) = if square {
            (m.px(40.), m.px(28.), m.px(16.))
        } else {
            (m.px(35.), m.px(24.), m.px(14.))
        };
        // Inside the 1 px border and the padding (10 6).
        let x = area.x() + 1 + m.px(6.);
        let w = area.width() as i32 - 2 * (1 + m.px(6.));
        let mut y = area.y() + 1 + m.px(10.);
        let st = style(Face::Regular, m.hint_px, cx.theme.text);
        for (i, (key, glyph, color)) in self.sidebar(cx).iter().enumerate() {
            let rect = Rect::new(x, y, w as u32, row_h as u32);
            if i == current {
                f.fill(rect, m.r_item, white(0x1F))?;
            }
            let mid = y + row_h / 2;
            let tx = x + m.px(8.);
            match color {
                Some(color) => {
                    let t = Rect::new(tx, mid - tile / 2, tile as u32, tile as u32);
                    f.fill(t, 7. * s, rgb(*color))?;
                    ui::icon(f, *glyph, ui::square(tx + tile / 2, mid, icon), white(0xFF))?;
                }
                // Spotify's icon, green on the dark glass, no tile (`.spi`:
                // the icon 22 in the tile's box).
                None => {
                    let side = tile * 22 / 24;
                    ui::icon(
                        f,
                        *glyph,
                        ui::square(tx + tile / 2, mid, side),
                        crate::screens::spotify::GREEN,
                    )?;
                }
            }
            let lx = tx + tile + m.px(9.);
            let lh = line_h(st.size);
            f.text(
                &cx.t(key),
                st,
                Rect::new(
                    lx,
                    mid - lh as i32 / 2,
                    (x + w - m.px(8.) - lx).max(1) as u32,
                    lh,
                ),
                Align::Left,
            )?;
            y += row_h + m.px(1.);
        }
        Ok(())
    }

    /// A row's height: 42, a row with a second line 53.6 (`.ell` lines).
    fn row_h(cx: &Cx, opt: Opt) -> i32 {
        if Self::sub_of(cx, opt).is_some() {
            cx.m.px(53.6)
        } else {
            cx.m.px(42.)
        }
    }

    /// The service of a key row.
    fn service_of(opt: Opt) -> Service {
        if opt == Opt::KeyNews {
            Service::NewsData
        } else {
            Service::ApiFootball
        }
    }

    /// A row's second line (S10k's toggle, S10l's state).
    pub fn sub_of(cx: &Cx, opt: Opt) -> Option<String> {
        match opt {
            Opt::KeyNews | Opt::KeyScores => {
                Some(cx.t(if cx.keys.get(Self::service_of(opt)).is_some() {
                    "player.keys.configured"
                } else {
                    "player.keys.not_configured"
                }))
            }
            Opt::NewsSource(_) if Self::news_unavailable(cx, opt) => {
                Some(cx.t("player.nws.need_key"))
            }
            Opt::SpotifyKeep => Some(cx.t(
                if Self::spotify_info(cx).is_some_and(|i| i.keep_in_games) {
                    "player.spotify.keep_on"
                } else {
                    "player.spotify.keep_off"
                },
            )),
            _ => None,
        }
    }

    fn draw_group(&mut self, f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
        let m = cx.m;
        f.panel(area, m.r_card, (white(0x0D), white(0x14), None))?;
        let pad = m.px(6.);
        let row_h = m.px(42.);
        let rows = self.rows();
        let tall: i32 = rows.iter().map(|o| Self::row_h(cx, *o) - row_h).sum();
        let inner_h = area.height() as i32 - 2 * pad - tall;
        let lines = (inner_h / row_h).max(1) as usize;
        let first = self.scroll.view(rows.len(), 1, lines);
        let last = rows.len().min(first + lines);
        let x = area.x() + pad;
        let w = area.width() as i32 - 2 * pad;
        let mut y = area.y() + pad;
        for (n, i) in (first..last).enumerate() {
            let opt = rows[i];
            let focus = i == self.scroll.focus;
            let row_h = Self::row_h(cx, opt);
            let rect = Rect::new(x, y, w as u32, row_h as u32);
            let sub = Self::sub_of(cx, opt);
            // `.group .r + .r::before`: a hairline between rows, none next
            // to the focus.
            if n > 0 && !focus && i - 1 != self.scroll.focus {
                f.fill(
                    Rect::new(x + m.px(12.), y - 1, (w - 2 * m.px(12.)).max(1) as u32, 1),
                    0.,
                    white(0x14),
                )?;
            }
            let title = Self::title_of(cx, opt);
            let right = self.right(cx, opt, focus);
            let mut row = Row::new(&title);
            row.focus = focus;
            row.dim = Self::news_unavailable(cx, opt);
            row.sub = sub.as_deref();
            match &right {
                Right::Value(v) if !v.is_empty() => row.value = Some(v),
                Right::Go(v) => {
                    row.value = v.as_deref();
                    row.trail = Trail::Chevron;
                }
                Right::Danger => row.danger = true,
                _ => {}
            }
            ui::row(f, cx, rect, &row)?;
            let mid = y + row_h / 2;
            let end = rect.right() - m.px(12.);
            match &right {
                Right::Toggle(on) => ui::switch(f, cx, end, mid, *on)?,
                Right::Stepper(v) => {
                    let st = style(Face::Regular, m.hint_px, cx.theme.text);
                    let (i, g) = (m.px(14.), m.px(6.));
                    let tw = f.measure(v, st) as i32;
                    let mut cx0 = end - i;
                    f.icon(
                        Glyph::ChevronRight,
                        ui::square(cx0 + i / 2, mid, i),
                        cx.theme.text_secondary,
                    )?;
                    cx0 -= g + tw;
                    chrome::label(f, v, st, cx0, mid)?;
                    cx0 -= g + i;
                    f.icon(
                        Glyph::ChevronLeft,
                        ui::square(cx0 + i / 2, mid, i),
                        cx.theme.text_secondary,
                    )?;
                }
                _ => {}
            }
            y += row_h;
        }
        Ok(())
    }

    /// The note under a section's group: its icon and its catalog key.
    fn note_of(section: Section) -> Option<(&'static str, &'static str)> {
        match section {
            Section::Spotify => Some((crate::screens::icons::GAUGE, "player.spotify.games_note")),
            Section::Accounts => Some((crate::screens::icons::KEY_ROUND, "player.keys.note")),
            _ => None,
        }
    }

    /// A note under the group (`.oc .note`): S10k's gauge and what Spotify
    /// costs a game while it plays; S10l's key and where the keys live.
    fn draw_note(
        &self,
        f: &mut Frame,
        cx: &Cx,
        (x, y, w): (i32, i32, i32),
        (icon, key): (&'static str, &'static str),
    ) -> Result<(), String> {
        let m = cx.m;
        let st = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let i = m.px(16.);
        let tx = x + i + m.px(8.);
        let pitch = (14. * 1.3 * m.scale).round() as i32;
        let lines = ui::wrap(f, &cx.t(key), st, x + w - tx, 3);
        f.svg(
            icon,
            ui::square(x + i / 2, y + m.px(1.) + pitch / 2, i),
            cx.theme.text_secondary,
        )?;
        for (n, l) in lines.iter().enumerate() {
            let ly = y + n as i32 * pitch;
            let lh = line_h(st.size) as i32;
            f.text(
                l,
                st,
                Rect::new(
                    tx,
                    ly + (pitch - lh) / 2,
                    (x + w - tx).max(1) as u32,
                    lh as u32,
                ),
                Align::Left,
            )?;
        }
        Ok(())
    }

    fn note_h(f: &mut Frame, cx: &Cx, w: i32, (_, key): (&'static str, &'static str)) -> i32 {
        let m = cx.m;
        let st = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let tw = w - m.px(16.) - m.px(8.);
        let n = ui::wrap(f, &cx.t(key), st, tw, 3).len() as i32;
        n * (14. * 1.3 * m.scale).round() as i32
    }

    fn draw_naming(&self, f: &mut Frame, cx: &Cx, kb: &Keyboard) -> Result<(), String> {
        let m = cx.m;
        f.fill(
            Rect::new(0, 0, m.w, m.h),
            0.,
            Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 0xC2,
            },
        )?;
        let width = m.w as i32 - 2 * m.pad;
        let title = title_style(cx, m.title_px);
        let top = m.px(14.);
        let th = ui::line(f, &cx.t("player.playlist.name"), title, m.pad, top, width)?;
        let field_h = m.px(40.);
        let field = Rect::new(m.pad, top + th + m.px(10.), width as u32, field_h as u32);
        let radius = f.radius(field, field_h as f32 / 2.);
        f.fill(
            field,
            radius,
            Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 0x66,
            },
        )?;
        let accent = cx.theme.highlight_bg;
        f.shapes
            .ring(f.canvas, field, radius, m.px(2.) as f32, accent)?;
        let st = style(Face::Regular, m.px(17.) as u16, cx.theme.text);
        let mid = field.center().y();
        let x = m.pad + m.px(16.);
        let room = field.right() - m.px(16.) - m.px(10.) - x;
        let tw = (f.measure(kb.text(), st) as i32).min(room.max(0));
        if !kb.text().is_empty() {
            ui::line(
                f,
                kb.text(),
                st,
                x,
                mid - line_h(st.size) as i32 / 2,
                tw + 1,
            )?;
        }
        f.fill(
            Rect::new(
                x + tw + m.px(2.),
                mid - m.px(10.),
                m.px(2.) as u32,
                m.px(20.) as u32,
            ),
            0.,
            accent,
        )?;
        crate::screens::search::keyboard(
            f,
            cx,
            kb,
            m.h as i32 - m.foot_h,
            &cx.t("player.kb.save"),
        )?;
        if self.replace.is_some() {
            // The question draws its own footer.
            return Ok(());
        }
        chrome::footer_with(f, cx, NAME_HINTS, false)
    }
}

/// "1,00×": two decimals with the language's separator.
pub fn speed_text(cx: &Cx, speed: f32) -> String {
    let text = format!("{speed:.2}").replace('.', &cx.t("player.decimal"));
    cx.i18n.format("player.speed", &[("value", &text)])
}

impl Screen for Options {
    fn id(&self) -> ScreenId {
        match self.section {
            Section::General => ScreenId::S10a,
            Section::Video => ScreenId::S10b,
            Section::Music => ScreenId::S10c,
            Section::Iptv => ScreenId::S10d,
            Section::Radio => ScreenId::S10e,
            Section::Weather => ScreenId::S10f,
            Section::Screensaver => ScreenId::S10h,
            Section::About => ScreenId::S10i,
            Section::Spotify => ScreenId::S10k,
            Section::Accounts => ScreenId::S10l,
            Section::News => ScreenId::S10n,
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.pocket {
            self.pocket_off(cx);
            return Nav::Stay;
        }
        if let Some((service, erase)) = self.key_ask.take() {
            return match b {
                Button::Left | Button::Right => {
                    self.key_ask = Some((service, !erase));
                    Nav::Stay
                }
                Button::A if erase => {
                    self.erase_key(cx, service);
                    Nav::Stay
                }
                Button::A => {
                    cx.pending = Some(Open::Service(service));
                    Nav::Push(ScreenId::S10m)
                }
                Button::B => Nav::Stay,
                _ => {
                    self.key_ask = Some((service, erase));
                    Nav::Stay
                }
            };
        }
        if let Some(ok) = self.unlink.take() {
            return match b {
                Button::Left | Button::Right => {
                    self.unlink = Some(!ok);
                    Nav::Stay
                }
                Button::A if ok => self.unlink_library(cx),
                Button::A | Button::B => Nav::Stay,
                _ => {
                    self.unlink = Some(ok);
                    Nav::Stay
                }
            };
        }
        if let Some(ok) = self.forget.take() {
            return match b {
                Button::Left | Button::Right => {
                    self.forget = Some(!ok);
                    Nav::Stay
                }
                Button::A if ok => self.forget_spotify(cx),
                Button::A | Button::B => Nav::Stay,
                _ => {
                    self.forget = Some(ok);
                    Nav::Stay
                }
            };
        }
        if let Some((name, ok)) = self.replace.take() {
            match b {
                Button::Left | Button::Right => self.replace = Some((name, !ok)),
                Button::A if ok => {
                    self.naming = None;
                    self.save_queue(cx, &name);
                    self.named = Some(name);
                }
                // Cancelar and B: back on the keyboard, the text kept.
                Button::A | Button::B => {}
                _ => self.replace = Some((name, ok)),
            }
            return Nav::Stay;
        }
        if let Some(kb) = self.naming.as_mut() {
            match b {
                Button::B => self.naming = None,
                Button::X => {
                    kb.handle(Button::Y);
                }
                _ => {
                    if let Some(name) = kb.handle(b) {
                        let name = name.trim().to_owned();
                        if !name.is_empty() {
                            if self.taken(cx, &name) {
                                // The mock-ups focus the action (S21's delete).
                                self.replace = Some((name, true));
                            } else {
                                self.naming = None;
                                self.save_queue(cx, &name);
                                self.named = Some(name);
                            }
                        }
                    }
                }
            }
            return Nav::Stay;
        }
        let len = self.rows().len();
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
                Nav::Stay
            }
            Button::Down => {
                self.scroll.step(len, 1);
                Nav::Stay
            }
            Button::A | Button::Left | Button::Right => {
                let opt = self.focused();
                self.change(cx, opt, b)
            }
            Button::B | Button::Y | Button::Select => Nav::Pop,
            Button::L => {
                self.step_section(cx, -1);
                Nav::Stay
            }
            Button::R => {
                self.step_section(cx, 1);
                Nav::Stay
            }
            Button::Start => {
                crate::screens::command(cx, Command::Toggle);
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.level_drawn = self.level.load(Ordering::Acquire);
        self.dirty = false;
        let m = cx.m;
        if self.pocket {
            return f.fill(
                Rect::new(0, 0, m.w, m.h),
                0.,
                Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0xFF,
                },
            );
        }
        if let Some(kb) = &self.naming {
            // Follow-up (m): the keyboard covers S10c, drawn over the bare
            // background only, so nothing behind mixes with its title.
            self.draw_naming(f, cx, kb)?;
            if let Some((name, ok)) = &self.replace {
                let text = cx
                    .i18n
                    .format("player.playlist.replace_text", &[("name", name)]);
                ui::ask(
                    f,
                    cx,
                    &ui::Ask {
                        glyph: Glyph::Alert,
                        title: &cx.t("player.playlist.replace_title"),
                        text: &text,
                        action: &cx.t("player.playlist.replace"),
                    },
                    *ok,
                )?;
            }
            return ui::toast(f, cx);
        }
        let crumb = if self.section == Section::Spotify {
            cx.t(SPOTIFY_KEY)
        } else {
            cx.t("player.crumb.playing")
        };
        chrome::top_bar(f, cx, Some(&crumb), &cx.t("player.title.options"))?;
        // `.opt`: the sidebar (196) and the section (gap 16).
        let top = m.top_h;
        let bottom = m.h as i32 - m.foot_h - m.px(2.);
        let side_w = m.px(196.);
        self.draw_sidebar(
            f,
            cx,
            Rect::new(m.pad, top, side_w as u32, (bottom - top) as u32),
        )?;
        let x = m.pad + side_w + m.px(16.);
        let w = m.w as i32 - m.pad - x;
        let h1 = title_style(cx, ((22. * m.scale - 0.01).ceil() as u16).max(1));
        let name = cx.t(self.section_key());
        // `.h1`: line-height 1.15, the text centered on that line.
        let h1_h = (f32::from(h1.size) * 1.15).round() as i32;
        let lh = line_h(h1.size) as i32;
        f.text(
            &name,
            h1,
            Rect::new(x, top + h1_h / 2 - lh / 2, w.max(1) as u32, lh as u32),
            Align::Left,
        )?;
        let group_top = top + h1_h + m.px(8.);
        // S10k and S10l: the note at the bottom, the group down to it.
        let mut group_bottom = bottom;
        if let Some(note) = Self::note_of(self.section) {
            let h = Self::note_h(f, cx, w, note);
            group_bottom = bottom - m.px(10.) - h;
            self.draw_note(f, cx, (x, group_bottom + m.px(10.), w), note)?;
        }
        self.draw_group(
            f,
            cx,
            Rect::new(
                x,
                group_top,
                w.max(1) as u32,
                (group_bottom - group_top).max(1) as u32,
            ),
        )?;
        if let Some((service, erase)) = self.key_ask {
            let title = cx.i18n.format(
                "player.keys.ask_title",
                &[("service", crate::screens::keys::short_name(service))],
            );
            let (cancel, action) = (cx.t("player.keys.replace"), cx.t("player.keys.erase"));
            return ui::dialog(
                f,
                cx,
                &ui::Dialog {
                    icon: Icon::Svg(crate::screens::icons::KEY_ROUND),
                    tint: cx.theme.danger,
                    title: &title,
                    text: &cx.t("player.keys.ask_text"),
                    cancel: &cancel,
                    action: &action,
                    action_fill: cx.theme.danger,
                    action_text: white(0xFF),
                    hints: ui::ASK_HINTS,
                    toggles: &[],
                },
                if erase {
                    ui::DialogFocus::Action
                } else {
                    ui::DialogFocus::Cancel
                },
            )
            .and_then(|()| ui::toast(f, cx));
        }
        if let Some(ok) = self.unlink {
            return ui::ask(
                f,
                cx,
                &ui::Ask {
                    glyph: Glyph::Alert,
                    title: &cx.t("player.spotify.unlink_title"),
                    text: &cx.t("player.spotify.unlink_text"),
                    action: &cx.t("player.spotify.unlink_action"),
                },
                ok,
            )
            .and_then(|()| ui::toast(f, cx));
        }
        if let Some(ok) = self.forget {
            return ui::ask(
                f,
                cx,
                &ui::Ask {
                    glyph: Glyph::Alert,
                    title: &cx.t("player.spotify.forget_title"),
                    text: &cx.t("player.spotify.forget_text"),
                    action: &cx.t("player.spotify.forget_action"),
                },
                ok,
            )
            .and_then(|()| ui::toast(f, cx));
        }
        chrome::footer_with(f, cx, self.hints(), false)?;
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.replace.is_some()
            || self.forget.is_some()
            || self.unlink.is_some()
            || self.key_ask.is_some()
        {
            ui::ASK_HINTS
        } else if self.naming.is_some() {
            NAME_HINTS
        } else if matches!(self.section, Section::Weather | Section::About) {
            WEATHER_HINTS
        } else {
            HINTS
        }
    }

    fn dirty(&self) -> bool {
        self.dirty || self.level.load(Ordering::Relaxed) != self.level_drawn
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn wake_at(&self) -> Option<Instant> {
        self.looking.then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let Some(jobs) = &self.locating else {
            return Nav::Stay;
        };
        for (_, found) in jobs.poll() {
            self.looking = false;
            self.dirty = true;
            match found {
                Ok(place) => {
                    let text = cx
                        .i18n
                        .format("player.weather.located", &[("city", &place.city)]);
                    cx.weather.location = Some(place);
                    cx.save_weather();
                    cx.say(text);
                }
                Err(e) => {
                    log::info!("Archer Player: IP location: {e}");
                    cx.say(cx.t("player.weather.locate_failed"));
                }
            }
        }
        Nav::Stay
    }
}
