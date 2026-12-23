//! Screens and the stack they live on. Ids are the mock-ups' (`s07a` ...).
use crate::app::{Cx, Frame};
pub use archr_ui::state::Button;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScreenId {
    /// The splash (F001).
    S00,
    /// The welcome of the first run (F002).
    S01,
    /// The terms of use, five pages (F003).
    S02,
    /// The transparency notices before Rádio Online and IPTV (F004).
    S03a,
    S03b,
    /// The 18+ gate: the consent (S03c) and the age declaration (S03d).
    S03c,
    S03d,
    /// The mini-player switch: turning it on (S03e) and off (S03f).
    S03e,
    S03f,
    /// The commands (F007): every button of every screen, on
    /// [`COMMAND_PAGES`] pages (owner's decision 8); the page shown.
    S04(u8),
    /// What's new in this version (F008).
    S05,
    /// The home (F009) and its inverted layout (F154).
    S06a,
    S06b,
    S07a,
    S07b,
    S07c,
    S07d,
    S07e,
    S07f,
    S07g,
    S07h,
    S07i,
    S08a,
    S08b,
    S08c,
    S08d,
    S08e,
    S08f,
    S08g,
    S09a,
    S09b,
    S09c,
    S09d,
    S09e,
    S09f,
    S09g,
    /// Qualidade over a live channel (S09h) and a film (S09i).
    S09h,
    S09i,
    /// Options › Geral.
    S10a,
    S10b,
    S10c,
    /// Options › IPTV.
    S10d,
    /// Options › Rádio.
    S10e,
    S10f,
    /// Options › Protetor de tela.
    S10h,
    /// Options › Sobre.
    S10i,
    /// The credits and licences (Sobre › Créditos e licenças).
    S10j,
    /// Options › Spotify (once Spotify is set up).
    S10k,
    /// Options › Contas e chaves (the optional service keys) and a
    /// service's key by the phone (plan 5).
    S10l,
    S10m,
    /// Options › Notícias (plan 5: one toggle per news source; no
    /// mock-up of its own, it follows S10's rows).
    S10n,
    /// Rádio Online (S11a), the same screen while a station connects
    /// (S11b) and its search tab (S11c).
    S11a,
    S11b,
    S11c,
    /// IPTV (one screen whose id follows its view): the groups (S12a), a
    /// group's channels with now and next (S12b), the guide (S12c), the
    /// user's lists (S12f), the address keyboard (S12g), the search
    /// (S12k); Filmes and Séries: a shelf or a list (S12d), an empty
    /// category (S12l), a series' chapters (S12e).
    S12a,
    S12b,
    S12c,
    S12d,
    S12e,
    S12f,
    S12g,
    /// The +18 tab, locked.
    S12h,
    /// The +18 tab, open: the providers (S12i), a provider's sections and
    /// videos (S12j).
    S12i,
    S12j,
    S12k,
    S12l,
    /// Notícias (one screen whose id follows its view): the list (S13a)
    /// and the reader of one article (S13b).
    S13a,
    S13b,
    /// Placar (plan 5, Task 6): the day's list (S14a) and a match's
    /// tabs, Estatísticas and Eventos (S14b) and Escalações (S14c).
    S14a,
    S14b,
    S14c,
    /// Clima (plan 5, Task 7; one screen whose id follows its view): where
    /// to look (S15a), the city search (S15b) and the forecast (S15c).
    S15a,
    S15b,
    S15c,
    /// Arquivos (plan 5, Tasks 10 and 11; the folder's screen's id follows
    /// its modal): the folder (S16a), a compressed file's tree (S16b), a
    /// media list's items (S16d), the actions (S16f), delete's question (S16g), the
    /// name keyboard (S16h), the progress (S16i), the shortcuts (S16j) and the
    /// question of running a script or program (S16k, Task 12).
    S16a,
    S16b,
    S16d,
    S16f,
    S16g,
    S16h,
    S16i,
    S16j,
    S16k,
    /// Casa Smart (plan 5, Task 16; F025, F118, F119, F122): the devices
    /// (S18a), one device's settings (S18b), the Smart Life user code
    /// (S18c) and the QR to scan (S18d).
    S18a,
    S18b,
    S18c,
    S18d,
    /// The screensaver (F024).
    S17,
    /// Wi-Fi Transfer (plan 5, Task 13; F026, F143): the page on the LAN
    /// with its QR and PIN, and what came.
    S19,
    /// Diagnóstico e backup (plan 5, Task 14; F027, F144, F145): what the
    /// system reports, the sound test, the backup and its restore.
    S20,
    S21,
    /// S10c's name keyboard asking "Substituir a playlist?" (S21c of the
    /// mock-ups): no screen of its own, only a capture.
    S21c,
    /// The 18+ PIN: entered (S22), defined (S22b) and defined again to
    /// confirm (S22b's second mock-up, `s22b-pin-confirmar`).
    S22,
    S22b,
    S22bConfirm,
    /// The library's Spotify tab, not set up (S30a), and its "Saiba mais"
    /// (S30b).
    S30a,
    S30b,
    /// Setting Spotify up: what is needed (S31a), the key by the phone
    /// (S31b) or the keyboard (S31c), the download (S31d), done (S31e),
    /// Spotify's terms over S31a (S31f).
    S31a,
    S31b,
    S31c,
    S31d,
    S31e,
    S31f,
    /// The account behind the key is not Premium (S34a); the key was
    /// refused (S34b). Both over S31b.
    S34a,
    S34b,
    /// Spotify set up (one screen, its id following the daemon's state):
    /// waiting for a phone to pick the console (S32a), playing here
    /// (S32b), a new Soloist build downloading (S34c), no internet
    /// (S34d), the account playing on another device (S34e); the
    /// console's name keyboard (S32c, S32a's X).
    S32a,
    S32b,
    S32c,
    S34c,
    S34d,
    S34e,
    /// The account's library (Web API): playlists and liked songs (S33a,
    /// the Spotify tab once linked), a list opened (S33b), search (S33c),
    /// linking the account (S33d, the tab before it is linked).
    S33a,
    S33b,
    S33c,
    S33d,
    /// The account player (approved 2026-12-15): an artist (S33e), an
    /// album (S33f), the library's sections (S33g: Playlists, the S33a
    /// screen's capture as s33g draws it; S33h Álbuns, S33i Artistas,
    /// S33j Recentes), a playlist the user follows (S33k, plays whole) or
    /// made (S33l), linking the account waiting for the phone's login
    /// (S33m) or without a network for the phone (S33n).
    S33e,
    S33f,
    S33g,
    S33h,
    S33i,
    S33j,
    S33k,
    S33l,
    S33m,
    S33n,
    /// Arquivos, the two-pane file manager (plan 2026-12-22): the panes
    /// (S40a), Locais (S40b), the actions (S40c), a new file (S40d), the
    /// paste's progress (S40e) and conflict (S40f), delete's question
    /// (S40g), the editor (S40h), permissions and properties (S40i), the
    /// trash (S40j), the search (S40k), Exibir (S40l), the config warning
    /// (S40m), a script's output (S40n), the name keyboard (S40o) and
    /// find/replace (S40q). Its mock-ups are named by code
    /// (`docs/arquivos/maquetes/png/s40a-640x480.png`): code and slug are one.
    S40a,
    S40b,
    S40c,
    S40d,
    S40e,
    S40f,
    S40g,
    S40h,
    S40i,
    S40j,
    S40k,
    S40l,
    S40m,
    S40n,
    S40o,
    S40q,
}

/// The pages of the commands (S04), one mock-up each
/// (`s04b-comandos-01` ...).
pub const COMMAND_PAGES: usize = 18;

const S04_CODES: [&str; COMMAND_PAGES] = [
    "s04-01", "s04-02", "s04-03", "s04-04", "s04-05", "s04-06", "s04-07", "s04-08", "s04-09",
    "s04-10", "s04-11", "s04-12", "s04-13", "s04-14", "s04-15", "s04-16", "s04-17", "s04-18",
];

const S04_SLUGS: [&str; COMMAND_PAGES] = [
    "s04b-comandos-01",
    "s04b-comandos-02",
    "s04b-comandos-03",
    "s04b-comandos-04",
    "s04b-comandos-05",
    "s04b-comandos-06",
    "s04b-comandos-07",
    "s04b-comandos-08",
    "s04b-comandos-09",
    "s04b-comandos-10",
    "s04b-comandos-11",
    "s04b-comandos-12",
    "s04b-comandos-13",
    "s04b-comandos-14",
    "s04b-comandos-15",
    "s04b-comandos-16",
    "s04b-comandos-17",
    "s04b-comandos-18",
];

impl ScreenId {
    pub const ALL: [ScreenId; 158] = {
        use ScreenId::*;
        [
            S00,
            S01,
            S02,
            S03a,
            S03b,
            S03c,
            S03d,
            S03e,
            S03f,
            S04(0),
            S04(1),
            S04(2),
            S04(3),
            S04(4),
            S04(5),
            S04(6),
            S04(7),
            S04(8),
            S04(9),
            S04(10),
            S04(11),
            S04(12),
            S04(13),
            S04(14),
            S04(15),
            S04(16),
            S04(17),
            S05,
            S06a,
            S06b,
            S07a,
            S07b,
            S07c,
            S07d,
            S07e,
            S07f,
            S07g,
            S07h,
            S07i,
            S08a,
            S08b,
            S08c,
            S08d,
            S08e,
            S08f,
            S08g,
            S09a,
            S09b,
            S09c,
            S09d,
            S09e,
            S09f,
            S09g,
            S09h,
            S09i,
            S10a,
            S10b,
            S10c,
            S10d,
            S10e,
            S10f,
            S10h,
            S10i,
            S10j,
            S10k,
            S10l,
            S10m,
            S10n,
            S11a,
            S11b,
            S11c,
            S12a,
            S12b,
            S12c,
            S12d,
            S12e,
            S12f,
            S12g,
            S12h,
            S12i,
            S12j,
            S12k,
            S12l,
            S13a,
            S13b,
            S14a,
            S14b,
            S14c,
            S15a,
            S15b,
            S15c,
            S16a,
            S16b,
            S16d,
            S16f,
            S16g,
            S16h,
            S16i,
            S16j,
            S16k,
            S18a,
            S18b,
            S18c,
            S18d,
            S17,
            S19,
            S20,
            S21,
            S21c,
            S22,
            S22b,
            S22bConfirm,
            S30a,
            S30b,
            S31a,
            S31b,
            S31c,
            S31d,
            S31e,
            S31f,
            S34a,
            S34b,
            S32a,
            S32b,
            S32c,
            S34c,
            S34d,
            S34e,
            S33a,
            S33b,
            S33c,
            S33d,
            S33e,
            S33f,
            S33g,
            S33h,
            S33i,
            S33j,
            S33k,
            S33l,
            S33m,
            S33n,
            S40a,
            S40b,
            S40c,
            S40d,
            S40e,
            S40f,
            S40g,
            S40h,
            S40i,
            S40j,
            S40k,
            S40l,
            S40m,
            S40n,
            S40o,
            S40q,
        ]
    };

    /// `s07a`, as the mock-ups and `--screen` / `--capture` name it.
    pub fn code(self) -> &'static str {
        use ScreenId::*;
        match self {
            S00 => "s00",
            S01 => "s01",
            S02 => "s02",
            S04(p) => S04_CODES[usize::from(p).min(COMMAND_PAGES - 1)],
            S05 => "s05",
            S03a => "s03a",
            S03b => "s03b",
            S03c => "s03c",
            S03d => "s03d",
            S03e => "s03e",
            S03f => "s03f",
            S06a => "s06a",
            S06b => "s06b",
            S07a => "s07a",
            S07b => "s07b",
            S07c => "s07c",
            S07d => "s07d",
            S07e => "s07e",
            S07f => "s07f",
            S07g => "s07g",
            S07h => "s07h",
            S07i => "s07i",
            S08a => "s08a",
            S08b => "s08b",
            S08c => "s08c",
            S08d => "s08d",
            S08e => "s08e",
            S08f => "s08f",
            S08g => "s08g",
            S09a => "s09a",
            S09b => "s09b",
            S09c => "s09c",
            S09d => "s09d",
            S09e => "s09e",
            S09f => "s09f",
            S09g => "s09g",
            S09h => "s09h",
            S09i => "s09i",
            S10a => "s10a",
            S10b => "s10b",
            S10c => "s10c",
            S10d => "s10d",
            S10e => "s10e",
            S10f => "s10f",
            S10h => "s10h",
            S10i => "s10i",
            S10j => "s10j",
            S10k => "s10k",
            S10l => "s10l",
            S10m => "s10m",
            S10n => "s10n",
            S11a => "s11a",
            S11b => "s11b",
            S11c => "s11c",
            S12a => "s12a",
            S12b => "s12b",
            S12c => "s12c",
            S12d => "s12d",
            S12e => "s12e",
            S12f => "s12f",
            S12g => "s12g",
            S12h => "s12h",
            S12i => "s12i",
            S12j => "s12j",
            S12k => "s12k",
            S12l => "s12l",
            S13a => "s13a",
            S13b => "s13b",
            S14a => "s14a",
            S14b => "s14b",
            S14c => "s14c",
            S15a => "s15a",
            S15b => "s15b",
            S15c => "s15c",
            S16a => "s16a",
            S16b => "s16b",
            S16d => "s16d",
            S16f => "s16f",
            S16g => "s16g",
            S16h => "s16h",
            S16i => "s16i",
            S16j => "s16j",
            S16k => "s16k",
            S18a => "s18a",
            S18b => "s18b",
            S18c => "s18c",
            S18d => "s18d",
            S17 => "s17",
            S19 => "s19",
            S20 => "s20",
            S21 => "s21",
            S21c => "s21c",
            S22 => "s22",
            S22b => "s22b",
            S22bConfirm => "s22b-confirmar",
            S30a => "s30a",
            S30b => "s30b",
            S31a => "s31a",
            S31b => "s31b",
            S31c => "s31c",
            S31d => "s31d",
            S31e => "s31e",
            S31f => "s31f",
            S34a => "s34a",
            S34b => "s34b",
            S32a => "s32a",
            S32b => "s32b",
            S32c => "s32c",
            S34c => "s34c",
            S34d => "s34d",
            S34e => "s34e",
            S33a => "s33a",
            S33b => "s33b",
            S33c => "s33c",
            S33d => "s33d",
            S33e => "s33e",
            S33f => "s33f",
            S33g => "s33g",
            S33h => "s33h",
            S33i => "s33i",
            S33j => "s33j",
            S33k => "s33k",
            S33l => "s33l",
            S33m => "s33m",
            S33n => "s33n",
            S40a => "s40a",
            S40b => "s40b",
            S40c => "s40c",
            S40d => "s40d",
            S40e => "s40e",
            S40f => "s40f",
            S40g => "s40g",
            S40h => "s40h",
            S40i => "s40i",
            S40j => "s40j",
            S40k => "s40k",
            S40l => "s40l",
            S40m => "s40m",
            S40n => "s40n",
            S40o => "s40o",
            S40q => "s40q",
        }
    }

    /// The mock-up's file name without size (`png/<slug>-<W>x<H>.png`).
    pub fn slug(self) -> &'static str {
        use ScreenId::*;
        match self {
            S00 => "s00-splash",
            S01 => "s01-boas-vindas",
            S02 => "s02-termos",
            S04(p) => S04_SLUGS[usize::from(p).min(COMMAND_PAGES - 1)],
            S05 => "s05-novidades",
            S03a => "s03a-aviso-radio",
            S03b => "s03b-aviso-iptv",
            S03c => "s03c-consentimento-18",
            S03d => "s03d-confirmar-idade",
            S03e => "s03e-miniplayer-ativar",
            S03f => "s03f-miniplayer-remover",
            S06a => "s06a-inicio",
            S06b => "s06b-inicio-invertido",
            S07a => "s07a-biblioteca-musicas",
            S07b => "s07b-biblioteca-videos",
            S07c => "s07c-biblioteca-artistas",
            S07d => "s07d-biblioteca-albuns",
            S07e => "s07e-album",
            S07f => "s07f-pastas",
            S07g => "s07g-locais",
            S07h => "s07h-favoritas",
            S07i => "s07i-busca",
            S08a => "s08a-tocando",
            S08b => "s08b-letras",
            S08c => "s08c-fila",
            S08d => "s08d-pasta",
            S08e => "s08e-visualizador",
            S08f => "s08f-equalizador",
            S08g => "s08g-timer-sono",
            S09a => "s09a-video",
            S09b => "s09b-video-tela",
            S09c => "s09c-video-velocidade",
            S09d => "s09d-video-legendas",
            S09e => "s09e-video-audio",
            S09f => "s09f-video-ao-vivo",
            S09g => "s09g-video-travado",
            S09h => "s09h-video-qualidade",
            S09i => "s09i-video-qualidade-filme",
            S10a => "s10a-opcoes-geral",
            S10b => "s10b-opcoes-video-qualidade",
            S10c => "s10c-opcoes-musica",
            S10d => "s10d-opcoes-iptv",
            S10e => "s10e-opcoes-radio",
            S10f => "s10f-opcoes-clima",
            S10h => "s10h-opcoes-protetor",
            S10i => "s10i-opcoes-sobre",
            S10j => "s10j-creditos",
            S10k => "s10k-opcoes-spotify",
            S10l => "s10l-opcoes-contas",
            S10m => "s10m-chave",
            S10n => "s10n-opcoes-noticias",
            S11a => "s11a-radio",
            S11b => "s11b-radio-conectando",
            S11c => "s11c-radio-busca",
            S12a => "s12a-iptv-grupos",
            S12b => "s12b-iptv-canais",
            S12c => "s12c-iptv-guia",
            S12d => "s12d-iptv-filmes",
            S12e => "s12e-iptv-episodios",
            S12f => "s12f-iptv-minhas-listas",
            S12g => "s12g-iptv-endereco",
            S12h => "s12h-iptv-18-bloqueado",
            S12i => "s12i-iptv-18-provedor",
            S12j => "s12j-iptv-18-itens",
            S12k => "s12k-iptv-busca",
            S12l => "s12l-vod-vazio",
            S13a => "s13a-noticias",
            S13b => "s13b-materia",
            S14a => "s14a-placar",
            S14b => "s14b-partida",
            S14c => "s14c-partida-escalacoes",
            S15a => "s15a-clima-local",
            S15b => "s15b-clima-busca",
            S15c => "s15c-clima-previsao",
            S16a => "s16a-arquivos",
            S16b => "s16b-compactado",
            S16d => "s16d-lista-de-midia",
            S16f => "s16f-acoes",
            S16g => "s16g-apagar",
            S16h => "s16h-teclado",
            S16i => "s16i-progresso",
            S16j => "s16j-atalhos",
            S16k => "s16k-executar",
            S18a => "s18a-casa",
            S18b => "s18b-dispositivo",
            S18c => "s18c-codigo",
            S18d => "s18d-qr",
            S17 => "s17-protetor",
            S19 => "s19-wifi-transfer",
            S20 => "s20-diagnostico",
            S21 => "s21-playlists",
            S21c => "s21c-substituir-playlist",
            S22 => "s22-pin",
            S22b => "s22b-pin-definir",
            S22bConfirm => "s22b-pin-confirmar",
            S30a => "s30a-spotify-nao-configurado",
            S30b => "s30b-spotify-saiba-mais",
            S31a => "s31a-spotify-requisitos",
            S31b => "s31b-spotify-chave-qr",
            S31c => "s31c-spotify-chave-teclado",
            S31d => "s31d-spotify-baixando",
            S31e => "s31e-spotify-pronto",
            S31f => "s31f-spotify-termos",
            S34a => "s34a-spotify-sem-premium",
            S34b => "s34b-spotify-chave-invalida",
            S32a => "s32a-spotify-aguardando",
            S32b => "s32b-spotify-tocando",
            S32c => "s32c-spotify-renomear",
            S34c => "s34c-spotify-renovando",
            S34d => "s34d-spotify-sem-rede",
            S34e => "s34e-spotify-outro-aparelho",
            S33a => "s33a-spotify-playlists",
            S33b => "s33b-spotify-curtidas",
            S33c => "s33c-spotify-busca",
            S33d => "s33d-spotify-conectar-biblioteca",
            S33e => "s33e-spotify-artista",
            S33f => "s33f-spotify-album",
            S33g => "s33g-spotify-biblioteca-playlists",
            S33h => "s33h-spotify-albuns",
            S33i => "s33i-spotify-artistas",
            S33j => "s33j-spotify-recentes",
            S33k => "s33k-spotify-playlist-seguida",
            S33l => "s33l-spotify-playlist",
            S33m => "s33m-spotify-conectar-aguardando",
            S33n => "s33n-spotify-conectar-sem-rede",
            // Arquivos: the mock-ups' files carry the code alone.
            S40a | S40b | S40c | S40d | S40e | S40f | S40g | S40h | S40i | S40j | S40k | S40l
            | S40m | S40n | S40o | S40q => self.code(),
        }
    }

    /// The video player's screens (S09a-S09i).
    /// IPTV's screen, whichever view it shows.
    pub fn iptv(self) -> bool {
        use ScreenId::*;
        matches!(
            self,
            S12a | S12b | S12c | S12d | S12e | S12f | S12g | S12h | S12i | S12j | S12k | S12l
        )
    }

    /// Rádio Online, whichever tab it shows.
    pub fn radio(self) -> bool {
        matches!(self, ScreenId::S11a | ScreenId::S11b | ScreenId::S11c)
    }

    /// Arquivos' screens (S40a-S40q), captured at 480x320 too.
    pub fn arquivos(self) -> bool {
        self.code().starts_with("s40")
    }

    pub fn video(self) -> bool {
        use ScreenId::*;
        matches!(
            self,
            S09a | S09b | S09c | S09d | S09e | S09f | S09g | S09h | S09i
        )
    }

    /// `s07a`, `S07A` or a mock-up slug.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|id| text == id.code() || text == id.slug())
    }
}

/// A footer hint's button (`maquetes/lib.js`, `glyph`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hint {
    A,
    B,
    X,
    Y,
    L1,
    R1,
    L1R1,
    L2R2,
    /// ← →
    LR,
    /// ↑ ↓
    UD,
    /// → alone (a channel's guide, S04).
    Right,
    DPad,
    L2,
    R2,
    /// L3 + R3 (the mini-player, S04).
    L3R3,
    Start,
    Select,
}

/// L2 and R2: not launcher actions (`archr_ui`'s `Button` has none), read
/// by the app from the pad itself (F039, moving in the queue).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trigger {
    L2,
    R2,
}

pub enum Nav {
    Stay,
    Push(ScreenId),
    Pop,
    Replace(ScreenId),
    Exit,
}

pub trait Screen {
    fn id(&self) -> ScreenId;
    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav;
    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String>;
    /// Footer hints: the button and its label key (`maquetes/controls.js`).
    fn hints(&self) -> &'static [(Hint, &'static str)];
    /// Redraw only when true (or while animating).
    fn dirty(&self) -> bool;
    /// Something changed outside the screen (daemon state, theme): draw again.
    fn touch(&mut self) {}
    /// The daemon's state changed (`cx.now_playing`, the queue): a screen
    /// that shows it decides whether that changes what it draws.
    fn playback(&mut self, _cx: &Cx) {
        self.touch();
    }
    /// Background work the screen shows when done (lists being fetched):
    /// captures wait for it, polling.
    fn loading(&self) -> bool {
        false
    }
    /// When the screen wants to be looked at again with no input (a redraw
    /// put off); `dirty` turns true then.
    fn wake_at(&self) -> Option<std::time::Instant> {
        None
    }
    /// Once a loop, on the top screen: takes the results of background
    /// work it started (a lookup on [`crate::net::Jobs`]), which may show
    /// a toast or change saved data, or move to another screen (a radio
    /// station that turns out to carry video).
    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        Nav::Stay
    }
    /// L2 or R2 pressed.
    fn trigger(&mut self, _t: Trigger, _cx: &mut Cx) -> Nav {
        Nav::Stay
    }
    /// L2 or R2 let go (the editor, S40h, extends its selection while one
    /// is held).
    fn trigger_up(&mut self, _t: Trigger, _cx: &mut Cx) {}
    /// A physical keyboard's typing goes to [`Screen::text`] instead of
    /// being read as buttons (the editor, S40h: its arrows move the caret,
    /// they are not the D-pad).
    fn wants_text(&self) -> bool {
        false
    }
    /// A physical keyboard's key ([`archr_ui::input::text_event`]), for a
    /// screen that [`Screen::wants_text`].
    fn text(&mut self, _k: archr_ui::keyboard::TextKey, _cx: &mut Cx) -> Nav {
        Nav::Stay
    }
    /// The video player's screens (S09): what they draw goes to the
    /// controls layer above mpv's window. `Some(shown)` once their timers
    /// ran at `now` (auto-hide); None for every other screen.
    fn layer(&mut self, _cx: &Cx, _now: std::time::Instant) -> Option<bool> {
        None
    }
}

/// Most screens open at once. A push on a full stack replaces the top, so
/// the root and the way back to it stay.
pub const MAX_DEPTH: usize = 8;

/// Builds the screen of an id (the app's `screens::build`, or a test's).
pub type Build<'a> = dyn FnMut(ScreenId, &mut Cx) -> Box<dyn Screen> + 'a;

pub struct Stack {
    screens: Vec<Box<dyn Screen>>,
}

impl Stack {
    pub fn new(root: Box<dyn Screen>) -> Self {
        let mut screens = Vec::with_capacity(MAX_DEPTH);
        screens.push(root);
        Stack { screens }
    }

    pub fn depth(&self) -> usize {
        self.screens.len()
    }

    pub fn top(&mut self) -> &mut dyn Screen {
        self.screens
            .last_mut()
            .expect("the root never leaves")
            .as_mut()
    }

    pub fn top_id(&self) -> ScreenId {
        self.screens.last().expect("the root never leaves").id()
    }

    /// A video screen is open (at the top or under another screen): what
    /// the app draws goes to the layer above mpv's window.
    pub fn over_video(&self) -> bool {
        self.screens.iter().any(|s| s.id().video())
    }

    /// Leaves the video (its playback ended or failed, the daemon went
    /// away): every screen down to the one it was opened from. The root
    /// stays.
    pub fn leave_video(&mut self) {
        let Some(at) = self.screens.iter().position(|s| s.id().video()) else {
            return;
        };
        while self.screens.len() > at.max(1) {
            self.screens.pop();
        }
        self.top().touch();
    }

    /// A button for the top screen; false when the app should exit.
    pub fn input(&mut self, b: Button, cx: &mut Cx, build: &mut Build<'_>) -> bool {
        let nav = self.top().input(b, cx);
        self.apply(nav, cx, build)
    }

    /// The top screen's background work ([`Screen::poll`]); false when the
    /// app should exit.
    pub fn poll(&mut self, cx: &mut Cx, build: &mut Build<'_>) -> bool {
        let nav = self.top().poll(cx);
        self.apply(nav, cx, build)
    }

    /// L2 or R2 for the top screen; false when the app should exit.
    pub fn trigger(&mut self, t: Trigger, cx: &mut Cx, build: &mut Build<'_>) -> bool {
        let nav = self.top().trigger(t, cx);
        self.apply(nav, cx, build)
    }

    /// L2 or R2 let go, for the top screen.
    pub fn trigger_up(&mut self, t: Trigger, cx: &mut Cx) {
        self.top().trigger_up(t, cx);
    }

    /// A physical keyboard's key for the top screen; false when the app
    /// should exit.
    pub fn text(
        &mut self,
        k: archr_ui::keyboard::TextKey,
        cx: &mut Cx,
        build: &mut Build<'_>,
    ) -> bool {
        let nav = self.top().text(k, cx);
        self.apply(nav, cx, build)
    }

    /// Carries out `nav`; false when the app should exit (B on the root, Exit).
    pub fn apply(&mut self, nav: Nav, cx: &mut Cx, build: &mut Build<'_>) -> bool {
        match nav {
            Nav::Stay => {}
            Nav::Push(id) => {
                let screen = build(id, cx);
                if self.screens.len() >= MAX_DEPTH {
                    self.screens.pop();
                }
                self.screens.push(screen);
            }
            Nav::Replace(id) => {
                let screen = build(id, cx);
                self.screens.pop();
                self.screens.push(screen);
            }
            Nav::Pop => {
                if self.screens.len() == 1 {
                    return false;
                }
                self.screens.pop();
                self.top().touch();
            }
            Nav::Exit => return false,
        }
        let n = self.screens.len();
        cx.under = (n > 1).then(|| self.screens[n - 2].id());
        true
    }
}
