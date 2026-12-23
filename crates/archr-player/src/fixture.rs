//! The mock-ups' library for the captures (`--capture`, tests/captures.rs,
//! tools/arch-player/compare.sh): the songs, albums, videos and folders of
//! `docs/arch-player/maquetes/screens/media.js`, laid out under a temporary
//! root as the console has them (`/storage/roms/...`), with covers drawn
//! from the mock-ups' abstract art (`lib.js`, ART: no real covers).
use crate::app::Cx;
use crate::daemon::DaemonLink;
use crate::library::favorites::Favorites;
use crate::library::{kind_of, Entry, Index, LibraryHandle};
use crate::nav::{Button, ScreenId};
use crate::screens::Open;
use archr_player_proto::{AudioInfo, Event, Item, Kind, Snapshot};
use std::path::{Path, PathBuf};

/// `lib.js` ART: base, figure and third colour, and the figure.
#[derive(Clone, Copy)]
enum Art {
    Sun,
    Rings,
    Stripes,
    Duo,
    Film,
    Scene,
    Space,
}

fn art(key: &str) -> ([u32; 3], Art) {
    use Art::*;
    match key {
        "elis" => ([0x0E3B43, 0xF2C14E, 0x1F7A8C], Sun),
        "clube" => ([0x3B2A1E, 0xD98E04, 0x8C3B1F], Rings),
        "transa" => ([0x101820, 0xE8E1D1, 0xC0392B], Stripes),
        "portas" => ([0x2B1055, 0xFF6FB5, 0x7597DE], Duo),
        "caju" => ([0x5B1A0E, 0xFF8C42, 0xFFD166], Sun),
        "tabua" => ([0x06402B, 0x2ECC71, 0xF4D03F], Rings),
        "construcao" => ([0x1C1C1C, 0xB0B0B0, 0xE74C3C], Stripes),
        "refazenda" => ([0x3E6B48, 0xF6E7B0, 0x9BC53D], Duo),
        "fatal" => ([0x2E0F1F, 0xE84A5F, 0xFECEAB], Sun),
        "luz" => ([0x0B132B, 0x5BC0BE, 0xF7B801], Duo),
        "racional" => ([0x120D31, 0xFFD23F, 0x3BCEAC], Rings),
        "milcoisas" => ([0x283618, 0xDDA15E, 0xFEFAE0], Stripes),
        "baiana" => ([0x3D0C02, 0xF0A202, 0xD81E5B], Stripes),
        "anavitoria" => ([0x4A3B52, 0xF2D7EE, 0xA5668B], Sun),
        "ceu" => ([0x0D1B2A, 0xE0A458, 0x778DA9], Rings),
        "peixe" => ([0x03256C, 0x2541B2, 0x7EC8E3], Duo),
        "nosferatu" => ([0x0B0B0B, 0x5C5C5C, 0xC9C9C9], Film),
        "metropolis" => ([0x1A1405, 0xC9A227, 0x4D3B0A], Film),
        "general" => ([0x1E1E1E, 0x8C8C8C, 0xE0D6C2], Film),
        "kid" => ([0x151515, 0xA0A0A0, 0xF0EAD6], Film),
        "flash" => ([0x06142E, 0xE94560, 0x1B98E0], Film),
        "charade" => ([0x3A0CA3, 0xF72585, 0x4CC9F0], Film),
        "serra" => ([0x0B3D2E, 0x6BBF59, 0xF4E285], Scene),
        "praia" => ([0x03396C, 0xF9C74F, 0x6497B1], Scene),
        "show" => ([0x10002B, 0xE0AAFF, 0x7B2CBF], Scene),
        "aula" => ([0x1D3557, 0xF1FAEE, 0xE63946], Scene),
        "nasa" => ([0x000814, 0x003566, 0xFFC300], Space),
        _ => ([0x0E3B43, 0xF2C14E, 0x1F7A8C], Sun),
    }
}

fn rgb(c: u32) -> [f32; 3] {
    [
        ((c >> 16) & 0xFF) as f32,
        ((c >> 8) & 0xFF) as f32,
        (c & 0xFF) as f32,
    ]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0., 1.);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// A soft disc: 1 inside `r`, fading over `soft`.
fn disc(x: f32, y: f32, cx: f32, cy: f32, r: f32, soft: f32) -> f32 {
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
    (1. - (d - r) / soft.max(1e-3)).clamp(0., 1.)
}

/// One cover, `w`x`h`, in the manner of `lib.js` `artBg`.
pub(crate) fn paint(key: &str, w: u32, h: u32) -> image::RgbaImage {
    let ([b, f, t], kind) = art(key);
    let (b, f, t) = (rgb(b), rgb(f), rgb(t));
    image::RgbaImage::from_fn(w, h, |px, py| {
        let (x, y) = (px as f32 / w as f32, py as f32 / h as f32);
        let aspect = w as f32 / h as f32;
        let c = match kind {
            Art::Sun => {
                let base = mix(b, mix(b, t, 0.6), (x * 0.3 + y) / 1.3);
                let glow = disc(x, y, 0.2, 1.0, 0.1, 0.6) * 0.8;
                let base = mix(base, t, glow);
                mix(base, f, disc(x * aspect, y, 0.5 * aspect, 0.46, 0.19, 0.01))
            }
            Art::Rings => {
                let d = ((x - 0.7).powi(2) + (y - 0.3).powi(2)).sqrt();
                let base = mix(t, b, d / 0.75);
                let ring = ((d / 0.12).fract() < 0.5) as u8 as f32;
                mix(base, f, ring * 0.8)
            }
            Art::Stripes => {
                let base = mix(b, mix(b, f, 0.33), ((x + y) / 2. - 0.55).max(0.) * 2.);
                let band = ((y / 0.16).fract() < 0.5) as u8 as f32 * 0.13;
                let base = mix(base, f, band);
                if (0.58..0.64).contains(&x) {
                    t
                } else {
                    base
                }
            }
            Art::Duo => {
                let base = mix(b, f, disc(x, y, 0.28, 0.30, 0.0, 0.42));
                mix(base, t, disc(x, y, 0.78, 0.76, 0.0, 0.49))
            }
            Art::Film => {
                let base = mix(mix(b, f, 0.33), b, y / 0.7);
                let base = mix(base, t, disc(x * aspect, y, 0.5 * aspect, 0.34, 0.14, 0.01));
                mix(base, [0., 0., 0.], ((y - 0.55) / 0.45).max(0.) * 0.9)
            }
            Art::Scene => {
                let base = if y < 0.5 {
                    mix(mix(b, [0., 0., 0.], 0.4), mix(b, f, 0.4), y * 2.)
                } else {
                    mix(mix(b, f, 0.6), b, (y - 0.5) * 2.)
                };
                mix(base, t, disc(x * aspect, y, 0.72 * aspect, 0.3, 0.0, 0.2))
            }
            Art::Space => {
                // A planet rising at the bottom left, a gold star, two
                // white ones (`space`).
                let ax = x * aspect;
                let base = mix(b, f, disc(ax, y, 0.3 * aspect, 1.2, 0.45 * aspect, 0.004));
                let base = mix(base, t, disc(ax, y, 0.8 * aspect, 0.2, 0.012, 0.02) * 0.55);
                let white = [255., 255., 255.];
                let base = mix(base, white, disc(ax, y, 0.2 * aspect, 0.3, 0.006, 0.004));
                mix(base, white, disc(ax, y, 0.6 * aspect, 0.5, 0.005, 0.004))
            }
        };
        image::Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255])
    })
}

/// `media.js` SONGS: art, title, artist, length, album, folder under music.
const SONGS: [(&str, &str, &str, u32, &str, &str); 11] = [
    (
        "elis",
        "Águas de Março",
        "Elis Regina",
        212,
        "Elis & Tom",
        "MPB",
    ),
    (
        "clube",
        "Cais",
        "Milton e Lô",
        185,
        "Clube",
        "MPB/Clube da Esquina (1972)",
    ),
    (
        "transa",
        "Nine Out of Ten",
        "Caetano Veloso",
        292,
        "Transa",
        "Caetano Veloso",
    ),
    (
        "portas",
        "Calma",
        "Marisa Monte",
        221,
        "Portas",
        "Marisa Monte",
    ),
    ("caju", "Caju", "Liniker", 316, "Caju", "Liniker"),
    (
        "tabua",
        "Os Alquimistas Estão Chegando",
        "Jorge Ben Jor",
        171,
        "A Tábua",
        "Jorge Ben Jor",
    ),
    (
        "refazenda",
        "Refazenda",
        "Gilberto Gil",
        202,
        "Refazenda",
        "Gilberto Gil",
    ),
    ("luz", "Sina", "Djavan", 252, "Luz", "Djavan"),
    (
        "fatal",
        "Vapor Barato",
        "Gal Costa",
        403,
        "Fa-Tal",
        "Gal Costa",
    ),
    (
        "racional",
        "Imunização Racional",
        "Tim Maia",
        237,
        "Racional",
        "Tim Maia",
    ),
    (
        "milcoisas",
        "Realmente Lindo",
        "Tim Bernardes",
        226,
        "Mil Coisas",
        "Tim Bernardes",
    ),
];

/// S07e's album: its other tracks (Cais, track 2, is in SONGS).
const CLUBE: [(u16, &str, u32); 9] = [
    (1, "Tudo Que Você Podia Ser", 177),
    (3, "O Trem Azul", 241),
    (4, "Saídas e Bandeiras nº 1", 47),
    (5, "Nuvem Cigana", 183),
    (6, "Cravo e Canela", 152),
    (7, "Dos Cruces", 240),
    (8, "Um Girassol da Cor de Seu Cabelo", 252),
    (9, "San Vicente", 169),
    (10, "Estrelas", 28),
];

/// The albums of S07d not in SONGS: art, album, artist.
const ALBUMS: [(&str, &str, &str); 4] = [
    ("construcao", "Construção", "Chico Buarque"),
    ("baiana", "OxeAxeExu", "BaianaSystem"),
    ("anavitoria", "Cor", "Anavitória"),
    ("ceu", "Vagarosa", "Céu"),
];

/// S07b's videos: art, title, length.
const VIDEOS: [(&str, &str, u32); 9] = [
    ("serra", "Trilha Serra do Cipó", 2139),
    ("praia", "Praia de Trancoso", 492),
    ("show", "Show em Ouro Preto", 4360),
    ("aula", "Aula de violão 03", 1325),
    ("metropolis", "Metropolis (1927)", 8880),
    ("kid", "O Garoto (1921)", 4092),
    ("charade", "Charada (1963)", 6780),
    ("general", "A General (1926)", 4680),
    ("nosferatu", "Nosferatu (1922)", 5640),
];

/// The mock-ups' library on disk; removed when dropped.
pub struct Mockups {
    pub root: PathBuf,
    pub index: Index,
    pub favorites: Favorites,
    playing: PathBuf,
    /// S08b's song, with its `.lrc` (not in the library: it would add an
    /// artist to S07c).
    peixe: PathBuf,
    /// S17's: the same song, its `.lrc` holding the mock-up's line.
    saver: PathBuf,
}

/// S08c's queue: the artists as `media.js` SONGS writes them.
const QUEUE_ARTISTS: [&str; 9] = [
    "Elis Regina e Tom Jobim",
    "Milton Nascimento e Lô Borges",
    "Caetano Veloso",
    "Marisa Monte",
    "Liniker",
    "Jorge Ben Jor",
    "Gilberto Gil",
    "Djavan",
    "Gal Costa",
];

/// S08b's lyrics (`media.js`, s08b-letras), the third line playing at 1:02.
const PEIXE_LRC: &str = "[ti:Peixe Vivo]
[00:40.00]Como pode o peixe vivo
[00:48.00]viver fora da água fria?
[00:58.00]Como poderei viver
[01:06.00]sem a tua, sem a tua,
[01:12.00]sem a tua companhia?
";

/// S17's lyrics (`media.js`, s17-protetor): the mock-up's line at 1:02.
const SAVER_LRC: &str = "[ti:Peixe Vivo]
[00:40.00]Como pode o peixe vivo viver fora da água fria?
[00:58.00]Como poderei viver sem a tua companhia?
[01:12.00]Os pastores desta aldeia já me fazem zombaria
";

/// Arquivos' tree under the fixture's root (its screens' `Cx::root`).
const ARQUIVOS_ROOT: &str = "arquivos";

/// Cuphead's start script as the editor's mock-up shows it (S40h).
const ARQUIVOS_SCRIPT: &str = r#"#!/bin/bash
# Cuphead (PortMaster)

XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"

if [ -d "/opt/system/Tools/PortMaster/" ]; then
  controlfolder="/opt/system/Tools/PortMaster"
elif [ -d "/opt/tools/PortMaster/" ]; then
  controlfolder="/opt/tools/PortMaster"
else
  controlfolder="$XDG_DATA_HOME/PortMaster"
fi

source $controlfolder/control.txt
GAMEDIR="/$directory/ports/cuphead"
cd "$GAMEDIR"
> "$GAMEDIR/log.txt" && exec > >(tee "$GAMEDIR/log.txt") 2>&1

export LD_LIBRARY_PATH="$GAMEDIR/libs:$LD_LIBRARY_PATH"
$GPTOKEYB "Cuphead" &
./Cuphead
"#;

fn io(e: std::io::Error) -> String {
    e.to_string()
}

/// A file of `len` bytes (sparse: nothing is written).
/// S16d's list: the mock-up's six stations in an `.m3u` of `len` bytes (the
/// size S16a shows), padded with a comment.
fn list_file(path: &Path, len: u64) -> Result<(), String> {
    let mut text = String::from("#EXTM3U\n");
    for (name, url) in [
        ("Antena 1", "http://radio.example/antena1"),
        ("Rádio Inconfidência", "http://radio.example/inconfidencia"),
        ("Rádio Câmara", "http://radio.example/camara"),
        ("Rádio USP", "http://radio.example/usp"),
        ("Cultura Brasil", "http://radio.example/cultura"),
        ("Rádio Nacional", "http://radio.example/nacional"),
    ] {
        text.push_str(&format!("#EXTINF:-1,{name}\n{url}\n"));
    }
    text.push('#');
    let pad = (len as usize).saturating_sub(text.len() + 1);
    text.push_str(&" ".repeat(pad));
    text.push('\n');
    std::fs::write(path, text).map_err(io)
}

fn sized(path: &Path, len: u64) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    std::fs::File::create(path)
        .and_then(|f| f.set_len(len))
        .map_err(io)
}

/// The start of a FLAC file: the marker and its STREAMINFO block (the last
/// metadata block), for `rate` Hz, `channels`, `bits` per sample and
/// `samples` per channel. What follows it is not read for the properties.
pub fn flac_header(rate: u32, channels: u8, bits: u8, samples: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(42);
    out.extend_from_slice(b"fLaC");
    // Last block, type 0 (STREAMINFO), 34 bytes.
    out.extend_from_slice(&[0x80, 0, 0, 34]);
    // Block sizes 4096..4096, frame sizes unknown.
    out.extend_from_slice(&[0x10, 0x00, 0x10, 0x00, 0, 0, 0, 0, 0, 0]);
    let packed: u64 = (u64::from(rate) & 0xF_FFFF) << 44
        | (u64::from(channels.clamp(1, 8)) - 1) << 41
        | (u64::from(bits.clamp(4, 32)) - 1) << 36
        | (samples & 0xF_FFFF_FFFF);
    out.extend_from_slice(&packed.to_be_bytes());
    // The MD5 of the audio: unknown.
    out.extend_from_slice(&[0; 16]);
    out
}

/// Writes a 16-bit stereo 44,1 kHz [`flac_header`] at the start of the
/// (sparse) file at `path`, its size kept.
fn flac_start(path: &Path, samples: u64) -> Result<(), String> {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|mut f| f.write_all(&flac_header(44_100, 2, 16, samples)))
        .map_err(io)
}

fn cover(path: &Path, key: &str, w: u32, h: u32) -> Result<(), String> {
    paint(key, w, h).save(path).map_err(|e| e.to_string())
}

fn entry(
    path: PathBuf,
    title: &str,
    artist: &str,
    album: &str,
    track: Option<u16>,
    secs: u32,
) -> Entry {
    Entry {
        kind: kind_of(&path).expect("fixture media"),
        size: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
        path,
        mtime: 0,
        title: title.into(),
        artist: (!artist.is_empty()).then(|| artist.into()),
        album: (!album.is_empty()).then(|| album.into()),
        track,
        genre: None,
        year: None,
        duration: Some(secs),
        has_picture: false,
        has_lyrics: false,
    }
}

/// The name typed on S21c's keyboard, a list [`PLAYLISTS`] already has.
pub const TAKEN_PLAYLIST: &str = PLAYLISTS[0].0;

/// S21's lists (`tools.js`, s21-playlists), newest first: name, songs of
/// SONGS at the start (the mosaic), songs in all, length in seconds.
const PLAYLISTS: [(&str, &[usize], usize, u32); 4] = [
    ("Domingo no parque", &[0, 1, 5, 6], 18, 3840),
    ("Viagem para Ouro Preto", &[2, 3, 7, 8], 32, 7800),
    ("Para estudar", &[4, 9, 10], 24, 5880),
    ("Samba de sábado", &[7, 9], 15, 3120),
];

/// S11's stations (`online.js`, STATIONS): name, city, genre, codec,
/// kbit/s. Their logos are the lettered tiles (no remote fetch).
const STATIONS: [(&str, &str, &str, &str, u32); 9] = [
    ("Antena 1", "São Paulo", "Pop adulto", "MP3", 128),
    ("Rádio Câmara", "Brasília", "Notícias e MPB", "MP3", 64),
    ("Rádio Inconfidência", "Belo Horizonte", "MPB", "AAC", 64),
    ("Rádio Nacional", "Rio de Janeiro", "Variedades", "MP3", 96),
    ("Rádio USP", "São Paulo", "Cultura", "MP3", 128),
    ("MPB FM", "Rio de Janeiro", "MPB", "AAC", 48),
    ("Cultura Brasil", "São Paulo", "MPB", "MP3", 128),
    ("Rádio Senado", "Brasília", "Notícias", "MP3", 64),
    ("BandNews FM", "São Paulo", "Notícias", "AAC", 64),
];
/// S11c's results for "mpb" (`online.js`, s11c-radio-busca).
const MPB_RESULTS: [(&str, &str, &str, &str, u32); 4] = [
    STATIONS[5],
    STATIONS[6],
    STATIONS[2],
    ("Rádio MPB Brasil", "Curitiba", "MPB", "MP3", 128),
];

/// A station's stream in the captures (never played).
fn station_url(name: &str) -> String {
    let slug: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    format!("https://radio.example.com/{slug}")
}

/// The directory's answer for `stations` (the city as the country, the
/// genre as the tags: the rows read as the mock-up's).
fn stations_json(stations: &[(&str, &str, &str, &str, u32)]) -> Vec<u8> {
    let list: Vec<serde_json::Value> = stations
        .iter()
        .map(|(name, city, genre, codec, kbps)| {
            serde_json::json!({
                "name": name,
                "url": station_url(name),
                "country": city,
                "tags": genre,
                "codec": codec,
                "bitrate": kbps,
            })
        })
        .collect();
    serde_json::to_vec(&list).unwrap_or_default()
}

/// The Radio Browser directory of the captures: every station list asked
/// is `body`; nothing else answers.
struct Directory {
    body: Vec<u8>,
}

impl archr_scraper::Http for Directory {
    fn get(
        &self,
        url: &str,
        _limit: u64,
        _cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<archr_scraper::Response, archr_scraper::NetError> {
        if url.contains("/json/stations/") {
            Ok(archr_scraper::Response {
                status: 200,
                body: self.body.clone(),
            })
        } else {
            Err(archr_scraper::NetError::Failed)
        }
    }
}

/// S12's group of the mock-ups (`online.js`, CH) and a ninth channel
/// (s12a counts 9); their guide at 14:32 (`s12c`, minutes from 14:00).
const IPTV_NEWS: [(&str, &[(&str, i64, i64)]); 9] = [
    (
        "TV Câmara",
        &[("Plenário ao vivo", 0, 120), ("Câmara Hoje", 120, 180)],
    ),
    (
        "TV Cultura",
        &[("Cartão Verde", 0, 60), ("Roda Viva", 60, 120)],
    ),
    (
        "France 24",
        &[
            ("The World This Week", 0, 60),
            ("News", 60, 90),
            ("Focus", 90, 120),
        ],
    ),
    (
        "France 24 FR",
        &[("Le Journal", 0, 45), ("Le Débat", 45, 90)],
    ),
    (
        "DW English",
        &[
            ("DW News", 0, 30),
            ("Focus on Europe", 30, 90),
            ("DW News", 90, 120),
        ],
    ),
    (
        "NASA TV",
        &[("ISS Live", 0, 120), ("Space Station Briefing", 120, 180)],
    ),
    (
        "TV Senado",
        &[
            ("Sessão Deliberativa", 0, 180),
            ("Senado Notícias", 180, 240),
        ],
    ),
    (
        "TV Brasil",
        &[("Repórter Brasil", -30, 60), ("Sem Censura", 60, 120)],
    ),
    ("Agência Brasil", &[("Boletim", 0, 60)]),
];
/// The other groups of s12a, smaller than Notícias in its order (the
/// groups are listed by size, F092).
const IPTV_GROUPS: [(&str, usize); 5] = [
    ("Legislativo", 6),
    ("Educação", 5),
    ("Ciência", 4),
    ("Cultura", 3),
    ("Internacional", 2),
];
/// S12f's lists: two addresses (their channel counts) and a file.
const IPTV_ADDRESSES: [(&str, &str, usize); 2] = [
    (
        "Canais do Brasil",
        "https://iptv-org.github.io/iptv/subdivisions/br-sp.m3u",
        182,
    ),
    (
        "Notícias internacionais",
        "https://iptv-org.github.io/iptv/categories/news.m3u",
        64,
    ),
];

/// A channel's stream in the captures (never played).
pub fn channel_url(name: &str) -> String {
    format!("https://tv.example.com/{}.m3u8", slug(name))
}

fn slug(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// 8 December 2026 at `h:m` on the console's clock (its time zone), and
/// that zone's offset in seconds.
pub fn local_moment(h: i64, m: i64) -> (std::time::SystemTime, i64) {
    // 2026-12-08 00:00 UTC.
    let wall = 1_796_688_000 + h * 3600 + m * 60;
    let off = archr_ui::status::local_time(wall.max(0) as u64).map_or(0, |tm| tm.tm_gmtoff);
    let unix = (wall - off).max(0) as u64;
    (
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(unix),
        off,
    )
}

/// The built-in list of the captures: Notícias, then the other groups.
fn iptv_builtin() -> String {
    let mut text = String::from("#EXTM3U\n");
    for (name, _) in IPTV_NEWS {
        text.push_str(&format!(
            "#EXTINF:-1 tvg-id=\"{}\" group-title=\"Notícias\",{name}\n{}\n",
            slug(name),
            channel_url(name)
        ));
    }
    for (group, n) in IPTV_GROUPS {
        for i in 1..=n {
            let name = format!("{group} {i}");
            text.push_str(&format!(
                "#EXTINF:-1 group-title=\"{group}\",{name}\n{}\n",
                channel_url(&name)
            ));
        }
    }
    text
}

/// The guide of the captures (XMLTV, the console's own offset).
fn iptv_guide() -> Vec<u8> {
    let (_, off) = local_moment(14, 0);
    let sign = if off < 0 { '-' } else { '+' };
    let zone = format!("{sign}{:02}{:02}", off.abs() / 3600, off.abs() % 3600 / 60);
    let at = |min: i64| {
        let t = 14 * 60 + min;
        format!("20261208{:02}{:02}00 {zone}", t / 60, t % 60)
    };
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tv>\n");
    for (name, _) in IPTV_NEWS {
        xml.push_str(&format!(
            "<channel id=\"{}\"><display-name>{name}</display-name></channel>\n",
            slug(name)
        ));
    }
    for (name, progs) in IPTV_NEWS {
        for (title, a, b) in progs.iter() {
            xml.push_str(&format!(
                "<programme channel=\"{}\" start=\"{}\" stop=\"{}\"><title>{title}</title></programme>\n",
                slug(name),
                at(*a),
                at(*b)
            ));
        }
    }
    xml.push_str("</tv>\n");
    xml.into_bytes()
}

/// A list of `n` channels named after `label`.
fn iptv_list(label: &str, n: usize) -> Vec<u8> {
    let mut text = String::from("#EXTM3U\n");
    for i in 1..=n {
        let name = format!("{label} {i}");
        text.push_str(&format!(
            "#EXTINF:-1 group-title=\"{label}\",{name}\n{}\n",
            channel_url(&name)
        ));
    }
    text.into_bytes()
}

/// S12d's shelf (`online.js`, s12d-iptv-filmes): the poster's art, the
/// title, the year, the first genre and the length (Metropolis: the
/// hero's "1927 · Ficção científica · 2 h 28 min").
const VOD_MOVIES: [(&str, &str, u16, &str, u32); 6] = [
    ("metropolis", "Metropolis", 1927, "scifi", 8880),
    ("nosferatu", "Nosferatu", 1922, "horror", 5640),
    ("general", "A General", 1926, "comedy", 4740),
    ("kid", "O Garoto", 1921, "comedy", 4080),
    ("charade", "Charada", 1963, "mystery", 6780),
    ("nasa", "Plano 9", 1959, "scifi", 4740),
];
/// S12e's chapters (s12e-iptv-episodios's eight, then five more) and
/// their lengths in seconds.
const VOD_CHAPTERS: [(&str, u32); 13] = [
    ("O Planeta do Perigo", 1200),
    ("O Túnel do Terror", 1140),
    ("Capturado pelos Homens-Tubarão", 1080),
    ("Batalha no Mar", 1140),
    ("A Besta Terrível", 1140),
    ("A Onda de Destruição", 1080),
    ("No Fogo", 1140),
    ("A Torre da Tortura", 1080),
    ("Combate Mortal", 1140),
    ("O Perigo Invisível", 1080),
    ("Nas Garras do Tigron", 1140),
    ("Presos na Torre", 1080),
    ("De Volta à Terra", 1200),
];
/// The series of S12e (its poster's art is "flash").
const VOD_SERIES: &str = "fx-flash";

/// A chapter's file in the captures.
pub fn chapter_url(n: usize) -> String {
    format!("https://archive.org/download/{VOD_SERIES}/FlashGordon_ch{n:02}.mp4")
}

/// The catalogue file of the captures.
fn vod_catalog() -> String {
    let mut text = String::new();
    for (key, title, year, genre, _) in VOD_MOVIES {
        text.push_str(&format!(
            "[[movie]]\nid = \"fx-{key}\"\ntitle = \"{title}\"\nyear = {year}\ngenres = [\"{genre}\"]\nhighlight = true\n\n"
        ));
    }
    text.push_str(&format!(
        "[[series]]\nid = \"{VOD_SERIES}\"\ntitle = \"Flash Gordon\"\nyear = 1936\ngenres = [\"adventure\"]\nhighlight = true\n"
    ));
    text
}

/// The archive's search as the captures see it: every item public domain.
fn vod_search(series: bool) -> Vec<u8> {
    let pd = "http://creativecommons.org/publicdomain/mark/1.0/";
    let docs: Vec<serde_json::Value> = if series {
        vec![
            serde_json::json!({"identifier": VOD_SERIES, "title": "Flash Gordon", "licenseurl": pd}),
        ]
    } else {
        VOD_MOVIES
            .iter()
            .map(|(key, title, _, _, secs)| {
                serde_json::json!({
                    "identifier": format!("fx-{key}"),
                    "title": title,
                    "runtime": format!("{}:{:02}:00", secs / 3600, secs % 3600 / 60),
                    "licenseurl": pd,
                })
            })
            .collect()
    };
    serde_json::json!({"response": {"docs": docs}})
        .to_string()
        .into_bytes()
}

/// S12e's series: one MP4 per chapter.
fn vod_serial() -> Vec<u8> {
    let files: Vec<serde_json::Value> = VOD_CHAPTERS
        .iter()
        .enumerate()
        .map(|(i, (title, secs))| {
            serde_json::json!({
                "name": format!("FlashGordon_ch{:02}.mp4", i + 1),
                "source": "original",
                "format": "h.264",
                "height": "480",
                "length": secs.to_string(),
                "title": title,
            })
        })
        .collect();
    serde_json::json!({"metadata": {"identifier": VOD_SERIES}, "files": files})
        .to_string()
        .into_bytes()
}

/// A painted poster (2:3) as PNG.
fn poster_png(key: &str) -> Vec<u8> {
    use image::ImageEncoder;
    let img = paint(key, 320, 480);
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new(&mut out);
    if enc
        .write_image(img.as_raw(), 320, 480, image::ExtendedColorType::Rgba8)
        .is_err()
    {
        return Vec::new();
    }
    out
}

/// The network of IPTV's captures: KPlayer's first guide, the user's
/// two addresses and the archive's search, items and posters of the
/// movies and series answer; nothing else does (no iptv-org list).
struct IptvNet {
    guide: Vec<u8>,
}

impl archr_scraper::Http for IptvNet {
    fn get(
        &self,
        url: &str,
        _limit: u64,
        _cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<archr_scraper::Response, archr_scraper::NetError> {
        let body = if url == crate::iptv::epg::EPG_BR_URLS[0] {
            self.guide.clone()
        } else if let Some((label, _, n)) = IPTV_ADDRESSES.iter().find(|a| a.1 == url) {
            iptv_list(label, *n)
        } else if url.contains("archive.org/advancedsearch.php") {
            vod_search(url.contains(VOD_SERIES))
        } else if url.ends_with(&format!("/metadata/{VOD_SERIES}")) {
            vod_serial()
        } else if let Some(id) = url.strip_prefix("https://archive.org/services/img/fx-") {
            poster_png(id)
        } else {
            return Err(archr_scraper::NetError::Failed);
        };
        Ok(archr_scraper::Response { status: 200, body })
    }
}

/// S13's list (`online.js`, NEWS): the picture's key, the title, who and
/// how long ago in minutes, whether there is a video, the red tag.
const NEWS: [(&str, &str, &str, u64, bool, bool); 6] = [
    (
        "aula",
        "Inmet prevê chuva forte no Sudeste até quarta-feira",
        "Agência Brasil",
        12,
        false,
        true,
    ),
    (
        "nasa",
        "Missão Artemis III conclui teste do módulo de pouso",
        "Agência Brasil",
        35,
        true,
        false,
    ),
    (
        "show",
        "Festival de inverno de Ouro Preto divulga programação",
        "Agência Minas",
        60,
        false,
        false,
    ),
    (
        "serra",
        "Parque da Serra do Cipó reabre trilhas após obras",
        "Agência Minas",
        120,
        true,
        false,
    ),
    (
        "praia",
        "Temporada de verão começa com alerta de ressaca no litoral",
        "Agência Brasil",
        180,
        false,
        false,
    ),
    (
        "show",
        "Orquestra Ouro Preto anuncia turnê pelo interior",
        "Agência Minas",
        240,
        false,
        false,
    ),
];

/// S13b's text (`online.js`, s13b-materia).
const NEWS_BODY: &str = "A agência espacial americana concluiu nesta segunda-feira o teste integrado do módulo que levará astronautas à superfície da Lua. A próxima etapa é a revisão de segurança da tripulação.\nO teste durou seis horas e simulou a descida, o pouso e a volta à órbita lunar.";

/// The pictures of S13's articles: `https://example.com/news/<key>.png`,
/// painted 16:9; nothing else answers.
struct NewsArt;

impl archr_scraper::Http for NewsArt {
    fn get(
        &self,
        url: &str,
        _limit: u64,
        _cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<archr_scraper::Response, archr_scraper::NetError> {
        use image::ImageEncoder;
        let key = url
            .strip_prefix("https://example.com/news/")
            .and_then(|k| k.strip_suffix(".png"))
            .ok_or(archr_scraper::NetError::Failed)?;
        let img = paint(key, 640, 360);
        let mut body = Vec::new();
        image::codecs::png::PngEncoder::new(&mut body)
            .write_image(img.as_raw(), 640, 360, image::ExtendedColorType::Rgba8)
            .map_err(|_| archr_scraper::NetError::Failed)?;
        Ok(archr_scraper::Response { status: 200, body })
    }
}

/// The weather services of the S15 captures: Open-Meteo's forecast
/// (`weather_full`, the mock-up's 27 degrees) and its city search (the
/// four "Belo" cities); nothing else answers.
struct WeatherNet;

impl archr_scraper::Http for WeatherNet {
    fn get(
        &self,
        url: &str,
        _limit: u64,
        _cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<archr_scraper::Response, archr_scraper::NetError> {
        let body = if url.starts_with("https://api.open-meteo.com/") {
            weather_full()
        } else if url.starts_with("https://geocoding-api.open-meteo.com/") {
            weather_places()
        } else {
            return Err(archr_scraper::NetError::Failed);
        };
        Ok(archr_scraper::Response {
            status: 200,
            body: body.to_string().into_bytes(),
        })
    }
}

/// S15c's forecast (`online.js`, s15c): Monday 14 December 2026, 14:30,
/// 27 degrees and partly cloudy, rain from 17 h; the week's lows and
/// highs of the mock-up (the first rows of `daily` are the screen's).
fn weather_full() -> serde_json::Value {
    let days = [
        "2026-12-14",
        "2026-12-15",
        "2026-12-16",
        "2026-12-17",
        "2026-12-18",
        "2026-12-19",
        "2026-12-20",
    ];
    let hours: [(u8, f64); 6] = [
        (14, 27.),
        (15, 28.),
        (16, 27.),
        (17, 25.),
        (18, 23.),
        (19, 22.),
    ];
    let mut time = Vec::new();
    let mut temp = Vec::new();
    let mut code = Vec::new();
    for (d, day) in days.iter().enumerate() {
        for h in 0..24u8 {
            time.push(format!("{day}T{h:02}:00"));
            let shown = d == 0 && hours.iter().any(|x| x.0 == h);
            temp.push(if shown {
                hours.iter().find(|x| x.0 == h).map_or(20., |x| x.1)
            } else {
                20.
            });
            code.push(if d == 0 && (17..=19).contains(&h) {
                61
            } else {
                2
            });
        }
    }
    serde_json::json!({
        "timezone": "America/Sao_Paulo",
        "current": {
            "time": "2026-12-14T14:30", "temperature_2m": 27.3,
            "apparent_temperature": 29.1, "relative_humidity_2m": 62,
            "wind_speed_10m": 12.2, "surface_pressure": 1013.6,
            "weather_code": 2, "uv_index": 7.2
        },
        "hourly": { "time": time, "temperature_2m": temp, "weather_code": code },
        "daily": {
            "time": days,
            "weather_code": [2, 61, 61, 2, 0, 3, 3],
            "temperature_2m_max": [29., 25., 23., 27., 30., 28., 28.],
            "temperature_2m_min": [18., 17., 16., 17., 18., 17., 17.],
            "sunrise": days.map(|d| format!("{d}T05:17")),
            "sunset": days.map(|d| format!("{d}T18:38"))
        }
    })
}

/// S15b's results (`online.js`, s15b): the mock-up's four.
fn weather_places() -> serde_json::Value {
    let place = |name: &str, admin: &str, lat: f64, lon: f64| {
        serde_json::json!({
            "name": name, "admin1": admin, "country": "Brasil",
            "latitude": lat, "longitude": lon, "timezone": "America/Sao_Paulo"
        })
    };
    serde_json::json!({ "results": [
        place("Belo Horizonte", "Minas Gerais", -19.92, -43.94),
        place("Belo Jardim", "Pernambuco", -8.33, -36.42),
        place("Belo Oriente", "Minas Gerais", -19.22, -42.49),
        place("Belo Vale", "Minas Gerais", -20.41, -44.02),
    ] })
}

/// The kept news of the captures (S13a: the mock-up's six; S13b: the
/// Artemis story first, dated 8 December 14:05) and the network for its
/// pictures. The times are relative to now (+30 s so "há 12 min" stays
/// 12 minutes while the capture runs).
fn news_articles(reader: bool) -> Vec<crate::news::Article> {
    let now = std::time::SystemTime::now();
    let mut list: Vec<crate::news::Article> = NEWS
        .iter()
        .map(
            |(key, title, source, minutes, video, breaking)| crate::news::Article {
                title: (*title).into(),
                source: (*source).into(),
                published: Some(now - std::time::Duration::from_secs(minutes * 60 + 30)),
                body: String::new(),
                link: format!("https://example.com/news/{key}-{minutes}"),
                image: Some(format!("https://example.com/news/{key}.png")),
                video: video.then(|| "https://example.com/news/video.mp4".to_owned()),
                filter: crate::news::Filter::All,
                breaking: *breaking,
            },
        )
        .collect();
    if reader {
        let mut story = list.remove(1);
        story.published = Some(local_moment(14, 5).0);
        story.body = NEWS_BODY.into();
        list.insert(0, story);
    }
    list
}

/// The mock-up's team colours (`online.js`, TEAMS): the crest is the first
/// colour cut diagonally by the second at 55%.
const TEAM_COLOURS: [(&str, [u8; 3], [u8; 3]); 14] = [
    ("FLA", [0xC8, 0x10, 0x2E], [0, 0, 0]),
    ("PAL", [0x00, 0x64, 0x37], [255, 255, 255]),
    ("COR", [0x11, 0x11, 0x11], [255, 255, 255]),
    ("SAO", [0xE3, 0x06, 0x13], [255, 255, 255]),
    ("GRE", [0x0D, 0x80, 0xBF], [0, 0, 0]),
    ("INT", [0xE3, 0x06, 0x13], [255, 255, 255]),
    ("CAM", [0x11, 0x11, 0x11], [255, 255, 255]),
    ("CRU", [0x00, 0x3D, 0xA5], [255, 255, 255]),
    ("RMA", [0xFE, 0xBE, 0x10], [0x00, 0x52, 0x9F]),
    ("BAR", [0xA5, 0x00, 0x44], [0x00, 0x4D, 0x98]),
    ("ARS", [0xEF, 0x01, 0x07], [255, 255, 255]),
    ("LIV", [0xC8, 0x10, 0x2E], [0x00, 0xB2, 0xA9]),
    ("BAY", [0xDC, 0x05, 0x2D], [255, 255, 255]),
    ("BVB", [0xFD, 0xE1, 0x00], [0, 0, 0]),
];

/// The crests of S14's teams: `https://example.com/crest/<KEY>.png`,
/// square; nothing else answers.
struct CrestArt;

impl archr_scraper::Http for CrestArt {
    fn get(
        &self,
        url: &str,
        _limit: u64,
        _cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<archr_scraper::Response, archr_scraper::NetError> {
        use image::ImageEncoder;
        let key = url
            .strip_prefix("https://example.com/crest/")
            .and_then(|k| k.strip_suffix(".png"))
            .ok_or(archr_scraper::NetError::Failed)?;
        let (_, a, b) = TEAM_COLOURS
            .iter()
            .find(|t| t.0 == key)
            .ok_or(archr_scraper::NetError::Failed)?;
        let n = 96u32;
        let mut raw = Vec::with_capacity((n * n * 4) as usize);
        for y in 0..n {
            for x in 0..n {
                let c = if (x + y) as f32 / (2. * n as f32) < 0.55 {
                    a
                } else {
                    b
                };
                raw.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        let mut body = Vec::new();
        image::codecs::png::PngEncoder::new(&mut body)
            .write_image(&raw, n, n, image::ExtendedColorType::Rgba8)
            .map_err(|_| archr_scraper::NetError::Failed)?;
        Ok(archr_scraper::Response { status: 200, body })
    }
}

fn crest_team(key: &str, name: &str) -> crate::scores::Team {
    crate::scores::Team {
        id: key.into(),
        name: name.into(),
        logo: Some(format!("https://example.com/crest/{key}.png")),
    }
}

/// S14a's matches (`online.js`, s14a-placar): the league's index in
/// [`crate::scores::LEAGUES`], its round, the two teams, the goals and the
/// status. Bayern's and Arsenal's leagues follow the mock-up's headers
/// (Bundesliga, Premier League, La Liga).
fn scores_day() -> Vec<crate::scores::Match> {
    use crate::scores::{Match, MatchId, Provider, Status};
    let live = |m: &str| Status::Live { minute: m.into() };
    let rows: Vec<(usize, &str, [(&str, &str); 2], Option<(u8, u8)>, Status)> = vec![
        (
            0,
            "38ª rodada",
            [("FLA", "Flamengo"), ("PAL", "Palmeiras")],
            Some((2, 1)),
            Status::Finished,
        ),
        (
            0,
            "38ª rodada",
            [("COR", "Corinthians"), ("SAO", "São Paulo")],
            Some((0, 0)),
            Status::Finished,
        ),
        (
            0,
            "38ª rodada",
            [("CAM", "Atlético-MG"), ("CRU", "Cruzeiro")],
            Some((1, 1)),
            live("67'"),
        ),
        (
            0,
            "38ª rodada",
            [("GRE", "Grêmio"), ("INT", "Internacional")],
            Some((3, 1)),
            Status::Finished,
        ),
        (
            8,
            "",
            [("BAY", "Bayern"), ("BVB", "Dortmund")],
            Some((1, 0)),
            live("54'"),
        ),
        (
            5,
            "",
            [("ARS", "Arsenal"), ("LIV", "Liverpool")],
            Some((1, 0)),
            Status::Finished,
        ),
        (
            6,
            "",
            [("RMA", "Real Madrid"), ("BAR", "Barcelona")],
            None,
            Status::Scheduled {
                kickoff: local_moment(17, 0).0,
            },
        ),
    ];
    rows.into_iter()
        .enumerate()
        .map(|(i, (league, round, [h, a], goals, status))| Match {
            id: MatchId {
                provider: Provider::Espn,
                league,
                id: 700_000 + i as u64,
            },
            round: round.into(),
            home: crest_team(h.0, h.1),
            away: crest_team(a.0, a.1),
            goals,
            status,
        })
        .collect()
}

/// S14b and S14c's match (Flamengo 2 - 1 Palmeiras at the Maracana): the
/// six stats, a few events and the two line-ups of the mock-ups (the
/// starters only, as drawn).
fn scores_detail() -> crate::scores::Detail {
    use crate::scores::{build_stat, Detail, Event, EventKind, Lineup};
    let stat = |k: &'static str, a: &str, b: &str| {
        build_stat(k, Some(a.into()), Some(b.into())).into_iter()
    };
    let stats = [
        ("possessionPct", "58", "42"),
        ("totalShots", "14", "9"),
        ("shotsOnTarget", "6", "3"),
        ("wonCorners", "7", "4"),
        ("foulsCommitted", "11", "15"),
        ("yellowCards", "2", "3"),
    ]
    .into_iter()
    .flat_map(|(k, a, b)| stat(k, a, b))
    .collect();
    let ev = |minute: &str, kind, home, player: &str, assist: &str| Event {
        minute: minute.into(),
        kind,
        home,
        player: player.into(),
        assist: assist.into(),
    };
    let side = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(n, p)| ((*n).to_owned(), (*p).to_owned()))
            .collect()
    };
    Detail {
        venue: "Maracanã".into(),
        city: "Rio de Janeiro".into(),
        attendance: Some(62_418),
        referee: String::new(),
        stats,
        events: vec![
            ev("12'", EventKind::Goal, true, "Pedro", "Arrascaeta"),
            ev("34'", EventKind::Yellow, false, "Aníbal Moreno", ""),
            ev("58'", EventKind::Goal, false, "Vitor Roque", ""),
            ev("63'", EventKind::Sub, true, "Luiz Araújo", "Bruno Henrique"),
            ev("81'", EventKind::Goal, true, "Arrascaeta", "Jorginho"),
        ],
        lineups: Some([
            Lineup {
                formation: "4-3-3".into(),
                start: side(&[
                    ("1", "Rossi"),
                    ("2", "Varela"),
                    ("3", "Léo Ortiz"),
                    ("4", "Léo Pereira"),
                    ("6", "Alex Sandro"),
                    ("21", "Jorginho"),
                    ("5", "Pulgar"),
                    ("10", "Arrascaeta"),
                    ("7", "Luiz Araújo"),
                    ("9", "Pedro"),
                    ("27", "Bruno Henrique"),
                ]),
                subs: Vec::new(),
                coach: String::new(),
            },
            Lineup {
                formation: "4-2-3-1".into(),
                start: side(&[
                    ("21", "Weverton"),
                    ("4", "Giay"),
                    ("15", "Gustavo Gómez"),
                    ("26", "Murilo"),
                    ("22", "Piquerez"),
                    ("5", "Aníbal Moreno"),
                    ("8", "Ríos"),
                    ("23", "Raphael Veiga"),
                    ("17", "Facundo Torres"),
                    ("9", "Vitor Roque"),
                    ("42", "Flaco López"),
                ]),
                subs: Vec::new(),
                coach: String::new(),
            },
        ]),
        form: [String::new(), String::new()],
    }
}

/// S12j's videos (`online.js`, s12j-iptv-18-itens): neutral names, the
/// mock-up's lengths, no pictures (the grey placeholders it draws).
pub const ADULT_LENGTHS: [&str; 9] = [
    "12:40", "8:15", "21:03", "6:52", "15:30", "9:47", "18:11", "7:26", "11:58",
];

/// The +18 section's network in the captures: the API's answer with
/// [`ADULT_LENGTHS`]' videos named "Vídeo 1" to "Vídeo 9"; nothing else.
struct AdultNet;

impl archr_scraper::Http for AdultNet {
    fn get(
        &self,
        url: &str,
        _limit: u64,
        _cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<archr_scraper::Response, archr_scraper::NetError> {
        if !url.contains("/webmasters/search") {
            return Err(archr_scraper::NetError::Failed);
        }
        let videos: Vec<serde_json::Value> = ADULT_LENGTHS
            .iter()
            .enumerate()
            .map(|(i, d)| {
                serde_json::json!({
                    "video_id": format!("fixture{:04}", i + 1),
                    "title": format!("Vídeo {}", i + 1),
                    "duration": d,
                })
            })
            .collect();
        let body = serde_json::json!({ "videos": videos })
            .to_string()
            .into_bytes();
        Ok(archr_scraper::Response { status: 200, body })
    }
}

/// Writes [`PLAYLISTS`] in `music/playlists`: the library's songs first,
/// then songs that are not on the card, their lengths in `#EXTINF` so the
/// list adds up to the mock-up's.
fn playlists(music: &Path, entries: &[Entry]) -> Result<(), String> {
    let dir = music.join(
        crate::playlists::DIR
            .rsplit('/')
            .next()
            .unwrap_or("playlists"),
    );
    std::fs::create_dir_all(&dir).map_err(io)?;
    let now = std::time::SystemTime::now();
    for (age, (name, songs, count, total)) in PLAYLISTS.iter().enumerate() {
        let mut text = String::from("#EXTM3U\n");
        let mut left = *total;
        for &n in *songs {
            let e = &entries[n];
            let secs = e.duration.unwrap_or(0);
            left = left.saturating_sub(secs);
            let rel = e.path.strip_prefix(music).map_err(|e| e.to_string())?;
            text.push_str(&format!(
                "#EXTINF:{secs},{}\n../{}\n",
                e.title,
                rel.display()
            ));
        }
        let rest = count - songs.len();
        for i in 0..rest {
            // The last one takes what the even share leaves.
            let share = left / rest as u32;
            let secs = if i + 1 == rest {
                left - share * (rest as u32 - 1)
            } else {
                share
            };
            text.push_str(&format!(
                "#EXTINF:{secs},Faixa {i}\n../Coleção/{name}/{i:02}.flac\n"
            ));
        }
        let path = dir.join(format!("{name}.m3u"));
        std::fs::write(&path, text).map_err(io)?;
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(now - std::time::Duration::from_secs(60 * age as u64)))
            .map_err(io)?;
    }
    // The fifth row: "Rádios do Brasil · 9 estações", the oldest.
    let mut text = String::from("#EXTM3U\n");
    for (name, ..) in STATIONS {
        text.push_str(&format!("#EXTINF:-1,{name}\n{}\n", station_url(name)));
    }
    let path = dir.join("Rádios do Brasil.m3u");
    std::fs::write(&path, text).map_err(io)?;
    std::fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|f| {
            f.set_modified(now - std::time::Duration::from_secs(60 * PLAYLISTS.len() as u64))
        })
        .map_err(io)?;
    Ok(())
}

/// Unix seconds of noon UTC on `year`-`month`-`day`.
fn noon(year: i64, month: i64, day: i64) -> std::time::SystemTime {
    // Howard Hinnant's days_from_civil.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    std::time::UNIX_EPOCH + std::time::Duration::from_secs((days * 86_400 + 43_200) as u64)
}

impl Mockups {
    /// S16's folder (`/storage/roms` of tools.js's FILES): the four folders
    /// with their item counts, the five files with the sizes and days the
    /// mock-up reads, and the shortcuts' two folders.
    fn files(root: &Path) -> Result<(), String> {
        let roms = root.join("storage/roms");
        // `n` items inside, the ones there counted.
        let fill = |dir: &Path, n: usize| -> Result<(), String> {
            std::fs::create_dir_all(dir).map_err(io)?;
            let have = std::fs::read_dir(dir).map_err(io)?.count();
            for i in have..n {
                std::fs::write(dir.join(format!("nota-{i:04}.txt")), "").map_err(io)?;
            }
            Ok(())
        };
        fill(&roms.join("bgmusic"), 38)?;
        fill(&roms.join("music"), 1284)?;
        fill(&roms.join("ports"), 62)?;
        fill(&roms.join("videos"), 46)?;
        for d in ["roms2", "home"] {
            std::fs::create_dir_all(root.join(d)).map_err(io)?;
        }
        let now = std::time::SystemTime::now();
        let secs = now
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (year, _, _) = crate::screens::spotify::civil(secs / 86_400);
        // The mock-up's dates, in the latest year they are not ahead of now.
        let on = |m: i64, d: i64| {
            let t = noon(year, m, d);
            if t > now {
                noon(year - 1, m, d)
            } else {
                t
            }
        };
        let day = std::time::Duration::from_secs(86_400);
        let files: [(&str, u64, std::time::SystemTime); 5] = [
            ("Fotos 2025.zip", 312 * 1_048_576, now - day),
            ("Guia do ArcherOS.pdf", 4_404_019, on(12, 2)),
            ("abrir-videos.sh", 1_024, now),
            ("Rádios favoritas.m3u", 2_048, on(11, 28)),
            ("Trilha Serra do Cipó.mkv", 652 * 1_048_576, on(12, 3)),
        ];
        for (name, len, when) in files {
            let path = roms.join(name);
            if name.ends_with(".m3u") {
                list_file(&path, len)?;
            } else {
                sized(&path, len)?;
            }
            std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .and_then(|f| f.set_modified(when))
                .map_err(io)?;
        }
        Ok(())
    }

    /// Arquivos' panes (`Arquivos-paineis.dc.html`): `roms/snes` and
    /// `roms/gba` with the mock-up's names and sizes (sparse files), each
    /// `imagens` folder holding what its line adds up to, and the state
    /// file that opens the left pane on snes, the right one on gba. Its own
    /// tree (`Cx::root` for the S40 screens), so S16a's folder stays the
    /// mock-up's.
    fn arquivos(root: &Path) -> Result<(), String> {
        let roms = root.join("storage/roms");
        const KIB: u64 = 1024;
        const MIB: u64 = 1_048_576;
        // 2026-12-01 at noon, a minute apart in the mock-up's order.
        let base = noon(2026, 12, 1);
        let snes: [(&str, u64); 9] = [
            ("imagens/capas.png", 3_250_586),
            ("Chrono Trigger (USA).sfc", 4 * MIB),
            ("Donkey Kong Country (USA).sfc", 4 * MIB),
            ("EarthBound (USA).sfc", 3 * MIB),
            ("F-Zero (USA).sfc", 512 * KIB),
            ("Super Mario World (USA).sfc", 512 * KIB),
            ("Super Metroid (USA).sfc", 3 * MIB),
            ("Yoshi's Island (USA).sfc", 2 * MIB),
            ("gamelist.xml", 18 * KIB),
        ];
        let gba: [(&str, u64); 8] = [
            ("imagens/capas.png", 2_516_582),
            ("Advance Wars (USA).gba", 8 * MIB),
            ("Golden Sun (USA).gba", 8 * MIB),
            ("Metroid Fusion (USA).gba", 8 * MIB),
            ("Mother 3 (Japan).gba", 32 * MIB),
            ("Pokémon Emerald (USA).gba", 16 * MIB),
            ("Wario Land 4 (USA).gba", 8 * MIB),
            ("gamelist.xml", 11 * KIB),
        ];
        let lists: [(&str, &[(&str, u64)]); 2] = [("snes", &snes), ("gba", &gba)];
        for (system, list) in lists {
            for (n, (name, len)) in list.iter().enumerate() {
                let path = roms.join(system).join(name);
                sized(&path, *len)?;
                let when = base + std::time::Duration::from_secs(60 * n as u64);
                std::fs::OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .and_then(|f| f.set_modified(when))
                    .map_err(io)?;
            }
        }
        // Locais (`Arquivos-atalhos.dc.html`): the shortcuts' folders, the
        // 2nd card's and the pendrive's mount points, the favorites (Final
        // Fantasy VII a file: its line says the folder it is in).
        for dir in [
            "storage/roms/bios",
            "storage/roms/ports/Cuphead",
            "storage/roms/music",
            "storage/roms/videos",
            "storage/.config/retroarch",
            "roms2",
            "var/media/sda1",
        ] {
            std::fs::create_dir_all(root.join(dir)).map_err(io)?;
        }
        sized(&roms.join("psx/Final Fantasy VII"), 0)?;
        // The editor's (`Arquivos-editor.dc.html`): Cuphead's start script
        // and a RetroArch setting for the system-config warning (S40m).
        for (path, text) in [
            ("storage/roms/ports/cuphead/start.sh", ARQUIVOS_SCRIPT),
            (
                "storage/.config/retroarch/retroarch.cfg",
                "video_driver = \"gl\"\naudio_latency = \"64\"\n",
            ),
        ] {
            let at = root.join(path);
            std::fs::create_dir_all(at.parent().unwrap_or(root)).map_err(io)?;
            std::fs::write(&at, text).map_err(io)?;
        }
        let p = PathBuf::from;
        let state = crate::files::places::State {
            left: p("/storage/roms/snes"),
            right: p("/storage/roms/gba"),
            favorites: vec![
                p("/storage/roms/psx/Final Fantasy VII"),
                p("/storage/roms/ports/Cuphead"),
                p("/storage/.config/retroarch"),
            ],
            recents: vec![
                p("/storage/roms/snes"),
                p("/storage/roms/gba"),
                p("/storage/roms/bios"),
                p("/storage/roms/music"),
            ],
            ..Default::default()
        };
        let at = root.join(crate::files::places::STATE.trim_start_matches('/'));
        state.save(&at).map_err(io)
    }

    /// The Arquivos the actions' mock-up (`Arquivos-acoes.dc.html`) shows
    /// beneath its menu: S40a's panes, listed before the capture, the
    /// cursor on Super Mario World and the right pane's on Golden Sun.
    fn arquivos_posed(cx: &Cx) -> crate::arquivos::Arquivos {
        let mut a = crate::arquivos::Arquivos::open(cx, true);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while a.loading() && std::time::Instant::now() < until {
            a.tick();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        for (pane, name) in [
            (0, "Super Mario World (USA).sfc"),
            (1, "Golden Sun (USA).gba"),
        ] {
            if let Some(at) = a.names(pane).iter().position(|n| *n == name) {
                a.panes[pane].scroll.focus = at;
            }
        }
        a
    }

    /// S40e's and S40f's Arquivos: the panes posed, five games of the left
    /// pane copied and the right pane focused; the mock-up's figures (2 of
    /// 5, EarthBound at 1,9 of 3,0 MB) or its question (Golden Sun, 3 more
    /// to come).
    fn arquivos_pasting(cx: &Cx, id: ScreenId) -> crate::arquivos::Arquivos {
        use crate::files::ops::{Facts, Progress, Question};
        const MB: f64 = 1_048_576.;
        let mut a = Self::arquivos_posed(cx);
        let from = a.panes[0].dir.clone();
        let paths = a.panes[0]
            .listing
            .entries
            .iter()
            .filter(|e| e.kind != crate::files::Kind::Dir)
            .take(5)
            .map(|e| e.path.clone())
            .collect();
        a.clip = Some(crate::arquivos::Clip {
            paths,
            cut: false,
            from,
        });
        a.focus = 1;
        if id == ScreenId::S40e {
            a.pose.progress = Some(Progress {
                bytes: (6.56 * MB) as u64,
                total: (14. * MB) as u64,
                items: 1,
                total_items: 5,
                current: "EarthBound (USA).sfc".into(),
                speed: (12.6 * MB) as u64,
                eta: Some(std::time::Duration::from_secs(40)),
                file_bytes: (1.9 * MB) as u64,
                file_total: (3. * MB) as u64,
                skipped: 0,
            });
        } else {
            let at = |s: &str| crate::files::trash::parse_date(s);
            let gba = a.panes[1].dir.clone();
            a.pose.question = Some(Question {
                name: "Golden Sun (USA).gba".into(),
                dest: gba.join("Golden Sun (USA).gba"),
                incoming: Facts {
                    size: 8 << 20,
                    modified: at("2026-12-21T19:40:00"),
                    dir: false,
                },
                existing: Facts {
                    size: 8 << 20,
                    modified: at("2026-11-02T10:15:00"),
                    dir: false,
                },
                remaining: 3,
                keep: gba.join("Golden Sun (USA) (2).gba"),
            });
        }
        a
    }

    /// S40g's Arquivos: the panes posed, Apagar… on Donkey Kong Country,
    /// EarthBound and imagens (10,1 MB in roms/snes), `/storage` an ext4
    /// card with a trash.
    fn arquivos_deleting(cx: &Cx) -> crate::arquivos::Arquivos {
        use crate::files::mounts::{Fs, Mount};
        let mut a = Self::arquivos_posed(cx);
        let mounts = vec![Mount {
            root: PathBuf::from("/storage"),
            dev: 0,
            source: "/dev/mmcblk0p2".into(),
            fs: Fs::Ext4,
            read_only: false,
        }];
        a.mount_source = std::sync::Arc::new(move || mounts.clone());
        let snes = a.panes[0].dir.clone();
        let paths = [
            "Donkey Kong Country (USA).sfc",
            "EarthBound (USA).sfc",
            "imagens",
        ]
        .map(|n| snes.join(n))
        .to_vec();
        a.ask_delete(paths);
        a
    }

    /// S40h's, S40q's and S40m's Arquivos: the editor on
    /// `ports/cuphead/start.sh`, line 15's path selected (the mock-up's "Ln
    /// 15, Col 35 · 25 selecionados"); S40q with "cuphead" to be replaced;
    /// S40m: `retroarch.cfg` over the panes.
    fn arquivos_editing(cx: &Cx, id: ScreenId) -> crate::arquivos::Arquivos {
        use crate::files::text::Pos;
        if id == ScreenId::S40m {
            let mut a = Self::arquivos_posed(cx);
            let cfg = a.real(Path::new("/storage/.config/retroarch/retroarch.cfg"));
            a.edit(cfg);
            return a;
        }
        let mut a = crate::arquivos::Arquivos::open(cx, true);
        let script = a.real(Path::new("/storage/roms/ports/cuphead/start.sh"));
        a.edit(script);
        let (anchor, cursor, find) = if id == ScreenId::S40q {
            (
                Pos { line: 14, col: 27 },
                Pos { line: 14, col: 34 },
                Some(("cuphead".into(), "cuphead-v2".into())),
            )
        } else {
            (Pos { line: 14, col: 9 }, Pos { line: 14, col: 34 }, None)
        };
        a.pose_editor(crate::arquivos::editor::Pose {
            anchor,
            cursor,
            find,
            keyboard: false,
        });
        a
    }

    /// S40n's Arquivos: `ports/cuphead/start.sh` running, the output it
    /// wrote so far (posed, nothing runs).
    fn arquivos_output(cx: &Cx) -> crate::arquivos::Arquivos {
        let mut a = crate::arquivos::Arquivos::open(cx, true);
        let script = a.real(Path::new("/storage/roms/ports/cuphead/start.sh"));
        let lines = [
            "Cuphead: preparando o jogo",
            "GAMEDIR=/storage/roms/ports/cuphead",
            "Dispositivo: R36S (RK3326), tela 640x480",
            "Lendo gamecontrollerdb.txt",
            "Controle: OGA Joypad (0x0003)",
            "Montando cuphead.squashfs em /tmp/cuphead",
            "Biblioteca: libSDL2-2.0.so.0 encontrada",
            "Box86: v0.3.8 (dynarec ligado)",
            "Box64: v0.3.2 (dynarec ligado)",
            "Configurando a resolução: 640x480",
            "Carregando Cuphead.exe com mono",
            "Mono: versão 6.12.0.199",
            "Assets: 1342 arquivos verificados",
            "Áudio: PipeWire (48000 Hz, estéreo)",
            "Iniciando o jogo…",
        ];
        a.pose_output(
            script,
            lines.iter().map(|l| (*l).to_owned()).collect(),
            crate::files::run::RunStatus::Running,
        );
        a
    }

    /// S40i's Arquivos: Permissões on `ports/cuphead/start.sh` (posed, not
    /// read): 612 bytes, 0755, root's, modified 21/12/2026 19:42 and created
    /// 03/11/2026 08:10, on an ext4 card.
    fn arquivos_props(cx: &Cx) -> crate::arquivos::Arquivos {
        use crate::files::mounts::Fs;
        use crate::files::props::Props;
        use crate::files::trash::parse_date;
        let mut a = crate::arquivos::Arquivos::open(cx, true);
        let dir = a.real(Path::new("/storage/roms/ports/cuphead"));
        let path = dir.join("start.sh");
        a.ask_props(vec![path.clone()]);
        let read = crate::arquivos::props::Read {
            props: Props {
                kind: crate::files::Kind::Script,
                size: 612,
                modified: parse_date("2026-12-21T19:42:00"),
                created: parse_date("2026-11-03T08:10:00"),
                mode: libc::S_IFREG | 0o755,
                uid: 0,
                gid: 0,
                location: dir,
                caps: Fs::Ext4.caps(),
                read_only: false,
            },
            fs: Fs::Ext4,
            owners: (
                vec![(0, "root".into()), (1000, "archr".into())],
                vec![(0, "root".into()), (1000, "archr".into())],
            ),
        };
        a.pose_props(path, read);
        a
    }

    /// S40k's Arquivos: Buscar "mario" em roms/snes with seven hits (posed,
    /// nothing is searched), the first focused.
    fn arquivos_searching(cx: &Cx) -> crate::arquivos::Arquivos {
        use crate::files::{Entry, Kind};
        const MB: u64 = 1_048_576;
        let mut a = Self::arquivos_posed(cx);
        let dir = a.panes[0].dir.clone();
        let hit = |sub: &str, name: &str, size: u64| Entry {
            name: name.into(),
            path: dir.join(sub).join(name),
            kind: Kind::Other,
            size,
            modified: None,
            hidden: false,
        };
        let hits = vec![
            hit("", "Super Mario World (USA).sfc", 2 * MB),
            hit("", "Super Mario All-Stars (USA).sfc", 5 * MB / 2),
            hit(
                "hacks",
                "Super Mario World - Dark Forest (Hack).sfc",
                3 * MB,
            ),
            hit("favoritos", "Super Mario Kart (USA).sfc", MB),
            hit("favoritos", "Mario Paint (USA).sfc", 5 * MB / 4),
            hit("traduzidos/pt-BR", "Super Mario RPG (BR).sfc", 4 * MB),
            hit("demos", "Mario no Mundo dos Sonhos.sfc", 512 * 1024),
        ];
        a.pose_search("mario", hits);
        a
    }

    /// S40j's Arquivos: the mock-up's six items in the trash (posed, not
    /// listed): today 09:12 and 08:47, yesterday 22:30, then 19/12, 17/12
    /// and 15/12.
    fn arquivos_trash(cx: &Cx) -> crate::arquivos::Arquivos {
        use crate::files::trash::{parse_date, TrashItem, DIR};
        use std::time::{Duration, SystemTime, UNIX_EPOCH};
        const MB: f64 = 1_048_576.;
        let mut a = crate::arquivos::Arquivos::open(cx, true);
        let storage = a.real(Path::new("/storage"));
        let trash = storage.join(DIR);
        // Today's midnight, local.
        let now = SystemTime::now();
        let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let midnight = archr_ui::status::local_time(secs).map_or(now, |tm| {
            let into = (tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec) as u64;
            now - Duration::from_secs(into)
        });
        let at = |h: u64, m: u64| midnight + Duration::from_secs(h * 3600 + m * 60);
        let yesterday = midnight - Duration::from_secs(90 * 60);
        let day = |s: &str| parse_date(s).unwrap_or(now);
        let items: [(&str, f64, SystemTime, bool); 6] = [
            (
                "roms/psx/Crash Bandicoot (USA).chd",
                412. * MB,
                at(9, 12),
                false,
            ),
            (
                "saves/snes/Super Mario World (USA).srm",
                8. * 1024.,
                at(8, 47),
                false,
            ),
            (
                ".config/retroarch/retroarch.cfg.bak",
                46. * 1024.,
                yesterday,
                false,
            ),
            (
                "roms/snes/imagens",
                3.1 * MB,
                day("2026-12-19T18:05:00"),
                true,
            ),
            (
                "ports/doom/doom2.wad",
                14.6 * MB,
                day("2026-12-17T21:50:00"),
                false,
            ),
            (
                "ports/Cuphead",
                1.4 * 1024. * MB,
                day("2026-12-15T13:02:00"),
                true,
            ),
        ];
        let items = items
            .into_iter()
            .map(|(path, size, deleted, dir)| {
                let original = storage.join(path);
                TrashItem {
                    trash: trash.clone(),
                    stored: original.file_name().unwrap_or_default().to_owned(),
                    original,
                    deleted,
                    size: size as u64,
                    dir,
                    restorable: true,
                }
            })
            .collect();
        a.pose_trash(items);
        a
    }

    /// S40b's Arquivos: opened by the launcher, the mock-up's three
    /// storages (main card, 2nd card, pendrive) and their free/total.
    fn arquivos_places(cx: &Cx) -> crate::arquivos::Arquivos {
        use crate::files::mounts::{Fs, Mount};
        const GIB: f64 = (1u64 << 30) as f64;
        let mount = |root: &str, source: &str, fs: Fs| Mount {
            root: PathBuf::from(root),
            dev: 0,
            source: source.into(),
            fs,
            read_only: false,
        };
        let mounts = vec![
            mount("/storage", "/dev/mmcblk0", Fs::Ext4),
            mount("/roms2", "/dev/mmcblk1", Fs::Exfat),
            mount("/var/media/sda1", "/dev/sda1", Fs::Vfat),
        ];
        let mut a = crate::arquivos::Arquivos::open(cx, true);
        a.mount_source = std::sync::Arc::new(move || mounts.clone());
        a.probe = crate::arquivos::Probe {
            space: std::sync::Arc::new(|root: &Path| {
                let (free, total) = if root.ends_with("roms2") {
                    (201., 238.)
                } else if root.ends_with("sda1") {
                    (12.4, 29.8)
                } else {
                    (58.2, 119.)
                };
                ((free * GIB) as u64, (total * GIB) as u64)
            }),
            label: std::sync::Arc::new(|source: &str| {
                (source == "/dev/mmcblk0").then(|| "ROMS".to_owned())
            }),
        };
        a
    }

    pub fn create() -> Result<Self, String> {
        let root = std::env::temp_dir().join(format!("arch-player-fixture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let music = root.join("storage/roms/music");
        let videos = root.join("storage/roms/videos");
        let mut entries = Vec::new();
        let mut favorites = Favorites::default();
        for (n, (key, title, artist, secs, album, folder)) in SONGS.iter().enumerate() {
            let dir = music.join(folder);
            let name = if *key == "clube" {
                format!("02 {title}.flac")
            } else {
                format!("{title}.flac")
            };
            let path = dir.join(&name);
            // Águas de Março is S07f's 24,1 MB file.
            sized(&path, if n == 0 { 25_270_682 } else { 9_000_000 })?;
            // A CD's FLAC headers: S08a's "16 bit" is the file's depth.
            flac_start(&path, 44_100 * u64::from(*secs))?;
            if *key != "clube" {
                cover(&path.with_extension("png"), key, 256, 256)?;
            }
            let track = (*key == "clube").then_some(2);
            let mut e = entry(path.clone(), title, artist, album, track, *secs);
            // S07a's "MPB · 1974 · FLAC", S07h's "Clube · 1972", S08a's
            // "ELIS & TOM · 1974".
            (e.genre, e.year) = match *key {
                "elis" => (Some("MPB".into()), Some(1974)),
                "clube" => (Some("MPB".into()), Some(1972)),
                _ => (None, None),
            };
            entries.push(e);
            // S07h: the mock-up's favorites.
            if [1, 4, 3, 7, 9, 5, 0, 2].contains(&n) {
                favorites.toggle(&path);
            }
        }
        let clube = music.join("MPB/Clube da Esquina (1972)");
        cover(&clube.join("cover.png"), "clube", 256, 256)?;
        for (track, title, secs) in CLUBE {
            let path = clube.join(format!("{track:02} {title}.flac"));
            sized(&path, 8_000_000)?;
            let mut e = entry(path, title, "Milton e Lô", "Clube", Some(track), secs);
            // S07e's "MPB · 1972".
            (e.genre, e.year) = (Some("MPB".into()), Some(1972));
            entries.push(e);
        }
        for (key, album, artist) in ALBUMS {
            let path = music.join(artist).join(format!("{album}.flac"));
            sized(&path, 9_000_000)?;
            cover(&path.with_extension("png"), key, 256, 256)?;
            entries.push(entry(path, album, artist, album, Some(1), 200));
        }
        // S07f's folder: three album folders, a playlist, songs, a video.
        let mpb = music.join("MPB");
        for (folder, n) in [("Elis & Tom (1974)", 14), ("Transa (1972)", 7)] {
            for i in 1..=n {
                sized(&mpb.join(folder).join(format!("{i:02}.flac")), 0)?;
            }
        }
        let list: String = (1..=18).map(|i| format!("{i:02}.flac\n")).collect();
        std::fs::write(
            mpb.join("Domingo no parque.m3u"),
            format!("#EXTM3U\n{list}"),
        )
        .map_err(io)?;
        for (name, len, secs, artist) in [
            ("Chega de Saudade.mp3", 4_823_449, 120, "João Gilberto"),
            ("Garota de Ipanema.m4a", 8_283_750, 324, "Tom Jobim"),
        ] {
            let path = mpb.join(name);
            sized(&path, len)?;
            let title = name.rsplit_once('.').map_or(name, |(t, _)| t);
            entries.push(entry(path, title, artist, "", None, secs));
        }
        // S07i: more of Elis Regina for "elis" to find.
        for (title, secs) in [
            ("Atrás da Porta", 187),
            ("Como Nossos Pais", 279),
            ("O Bêbado e a Equilibrista", 225),
        ] {
            let path = music.join("Elis Regina").join(format!("{title}.flac"));
            sized(&path, 9_000_000)?;
            cover(&path.with_extension("png"), "elis", 256, 256)?;
            entries.push(entry(path, title, "Elis Regina", "", None, secs));
        }
        for (key, title, secs) in VIDEOS {
            let path = videos.join(format!("{title}.mp4"));
            sized(&path, 300_000_000)?;
            cover(&path.with_extension("png"), key, 320, 180)?;
            entries.push(entry(path, title, "", "", None, secs));
        }
        let ensaio = mpb.join("Ensaio.mp4");
        sized(&ensaio, 190_840_832)?;
        entries.push(entry(ensaio, "Ensaio", "", "", None, 370));
        // S07b's watched bars: a third of the first video, most of the fourth.
        let resume = root.join("storage/.config/arch-player/resume.json");
        std::fs::create_dir_all(resume.parent().expect("dir")).map_err(io)?;
        let pos = |n: usize, part: f64| {
            serde_json::json!({
                "path": videos.join(format!("{}.mp4", VIDEOS[n].1)),
                "pos": f64::from(VIDEOS[n].2) * part,
            })
        };
        // S12e: the first two chapters watched to the end.
        let json = serde_json::json!({
            "videos": [pos(0, 0.34), pos(3, 0.8)],
            "watched": [chapter_url(1), chapter_url(2)],
        });
        std::fs::write(&resume, json.to_string()).map_err(io)?;
        let peixe = music.join("Cantigas de Minas/Peixe Vivo.flac");
        sized(&peixe, 6_000_000)?;
        cover(&peixe.with_extension("png"), "peixe", 256, 256)?;
        std::fs::write(peixe.with_extension("lrc"), PEIXE_LRC).map_err(io)?;
        let saver = music.join("Cantigas de Minas/Peixe Vivo (protetor).flac");
        sized(&saver, 6_000_000)?;
        cover(&saver.with_extension("png"), "peixe", 256, 256)?;
        std::fs::write(saver.with_extension("lrc"), SAVER_LRC).map_err(io)?;
        playlists(&music, &entries)?;
        Self::files(&root)?;
        Self::arquivos(&root.join(ARQUIVOS_ROOT))?;
        let builtin = root.join(
            crate::iptv::sources::BUILTIN_PATH
                .strip_prefix('/')
                .unwrap_or(crate::iptv::sources::BUILTIN_PATH),
        );
        std::fs::create_dir_all(builtin.parent().expect("dir")).map_err(io)?;
        std::fs::write(&builtin, iptv_builtin()).map_err(io)?;
        let catalog = root.join(
            crate::iptv::vod::CATALOG_PATH
                .strip_prefix('/')
                .unwrap_or(crate::iptv::vod::CATALOG_PATH),
        );
        std::fs::create_dir_all(catalog.parent().expect("dir")).map_err(io)?;
        std::fs::write(&catalog, vod_catalog()).map_err(io)?;
        let playing = entries[0].path.clone();
        Ok(Mockups {
            root,
            index: Index { entries },
            favorites,
            playing,
            peixe,
            saver,
        })
    }

    /// `cx` as the mock-up of `id` shows it.
    pub fn apply(&self, cx: &mut Cx, id: ScreenId) {
        cx.library = LibraryHandle::with_index(self.index.clone());
        cx.favorites = self.favorites.clone();
        cx.root = Some(if id.arquivos() {
            self.root.join(ARQUIVOS_ROOT)
        } else {
            self.root.clone()
        });
        cx.daemon = DaemonLink::recording();
        // The notices (S03a-S03f) are drawn over the home's body.
        let home = matches!(
            id,
            ScreenId::S06a
                | ScreenId::S06b
                | ScreenId::S03a
                | ScreenId::S03b
                | ScreenId::S03c
                | ScreenId::S03d
                | ScreenId::S03e
                | ScreenId::S03f
        );
        cx.now_playing = (id == ScreenId::S07a || home).then(|| Snapshot {
            kind: Some(Kind::Music),
            playing: true,
            queue_len: 1,
            item: Some(Item {
                path: self.playing.to_string_lossy().into_owned(),
                title: Some("Águas de Março".into()),
                // The home's panel: "Elis Regina e Tom Jobim" at 1:21 of 3:32.
                artist: Some(
                    if home {
                        "Elis Regina e Tom Jobim"
                    } else {
                        "Elis Regina"
                    }
                    .into(),
                ),
                album: Some("Elis & Tom".into()),
                headers: Vec::new(),
                variants: Vec::new(),
            }),
            pos: if home { 81. } else { 0. },
            dur: home.then_some(212.),
            ..Snapshot::default()
        });
        // The mock-ups' Monday, 8 December, 14:32; S06's favourite station.
        cx.clock = Some(crate::screens::home::Moment::MOCKUPS);
        if home {
            cx.radio_favorites.toggle(&crate::radio::Station {
                uuid: None,
                name: "Antena 1".into(),
                url: "https://example.com/antena1".into(),
                tags: String::new(),
                country: String::new(),
                codec: "STREAM".into(),
                bitrate: 0,
                favicon: None,
            });
        }
        if matches!(
            id,
            ScreenId::S08a
                | ScreenId::S08b
                | ScreenId::S08c
                | ScreenId::S08d
                | ScreenId::S08e
                | ScreenId::S08f
                | ScreenId::S08g
        ) {
            self.music(cx, id);
        }
        if id.video() {
            self.video(cx, id);
        }
        // S17: Peixe Vivo at 1:02, its line in the middle.
        if id == ScreenId::S17 {
            cx.now_playing = Some(Snapshot {
                kind: Some(Kind::Music),
                playing: true,
                queue_len: 1,
                item: Some(Item {
                    path: self.saver.to_string_lossy().into_owned(),
                    title: Some("Peixe Vivo".into()),
                    artist: Some("Cantigas de Minas".into()),
                    album: Some("Cantigas de Minas".into()),
                    headers: Vec::new(),
                    variants: Vec::new(),
                }),
                pos: 62.,
                dur: Some(135.),
                ..Snapshot::default()
            });
        }
        // S10b's Qualidade padrão: the R36S's (s10b-opcoes-video-qualidade).
        cx.prefs.quality = Some(crate::quality::Quality::Max480);
        // The choices S08f, S08g, S10b and S10c show.
        cx.settings = crate::settings::Settings {
            eq: "rock".into(),
            shuffle: id == ScreenId::S10c,
            repeat: if id == ScreenId::S10c {
                archr_player_proto::Repeat::All
            } else {
                archr_player_proto::Repeat::Off
            },
            sleep_minutes: if id == ScreenId::S08g { 30 } else { 0 },
            locked: id == ScreenId::S09g,
            ..crate::settings::Settings::default()
        };
        // S10f's saved city, not shown in the bar (the mock-up's toggle).
        let bh = crate::weather::Location {
            city: "Belo Horizonte".into(),
            lat: -19.92,
            lon: -43.94,
            tz: "America/Sao_Paulo".into(),
            source: crate::weather::LocSource::Manual,
        };
        cx.weather = crate::weather::WeatherStore {
            location: (matches!(
                id,
                ScreenId::S10f | ScreenId::S17 | ScreenId::S15a | ScreenId::S15c
            ) || home)
                .then(|| bh.clone()),
            in_status_bar: false,
        };
        // S06's sky: 27°, partly cloudy, 29° / 18°, rain from 17 h.
        cx.forecast = (home || id == ScreenId::S17).then(|| {
            let hour = |hour, code, temp_c| crate::weather::Hour { hour, code, temp_c };
            crate::weather::Forecast {
                place: bh,
                now: crate::weather::Now {
                    temp_c: 27,
                    code: 2,
                    hi: 29,
                    lo: 18,
                    hours: [
                        hour(15, 2, 28),
                        hour(16, 2, 27),
                        hour(17, 61, 25),
                        hour(18, 61, 23),
                    ],
                    at: std::time::SystemTime::now(),
                },
            }
        });
        self.radio(cx, id);
        self.iptv(cx, id);
        Self::adult(cx, id);
        cx.pending = match id {
            ScreenId::S07e => Some(Open::Album {
                artist: "Milton e Lô".into(),
                album: "Clube".into(),
            }),
            ScreenId::S07f => Some(Open::Folder(self.root.join("storage/roms/music/MPB"))),
            ScreenId::S07i => Some(Open::Search {
                from: ScreenId::S07a,
                query: "elis".into(),
            }),
            ScreenId::S08e => Some(Open::Bands(Box::new(spectrum_bands()))),
            // S17: music at an everyday level under the lyrics.
            ScreenId::S17 => Some(Open::Bands(Box::new(spectrum_bands().map(|b| b * 0.5)))),
            ScreenId::S11c => Some(Open::Search {
                from: ScreenId::S11a,
                query: "mpb".into(),
            }),
            ScreenId::S12b | ScreenId::S12c => Some(Open::IptvGroup("g:Notícias".into())),
            ScreenId::S12g => Some(Open::Url(
                "https://iptv-org.github.io/iptv/countries/br.m3u".into(),
            )),
            ScreenId::S12k => Some(Open::Search {
                from: ScreenId::S12a,
                query: "tv".into(),
            }),
            // S40a: the mock-up is Arquivos opened by the launcher ("Módulos").
            ScreenId::S40a => Some(Open::Arquivos(crate::arquivos::Shared(
                crate::arquivos::Arquivos::open(cx, true).shared(),
            ))),
            // S40b: the same, with the mock-up's storages.
            ScreenId::S40b => Some(Open::Arquivos(crate::arquivos::Shared(
                Self::arquivos_places(cx).shared(),
            ))),
            // S40c, S40d, S40l: the menus over S40a's panes; S40o: the name
            // of a new text file.
            ScreenId::S40c | ScreenId::S40d | ScreenId::S40l | ScreenId::S40o => {
                let mut a = Self::arquivos_posed(cx);
                if id == ScreenId::S40o {
                    a.ask_new_file(crate::files::props::Template::Txt);
                }
                Some(Open::Arquivos(crate::arquivos::Shared(a.shared())))
            }
            // S40g: Apagar… on three items of roms/snes.
            ScreenId::S40g => Some(Open::Arquivos(crate::arquivos::Shared(
                Self::arquivos_deleting(cx).shared(),
            ))),
            // S40i: Permissões on ports/cuphead/start.sh.
            ScreenId::S40i => Some(Open::Arquivos(crate::arquivos::Shared(
                Self::arquivos_props(cx).shared(),
            ))),
            // S40h, S40q: the editor on Cuphead's start script; S40m: the
            // warning for retroarch.cfg.
            ScreenId::S40h | ScreenId::S40q | ScreenId::S40m => Some(Open::Arquivos(
                crate::arquivos::Shared(Self::arquivos_editing(cx, id).shared()),
            )),
            // S40n: Cuphead's start script running.
            ScreenId::S40n => Some(Open::Arquivos(crate::arquivos::Shared(
                Self::arquivos_output(cx).shared(),
            ))),
            // S40k: Buscar "mario" em roms/snes.
            ScreenId::S40k => Some(Open::Arquivos(crate::arquivos::Shared(
                Self::arquivos_searching(cx).shared(),
            ))),
            // S40j: the trash with the mock-up's six items.
            ScreenId::S40j => Some(Open::Arquivos(crate::arquivos::Shared(
                Self::arquivos_trash(cx).shared(),
            ))),
            // S40e, S40f: a paste of five games from roms/snes into
            // roms/gba, its figures and its question posed (nothing is
            // copied).
            ScreenId::S40e | ScreenId::S40f => Some(Open::Arquivos(crate::arquivos::Shared(
                Self::arquivos_pasting(cx, id).shared(),
            ))),
            // S16i: 418 of 652 MB, 12,4 MB/s, 19 s left (nothing is copied).
            ScreenId::S16i => Some(Open::FileProgress(crate::files::ops::Progress {
                bytes: 418 * 1_048_576,
                total: 652 * 1_048_576,
                items: 1,
                total_items: 2,
                current: "Trilha Serra do Cipó.mkv".into(),
                speed: 13_002_342,
                eta: Some(std::time::Duration::from_secs(19)),
                ..Default::default()
            })),
            // S16b: Fotos 2025.zip (312 MB): two folders and the mock-up's
            // files (7-Zip is not run: the listing is given).
            ScreenId::S16b => {
                let entry =
                    |path: String, size: u64, dir: bool| crate::files::archive::ArchiveEntry {
                        path,
                        size,
                        dir,
                        encrypted: false,
                        link: false,
                    };
                let mut entries = vec![
                    entry("Natal".into(), 0, true),
                    entry("Praia".into(), 0, true),
                ];
                entries.extend(
                    (0..48).map(|i| entry(format!("Natal/foto-{i:02}.jpg"), 3_000_000, false)),
                );
                entries.extend(
                    (0..112).map(|i| entry(format!("Praia/foto-{i:03}.jpg"), 3_000_000, false)),
                );
                for (name, size) in [
                    ("IMG_0412.jpg", 3_250_000),
                    ("IMG_0413.jpg", 2_940_000),
                    ("IMG_0420.jpg", 3_570_000),
                    ("VID_0021.mp4", 84 * 1_048_576),
                    ("leia-me.txt", 1_024),
                ] {
                    entries.push(entry(name.into(), size, false));
                }
                Some(Open::ArchiveListed {
                    path: self.root.join("storage/roms/Fotos 2025.zip"),
                    size: 312 * 1_048_576,
                    entries,
                })
            }
            // S16d: the list of the mock-up's Rádios favoritas.m3u.
            ScreenId::S16d => Some(Open::File(
                self.root.join("storage/roms/Rádios favoritas.m3u"),
            )),
            // S15b: "belo" typed and searched.
            ScreenId::S15b => Some(Open::Search {
                from: ScreenId::S15a,
                query: "belo".into(),
            }),
            // S00: Biblioteca and Rádio ready, IPTV still on its way.
            ScreenId::S00 => Some(Open::SplashAt(2)),
            // S02: page 2 of 5, opened from Options.
            ScreenId::S02 => Some(Open::Terms {
                page: 1,
                from: ScreenId::S10a,
            }),
            // S31c: the mock-up's first twelve characters typed.
            ScreenId::S31c => Some(Open::SpotifyTyped("7f3a9c04e1b2".into())),
            // S33b: the liked songs; S33c: "céu" searched.
            ScreenId::S33b => Some(Open::SpotifyLiked),
            ScreenId::S33c => Some(Open::SpotifySearch("céu".into())),
            // s33e: Lua Serena; s33f: Horizonte Baixo; s33k: a playlist of
            // someone else's; s33l: Viagem de carro, the user's.
            ScreenId::S33e => Some(Open::SpotifyArtist(crate::spotify::webapi::Artist {
                id: "fixtureart0".into(),
                uri: "spotify:artist:fixtureart0".into(),
                name: SP_ARTISTS[0].1.into(),
                image: Some(format!("{SPOTIFY_COVERS}{}", SP_ARTISTS[0].0)),
            })),
            ScreenId::S33f => Some(Open::SpotifyAlbum(crate::spotify::webapi::Album {
                id: "fixturealb0".into(),
                uri: "spotify:album:fixturealb0".into(),
                name: SP_ALBUMS[0].1.into(),
                artists: SP_ALBUMS[0].2.into(),
                image: Some(format!("{SPOTIFY_COVERS}{}", SP_ALBUMS[0].0)),
                ..Default::default()
            })),
            ScreenId::S18b => Some(Open::SmartDevice("luz-sala".into())),
            ScreenId::S33k => Some(Open::SpotifyPlaylist(crate::spotify::webapi::Playlist {
                id: "fixturefollowed".into(),
                uri: "spotify:playlist:fixturefollowed".into(),
                name: "Sábado de Manhã".into(),
                total: 40,
                image: Some(format!("{SPOTIFY_COVERS}portas")),
                owner: "Rádio Aurora".into(),
                description: "Para acordar devagar, com café e janela aberta.".into(),
            })),
            ScreenId::S33l => Some(Open::SpotifyPlaylist(crate::spotify::webapi::Playlist {
                id: "fixturepl0".into(),
                uri: "spotify:playlist:fixturepl0".into(),
                name: SP_PLAYLISTS[0].0.into(),
                total: SP_PLAYLISTS[0].1,
                image: Some(format!(
                    "{SPOTIFY_COVERS}mosaic-{}",
                    SP_PLAYLISTS[0].2.join(".")
                )),
                ..Default::default()
            })),
            id => crate::screens::spotify::SetupView::of(id).map(Open::Spotify),
        };
        Self::spotify(cx, id);
        self.spotify_play(cx, id);
        if id == ScreenId::S19 {
            cx.transfer = std::sync::Arc::new(|_, _| {
                Ok(Box::new(MockTransfer { sent: false }) as Box<dyn crate::transfer::Transfer>)
            });
        }
        Self::smart(cx, id);
        if id == ScreenId::S20 {
            // The mock-up's console (`tools.js`, s20).
            cx.diag.source = std::sync::Arc::new(|_, _| crate::diag::Status {
                mini: crate::diag::MiniState::Active,
                audio: Some("PipeWire".into()),
                wifi: Some(("Casa".into(), [192, 168, 3, 14].into())),
                battery: Some((87, Some(3.98))),
                cpu: Some((1296, Some(52.))),
                brightness: Some(80),
                free: Some(((21.4 * f64::from(1u32 << 30)) as u64, 58 << 30)),
            });
        }
    }

    /// Casa Smart (S18a-S18d, and the home's card): the mock-up's six
    /// devices (`tools.js`, `DEV`) as the daemon would list them, or its
    /// QR for S18d and the saved code for S18c. A recording link stands
    /// for the daemon (the screens ask it for the list).
    fn smart(cx: &mut Cx, id: ScreenId) {
        use archr_player_proto::{TuyaCategory as C, TuyaInfo, TuyaRow, TuyaState};
        use ScreenId::{S06a, S06b, S18a, S18b, S18c, S18d};
        let home = matches!(id, S06a | S06b);
        if !home && !matches!(id, S18a | S18b | S18c | S18d) {
            return;
        }
        let dev =
            |id: &str, name: &str, room: &str, category, on: Option<bool>, state: &str| TuyaRow {
                id: id.into(),
                name: name.into(),
                room: room.into(),
                category,
                online: true,
                on,
                state: state.into(),
                ..TuyaRow::default()
            };
        let mut rows = vec![
            TuyaRow {
                bright: Some(800),
                color_temp: Some(380),
                countdown: Some(1800),
                ..dev(
                    "luz-sala",
                    "Luz da sala",
                    "Sala",
                    C::Light,
                    Some(true),
                    "80%",
                )
            },
            dev("abajur", "Abajur", "Quarto", C::Light, Some(false), ""),
            dev("tomada-tv", "Tomada da TV", "Sala", C::Plug, Some(true), ""),
            TuyaRow {
                ac_set: Some(23),
                ..dev(
                    "ar",
                    "Ar-condicionado",
                    "Quarto",
                    C::Climate,
                    Some(true),
                    "23 °C",
                )
            },
            dev(
                "porta",
                "Porta da frente",
                "Entrada",
                C::Other,
                None,
                "fechada",
            ),
            dev("varanda", "Varanda", "Varanda", C::Light, Some(false), ""),
        ];
        let (state, list) = match id {
            S18c => (TuyaState::NotLinked, Vec::new()),
            S18d => (
                TuyaState::Linking {
                    qr: "tuyaSmart--qrLogin?token=Fx3k9QwA7dLm2PzR8cVn4TyB".into(),
                },
                Vec::new(),
            ),
            _ => (TuyaState::Ready, std::mem::take(&mut rows)),
        };
        cx.daemon = crate::daemon::DaemonLink::recording();
        // The home keeps what plays (its player panel).
        let playing = cx.now_playing.take().unwrap_or_default();
        cx.now_playing = Some(Snapshot {
            tuya: Some(TuyaInfo {
                state,
                user_code: "SL7Q2".into(),
                rows: list,
            }),
            ..playing
        });
    }

    /// The Spotify screens (S30a-S34b): the mock-ups' key page (address,
    /// PIN), a download standing at 64 %, S31e's name and date.
    fn spotify(cx: &mut Cx, id: ScreenId) {
        use ScreenId::*;
        if !matches!(
            id,
            S30a | S30b | S31a | S31b | S31c | S31d | S31e | S31f | S34a | S34b | S10m
        ) {
            return;
        }
        cx.spotify = spotify_env();
        if id == S31e {
            // 9 March 2027, noon UTC.
            let until = 20_886 * 86_400 + 12 * 3_600;
            cx.now_playing = Some(Snapshot {
                spotify: Some(archr_player_proto::SpotifyInfo {
                    state: archr_player_proto::SpotifyState::Waiting,
                    device: SPOTIFY_DEVICE.into(),
                    controller: None,
                    cover: None,
                    album: None,
                    year: None,
                    valid_until: Some(until),
                    repeat_context: false,
                    queue: Vec::new(),
                    keep_in_games: false,
                }),
                stopped: true,
                ..Snapshot::default()
            });
        }
    }
}

impl Mockups {
    /// Spotify set up (S32a-S32c, S34c-S34e, S10k): a build and a key
    /// under the fixture's root, the daemon's state as each mock-up draws
    /// it, covers from a network of painted squares. Every other screen
    /// sees Spotify not set up (S30a, the setup, Options' eight sections).
    fn spotify_play(&self, cx: &mut Cx, id: ScreenId) {
        use archr_player_proto::{SpotifyInfo, SpotifyState};
        use ScreenId::*;
        let root = cx.at(crate::spotify::ROOT_PATH);
        if !matches!(
            id,
            S32a | S32b
                | S32c
                | S34c
                | S34d
                | S34e
                | S10k
                | S33a
                | S33b
                | S33c
                | S33d
                | S33e
                | S33f
                | S33g
                | S33h
                | S33i
                | S33j
                | S33k
                | S33l
                | S33m
                | S33n
        ) {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        let made = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(root.join("current"))?;
            std::fs::write(root.join("current/soloist"), b"")?;
            std::fs::create_dir_all(root.join("data/credentials"))?;
            std::fs::write(root.join("data/credentials/api_key"), b"")
        })();
        if let Err(e) = made {
            log::warn!("fixture: {}: {e}", root.display());
        }
        // The library linked (S10k's "Conectada", S33a-S33c), not on S33d;
        // the Web API answers with the mock-ups' playlists and songs.
        let _ = crate::spotify::webapi::forget(&root);
        if !matches!(
            id,
            S32a | S32b | S32c | S34c | S34d | S34e | S33d | S33m | S33n
        ) {
            let link = crate::spotify::webapi::Link {
                client_id: "fixture".into(),
                tokens: crate::spotify::webapi::Tokens {
                    access: "fixture".into(),
                    refresh: "fixture".into(),
                    expires_at: u64::MAX / 2,
                    first_login: 0,
                },
            };
            if let Err(e) = crate::spotify::webapi::save(&root, &link) {
                log::warn!("fixture: {}: {}", root.display(), e.kind());
            }
        }
        cx.spotify.web = crate::spotify::library::Web::new(
            std::sync::Arc::new(MockWebApi),
            crate::spotify::webapi::Endpoints::spotify(),
        );
        // s33m: the Client ID came, the phone's login awaited; s33n: no
        // network for the phone.
        cx.spotify.link_page = match id {
            S33n => std::sync::Arc::new(|_, _| Err(std::io::Error::other("no route"))),
            _ => {
                let give = id == S33m;
                std::sync::Arc::new(move |_, _| {
                    Ok(Box::new(MockLinkPage { give }) as Box<dyn crate::spotify::Pairing>)
                })
            }
        };
        cx.net = std::sync::Arc::new(crate::net::Net::new(
            std::sync::Arc::new(SpotifyCovers),
            self.root.join(format!("cache-{}", id.code())),
            1 << 20,
        ));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let info = |state| SpotifyInfo {
            state,
            device: SPOTIFY_DEVICE.into(),
            controller: None,
            cover: None,
            album: None,
            year: None,
            // 9 March 2027, noon UTC (S10k's "vale até 9 mar 2027").
            valid_until: Some(20_886 * 86_400 + 12 * 3_600),
            repeat_context: false,
            queue: Vec::new(),
            keep_in_games: false,
        };
        let track = |key: &str, state, playing, pos| {
            let (_, title, artist, len, album, _) = SONGS
                .iter()
                .find(|s| s.0 == key)
                .copied()
                .unwrap_or(SONGS[0]);
            Snapshot {
                kind: Some(Kind::Spotify),
                playing,
                queue_len: 1,
                item: Some(Item {
                    path: format!("spotify:track:fixture{key}"),
                    title: Some(title.into()),
                    artist: Some(artist.into()),
                    album: Some(album.into()),
                    headers: Vec::new(),
                    variants: Vec::new(),
                }),
                pos,
                dur: Some(f64::from(len)),
                volume: 70,
                shuffle: true,
                spotify: Some(SpotifyInfo {
                    cover: Some(format!("{SPOTIFY_COVERS}{key}")),
                    album: Some(album.into()),
                    ..info(state)
                }),
                ..Snapshot::default()
            }
        };
        let waiting = |state| Snapshot {
            spotify: Some(info(state)),
            stopped: true,
            ..Snapshot::default()
        };
        cx.now_playing = Some(match id {
            // Sina at 2:11 of 4:12; the mock-up's "LUZ · 1982" (Soloist
            // itself gives no year).
            S32b => {
                let mut s = track("luz", SpotifyState::Active, true, 131.);
                if let Some(i) = s.spotify.as_mut() {
                    i.year = Some(1982);
                }
                s
            }
            // Caju at 1:35 of 5:16, on another device.
            S34e => track("caju", SpotifyState::Elsewhere, false, 95.),
            // 38 %, the build in use expired a minute ago.
            S34c => {
                let mut s = waiting(SpotifyState::Renewing { pct: 38 });
                if let Some(i) = s.spotify.as_mut() {
                    i.valid_until = Some(now.saturating_sub(60));
                }
                s
            }
            S34d => waiting(SpotifyState::Offline),
            // Sina playing here (the library's now-playing and S33b's bars).
            S33a | S33b | S33c => track("luz", SpotifyState::Active, true, 131.),
            // Farol do Morro (s33g-s33l's now-playing); s33f: the album's
            // first song.
            S33e | S33g | S33h | S33i | S33j | S33k | S33l | S33f => {
                let (uri, title, artist, album, key, len) = if id == S33f {
                    (
                        "spotify:track:fixturealbt0",
                        SP_ALBUM_TRACKS[0].0,
                        SP_ALBUMS[0].2,
                        SP_ALBUMS[0].1,
                        SP_ALBUMS[0].0,
                        SP_ALBUM_TRACKS[0].1,
                    )
                } else {
                    let t = SP_FTRACKS[0];
                    (
                        "spotify:track:fixtureft0",
                        t.1,
                        t.2,
                        "Noite Clara",
                        t.0,
                        t.3,
                    )
                };
                let mut s = track("luz", SpotifyState::Active, true, 60.);
                s.item = Some(Item {
                    path: uri.into(),
                    title: Some(title.into()),
                    artist: Some(artist.into()),
                    album: Some(album.into()),
                    headers: Vec::new(),
                    variants: Vec::new(),
                });
                s.dur = Some(f64::from(len));
                if let Some(i) = s.spotify.as_mut() {
                    i.cover = Some(format!("{SPOTIFY_COVERS}{key}"));
                    i.album = Some(album.into());
                }
                s
            }
            _ => waiting(SpotifyState::Waiting),
        });
    }
}

/// Where the captures' Spotify covers come from (any host would do: the
/// fixture's network answers it).
const SPOTIFY_COVERS: &str = "https://i.scdn.co/image/fixture-";

/// The captures' Spotify covers: a painted square per song key.
struct SpotifyCovers;

impl archr_scraper::Http for SpotifyCovers {
    fn get(
        &self,
        url: &str,
        _limit: u64,
        _cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<archr_scraper::Response, archr_scraper::NetError> {
        use image::ImageEncoder;
        let Some(key) = url.strip_prefix(SPOTIFY_COVERS) else {
            return Err(archr_scraper::NetError::Failed);
        };
        // A playlist's picture: Spotify's 2x2 mosaic of four covers.
        let img = match key.strip_prefix("mosaic-") {
            Some(keys) => {
                let parts: Vec<image::RgbaImage> =
                    keys.split('.').map(|k| paint(k, 150, 150)).collect();
                image::RgbaImage::from_fn(300, 300, |x, y| {
                    let n = (y / 150 * 2 + x / 150) as usize;
                    parts.get(n).map_or(image::Rgba([0, 0, 0, 255]), |p| {
                        *p.get_pixel(x % 150, y % 150)
                    })
                })
            }
            None => paint(key, 300, 300),
        };
        let mut body = Vec::new();
        image::codecs::png::PngEncoder::new(&mut body)
            .write_image(img.as_raw(), 300, 300, image::ExtendedColorType::Rgba8)
            .map_err(|_| archr_scraper::NetError::Failed)?;
        Ok(archr_scraper::Response { status: 200, body })
    }
}

/// The mock-ups' library (`spotify.js`, TRACKS and PLAYLISTS) as the Web
/// API answers it.
struct MockWebApi;

/// `spotify.js`, TRACKS: key, title, artist, length.
const SP_TRACKS: [(&str, &str, &str, u32); 10] = [
    ("luz", "Sina", "Djavan", 252),
    ("caju", "Caju", "Liniker", 316),
    ("portas", "Calma", "Marisa Monte", 221),
    ("refazenda", "Refazenda", "Gilberto Gil", 202),
    ("baiana", "Lucro", "BaianaSystem", 238),
    ("anavitoria", "Trevo", "Anavitória", 199),
    ("ceu", "Malemolência", "Céu", 220),
    ("milcoisas", "Realmente Lindo", "Tim Bernardes", 226),
    ("racional", "Imunização Racional", "Tim Maia", 237),
    (
        "tabua",
        "Os Alquimistas Estão Chegando",
        "Jorge Ben Jor",
        171,
    ),
];

/// `spotify.js`, PLAYLISTS: name, songs, the mosaic's covers.
const SP_PLAYLISTS: [(&str, u32, [&str; 4]); 6] = [
    ("Viagem de carro", 64, ["caju", "baiana", "tabua", "luz"]),
    (
        "Samba de domingo",
        38,
        ["refazenda", "clube", "racional", "elis"],
    ),
    (
        "Para estudar",
        51,
        ["milcoisas", "ceu", "anavitoria", "peixe"],
    ),
    ("Pra correr", 27, ["baiana", "fatal", "caju", "racional"]),
    ("Anos 70", 112, ["transa", "clube", "elis", "fatal"]),
    ("Acústico", 19, ["anavitoria", "portas", "milcoisas", "luz"]),
];

fn sp_image(key: &str) -> serde_json::Value {
    serde_json::json!([{"url": format!("{SPOTIFY_COVERS}{key}"), "width": 300, "height": 300}])
}

fn sp_track(key: &str, title: &str, artist: &str, secs: u32) -> serde_json::Value {
    serde_json::json!({
        "uri": format!("spotify:track:fixture{key}"),
        "name": title,
        "artists": [{"name": artist}],
        "album": {"name": title, "images": sp_image(key)},
        "duration_ms": u64::from(secs) * 1000,
    })
}

impl crate::spotify::webapi::Api for MockWebApi {
    fn send(
        &self,
        req: &crate::spotify::webapi::Req,
    ) -> Result<crate::spotify::webapi::Resp, archr_scraper::NetError> {
        use serde_json::json;
        let Some(path) = req.url.strip_prefix("https://api.spotify.com/v1") else {
            return Err(archr_scraper::NetError::Failed);
        };
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let body = match path {
            "/me/playlists" => json!({
                "items": SP_PLAYLISTS.iter().enumerate().map(|(i, (name, n, keys))| json!({
                    "id": format!("fixturepl{i}"),
                    "uri": format!("spotify:playlist:fixturepl{i}"),
                    "name": name,
                    "items": {"total": n},
                    "images": sp_image(&format!("mosaic-{}", keys.join("."))),
                })).collect::<Vec<_>>(),
                "total": SP_PLAYLISTS.len(),
            }),
            "/me/tracks" => {
                let n = if query.contains("limit=1&") {
                    1
                } else {
                    SP_TRACKS.len()
                };
                json!({
                    "items": SP_TRACKS.iter().take(n).map(|(k, t, a, s)| json!({
                        "track": sp_track(k, t, a, *s),
                    })).collect::<Vec<_>>(),
                    "total": 248,
                })
            }
            // An artist's songs (s33e).
            "/search" if query.contains("type=track&") => json!({
                "tracks": {"items": SP_ARTIST_SONGS.iter().enumerate().map(|(i, (k, t, al, s))| {
                    let mut v = sp_track_id(&format!("fixtureas{i}"), k, t, SP_ARTISTS[0].1, *s, al);
                    v["artists"] = json!([{"id": "fixtureart0", "name": SP_ARTISTS[0].1}]);
                    v
                }).collect::<Vec<_>>()},
            }),
            "/search" => json!({
                "tracks": {"items": [
                    sp_track("ceu", "Malemolência", "Céu", 220),
                    sp_track("anavitoria", "Varanda Suspensa", "Céu", 200),
                ]},
                "albums": {"items": [{
                    "uri": "spotify:album:fixturevagarosa",
                    "name": "Vagarosa",
                    "artists": [{"name": "Céu"}],
                    "images": sp_image("peixe"),
                }]},
                "artists": {"items": [{
                    "uri": "spotify:artist:fixtureceu",
                    "name": "Céu",
                    "images": sp_image("luz"),
                }]},
            }),
            "/playlists/fixturepl0/items" => json!({
                "items": SP_FTRACKS.iter().enumerate().map(|(i, (k, t, a, s))| json!({
                    "item": sp_track_id(&format!("fixtureft{i}"), k, t, a, *s, "Noite Clara"),
                })).collect::<Vec<_>>(),
                "total": SP_FTRACKS.len(),
            }),
            // A playlist the user follows: Spotify lists no tracks.
            "/playlists/fixturefollowed/items" => {
                return Ok(crate::spotify::webapi::Resp {
                    status: 403,
                    retry_after: None,
                    body: b"{}".to_vec(),
                })
            }
            "/me/albums" => json!({
                "items": SP_ALBUMS.iter().enumerate().map(|(i, a)| json!({
                    "album": sp_album(i, a),
                })).collect::<Vec<_>>(),
                "total": SP_ALBUMS.len(),
            }),
            "/me/following" => json!({"artists": {
                "items": SP_ARTISTS.iter().enumerate().map(|(i, (k, n, _))| json!({
                    "id": format!("fixtureart{i}"),
                    "uri": format!("spotify:artist:fixtureart{i}"),
                    "name": n,
                    "images": sp_image(k),
                })).collect::<Vec<_>>(),
                "cursors": {"after": null},
                "total": SP_ARTISTS.len(),
            }}),
            "/me/player/recently-played" => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                json!({"items": SP_FTRACKS.iter().take(7).enumerate().map(|(i, (k, t, a, s))| json!({
                    "track": sp_track_id(&format!("fixtureft{i}"), k, t, a, *s, "Noite Clara"),
                    "played_at": iso(now.saturating_sub(SP_AGO[i])),
                    "context": if i == 1 {
                        json!({"type": "playlist", "uri": "spotify:playlist:fixturepl0"})
                    } else {
                        serde_json::Value::Null
                    },
                })).collect::<Vec<_>>()})
            }
            p if p.starts_with("/albums/") => {
                let a = SP_ALBUMS[0];
                let mut v = sp_album(0, &a);
                v["total_tracks"] = json!(SP_ALBUM_TRACKS.len());
                v["tracks"] = json!({
                    "items": SP_ALBUM_TRACKS.iter().enumerate().map(|(i, (t, s))| json!({
                        "uri": format!("spotify:track:fixturealbt{i}"),
                        "name": t,
                        "artists": [{"name": a.2}],
                        "duration_ms": u64::from(*s) * 1000,
                    })).collect::<Vec<_>>(),
                    "total": SP_ALBUM_TRACKS.len(),
                });
                v
            }
            p if p.starts_with("/artists/") && p.ends_with("/albums") => {
                let id = p
                    .trim_start_matches("/artists/")
                    .trim_end_matches("/albums");
                let n: usize = id.trim_start_matches("fixtureart").parse().unwrap_or(0);
                let total = SP_ARTISTS.get(n).map_or(0, |a| a.2);
                json!({
                    "items": SP_SHELF.iter().enumerate().map(|(i, (k, name, when))| json!({
                        "id": format!("fixtureshelf{i}"),
                        "uri": format!("spotify:album:fixtureshelf{i}"),
                        "name": name,
                        "album_type": if *when == "Single" { "single" } else { "album" },
                        "release_date": if *when == "Single" { "2020" } else { when },
                        "total_tracks": 10,
                        "artists": [{"name": SP_ARTISTS[0].1}],
                        "images": sp_image(k),
                    })).collect::<Vec<_>>(),
                    "total": total,
                })
            }
            p if p.starts_with("/artists/") => {
                let id = p.trim_start_matches("/artists/");
                let n: usize = id.trim_start_matches("fixtureart").parse().unwrap_or(0);
                let (k, name, _) = SP_ARTISTS.get(n).copied().unwrap_or(SP_ARTISTS[0]);
                json!({"id": id, "uri": format!("spotify:artist:{id}"), "name": name, "images": sp_image(k)})
            }
            _ => return Err(archr_scraper::NetError::Failed),
        };
        Ok(crate::spotify::webapi::Resp {
            status: 200,
            retry_after: None,
            body: body.to_string().into_bytes(),
        })
    }
}

/// `spotify.js`, ARTISTS: picture, name, releases.
const SP_ARTISTS: [(&str, &str, u32); 8] = [
    ("ceu", "Lua Serena", 9),
    ("tabua", "Banda Maré Alta", 6),
    ("fatal", "Nina Vento", 4),
    ("peixe", "Quarteto Aurora", 12),
    ("baiana", "Os Ladrilhos", 7),
    ("anavitoria", "Clara Brisa", 3),
    ("racional", "Trio Areia", 5),
    ("refazenda", "Rio Vermelho", 8),
];

/// `spotify.js`, ALBUMS: cover, title, artist, year.
const SP_ALBUMS: [(&str, &str, &str, &str); 7] = [
    ("peixe", "Horizonte Baixo", "Quarteto Aurora", "2023"),
    ("caju", "Fruta do Quintal", "Clara Brisa", "2021"),
    ("tabua", "Maré de Março", "Banda Maré Alta", "2019"),
    ("luz", "Noite Clara", "Lua Serena", "2024"),
    ("transa", "Linha Torta", "Os Ladrilhos", "2018"),
    ("clube", "Esquina Azul", "Trio Areia", "2022"),
    ("milcoisas", "Varal", "Nina Vento", "2020"),
];

/// `spotify.js`, FTRACKS: cover, title, artist, length.
const SP_FTRACKS: [(&str, &str, &str, u32); 9] = [
    ("luz", "Farol do Morro", "Lua Serena", 228),
    ("caju", "Quintal de Domingo", "Clara Brisa", 245),
    ("tabua", "Vento Sul", "Banda Maré Alta", 192),
    ("peixe", "Horizonte Baixo", "Quarteto Aurora", 301),
    ("transa", "Ladrilho Solto", "Os Ladrilhos", 178),
    ("milcoisas", "Roupa no Varal", "Nina Vento", 213),
    ("clube", "Esquina Azul", "Trio Areia", 261),
    ("refazenda", "Correnteza", "Rio Vermelho", 220),
    ("ceu", "Lua de Papel", "Lua Serena", 207),
];

/// s33j's "agora", "há 4 min" ... in seconds before now.
const SP_AGO: [u64; 7] = [30, 240, 540, 3_600, 90_000, 93_600, 180_000];

/// s33f: Horizonte Baixo's eight named songs and three more (11 songs,
/// 44 min).
const SP_ALBUM_TRACKS: [(&str, u32); 11] = [
    ("Horizonte Baixo", 301),
    ("Linha d’Água", 224),
    ("Barco de Papel", 258),
    ("Neblina", 189),
    ("Cais Vazio", 276),
    ("Ressaca", 177),
    ("Areia Fina", 231),
    ("Volta", 242),
    ("Maré Cheia", 247),
    ("Farol Apagado", 248),
    ("Último Porto", 247),
];

/// s33e: Lua Serena's songs (cover, title, album, length) and shelf.
const SP_ARTIST_SONGS: [(&str, &str, &str, u32); 5] = [
    ("luz", "Farol do Morro", "Noite Clara", 228),
    ("ceu", "Lua de Papel", "Noite Clara", 207),
    ("peixe", "Maré Mansa", "Agosto", 250),
    ("milcoisas", "Janela Aberta", "Agosto", 182),
    ("fatal", "Último Bonde", "Bonde", 169),
];
const SP_SHELF: [(&str, &str, &str); 4] = [
    ("luz", "Noite Clara", "2024"),
    ("peixe", "Agosto", "2022"),
    ("fatal", "Bonde", "Single"),
    ("ceu", "Primeira", "2019"),
];

fn sp_track_id(
    id: &str,
    key: &str,
    title: &str,
    artist: &str,
    secs: u32,
    album: &str,
) -> serde_json::Value {
    serde_json::json!({
        "uri": format!("spotify:track:{id}"),
        "name": title,
        "artists": [{"name": artist}],
        "album": {"name": album, "images": sp_image(key)},
        "duration_ms": u64::from(secs) * 1000,
    })
}

fn sp_album(i: usize, (k, t, a, y): &(&str, &str, &str, &str)) -> serde_json::Value {
    serde_json::json!({
        "id": format!("fixturealb{i}"),
        "uri": format!("spotify:album:fixturealb{i}"),
        "name": t,
        "album_type": "album",
        "release_date": y,
        "total_tracks": 11,
        "artists": [{"name": a}],
        "images": sp_image(k),
    })
}

/// Unix seconds as the Web API writes them (`2026-12-15T11:56:00Z`).
fn iso(t: u64) -> String {
    let (y, m, d) = crate::screens::spotify::civil(t / 86_400);
    let s = t % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

/// S33d's page: 192.168.3.14:8080, PIN 305 664 (the mock-up's); `give`:
/// the Client ID arrives at the first look (s33m).
struct MockLinkPage {
    give: bool,
}

impl crate::spotify::Pairing for MockLinkPage {
    fn poll(&mut self) -> Option<crate::spotify::pair::Received> {
        std::mem::take(&mut self.give)
            .then(|| crate::spotify::pair::Received::ClientId("0".repeat(32)))
    }
    fn url(&self) -> String {
        "http://192.168.3.14:8080/?p=305664".into()
    }
    fn address(&self) -> String {
        "192.168.3.14:8080".into()
    }
    fn pin(&self) -> String {
        "305 664".into()
    }
    fn change_pin(&mut self) -> String {
        self.pin()
    }
    fn running(&self) -> bool {
        true
    }
}

/// S19's page (`tools.js`): 192.168.3.14:8080, PIN 482 917, and the two
/// files that came, Ensaio.mp4 then Caju.flac (the newest first).
struct MockTransfer {
    sent: bool,
}

impl crate::transfer::Transfer for MockTransfer {
    fn poll(&mut self) -> Vec<crate::transfer::TransferEvent> {
        use crate::transfer::{Category, TransferEvent::Received};
        if std::mem::replace(&mut self.sent, true) {
            return Vec::new();
        }
        vec![
            Received {
                name: "Ensaio.mp4".into(),
                bytes: 182 << 20,
                category: Category::Videos,
            },
            Received {
                name: "Caju.flac".into(),
                bytes: 38 << 20,
                category: Category::Music,
            },
        ]
    }
    fn url(&self) -> String {
        "http://192.168.3.14:8080/#p=482917".into()
    }
    fn address(&self) -> String {
        "192.168.3.14:8080".into()
    }
    fn pin(&self) -> String {
        "482 917".into()
    }
    fn new_pin(&mut self) -> String {
        self.pin()
    }
    fn running(&self) -> bool {
        true
    }
}

/// The console's name in the mock-ups (`spotify.js`, DEVICE).
pub const SPOTIFY_DEVICE: &str = "ArcherOS (R36S)";

/// The mock-ups' key page: 192.168.3.14:8080, PIN 482 917.
struct MockPage;

impl crate::spotify::Pairing for MockPage {
    fn poll(&mut self) -> Option<crate::spotify::pair::Received> {
        None
    }
    fn url(&self) -> String {
        "http://192.168.3.14:8080/?p=482917".into()
    }
    fn address(&self) -> String {
        "192.168.3.14:8080".into()
    }
    fn pin(&self) -> String {
        "482 917".into()
    }
    fn change_pin(&mut self) -> String {
        self.pin()
    }
    fn running(&self) -> bool {
        true
    }
}

/// A download that stands at 64 % until it is cancelled (s31d).
struct MockInstaller;

impl crate::spotify::Installer for MockInstaller {
    fn install(
        &self,
        _: &Path,
        progress: &mut dyn FnMut(u8),
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<(), archr_playerd::spotify::install::InstallError> {
        progress(64);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !cancel.load(std::sync::atomic::Ordering::SeqCst) && std::time::Instant::now() < until
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(archr_playerd::spotify::install::InstallError::Cancelled)
    }
    fn set_key(
        &self,
        _: &Path,
        _: &str,
    ) -> Result<(), archr_playerd::spotify::install::InstallError> {
        Ok(())
    }
}

/// The Spotify seams of the captures: no network, no Soloist.
pub fn spotify_env() -> crate::spotify::Env {
    crate::spotify::Env {
        pair: std::sync::Arc::new(
            |_, _| Ok(Box::new(MockPage) as Box<dyn crate::spotify::Pairing>),
        ),
        installer: std::sync::Arc::new(MockInstaller),
        ..crate::spotify::Env::offline()
    }
}

impl Mockups {
    /// IPTV as S12a-S12k show it: the built-in list of the fixture (the
    /// mock-up's channels in Notícias), its guide at 14:32 on the
    /// console's clock, three favourites; S12f's two addresses and a
    /// file; S09f's NASA TV.
    fn iptv(&self, cx: &mut Cx, id: ScreenId) {
        let user = self.root.join(
            crate::iptv::user::USER_DIR
                .strip_prefix('/')
                .unwrap_or(crate::iptv::user::USER_DIR),
        );
        let _ = std::fs::remove_dir_all(&user);
        if matches!(id, ScreenId::S09f | ScreenId::S09h) {
            cx.iptv_live = vec![crate::iptv::Channel {
                name: "NASA TV".into(),
                url: "nasa-tv.m3u8".into(),
                logo: None,
                group: "Notícias".into(),
                tvg_id: None,
                source: crate::iptv::Source::Official,
                adult: false,
            }];
        }
        if matches!(id, ScreenId::S15a | ScreenId::S15b | ScreenId::S15c) {
            cx.net = std::sync::Arc::new(crate::net::Net::new(
                std::sync::Arc::new(WeatherNet),
                self.root.join(format!("cache-{}", id.code())),
                1 << 22,
            ));
            return;
        }
        if matches!(id, ScreenId::S14a | ScreenId::S14b | ScreenId::S14c) {
            cx.net = std::sync::Arc::new(crate::net::Net::new(
                std::sync::Arc::new(CrestArt),
                self.root.join(format!("cache-{}", id.code())),
                1 << 22,
            ));
            // The day and the match as the cache would hold them: the
            // screens read them like any answer, with no network.
            let cache = crate::screens::scores::cache_dir(cx);
            let day = scores_day();
            crate::scores::seed_day(
                &cache,
                crate::scores::Provider::Espn,
                &crate::screens::scores::zone(cx),
                &day,
            );
            cx.scores_link.pick = Some(day[0].clone());
            crate::scores::seed_detail(&cache, &day[0].id, &scores_detail());
            return;
        }
        if matches!(id, ScreenId::S13a | ScreenId::S13b) {
            cx.net = std::sync::Arc::new(crate::net::Net::new(
                std::sync::Arc::new(NewsArt),
                self.root.join(format!("cache-{}", id.code())),
                1 << 22,
            ));
            let sig = crate::news::signature(&cx.prefs.news, &cx.keys);
            cx.news_cache.put(
                cx.i18n.language(),
                crate::news::Filter::All,
                sig,
                crate::news::News {
                    articles: news_articles(id == ScreenId::S13b),
                    stale: false,
                },
                std::time::Instant::now(),
            );
            return;
        }
        if !matches!(
            id,
            ScreenId::S12a
                | ScreenId::S12b
                | ScreenId::S12c
                | ScreenId::S12d
                | ScreenId::S12e
                | ScreenId::S12f
                | ScreenId::S12g
                | ScreenId::S12k
                | ScreenId::S12l
        ) {
            return;
        }
        cx.net = std::sync::Arc::new(crate::net::Net::new(
            std::sync::Arc::new(IptvNet {
                guide: iptv_guide(),
            }),
            self.root.join(format!("cache-{}", id.code())),
            1 << 22,
        ));
        cx.iptv_now = Some(local_moment(14, 32).0);
        cx.iptv_guide = None;
        cx.iptv_tab = crate::screens::iptv::IptvTab::Channels;
        cx.iptv_favorites = Default::default();
        for i in 1..=3 {
            cx.iptv_favorites
                .toggle(&channel_url(&format!("Legislativo {i}")));
        }
        if id == ScreenId::S12f {
            let made = std::fs::create_dir_all(&user).and_then(|()| {
                let lines: String = IPTV_ADDRESSES
                    .iter()
                    .map(|(label, url, _)| format!("{label}\t{url}\n"))
                    .collect();
                std::fs::write(user.join(crate::iptv::user::PLAYLISTS), lines)?;
                std::fs::write(user.join("Lista da família.m3u"), iptv_list("Família", 42))
            });
            if let Err(e) = made {
                log::warn!("Archer Player: fixture: {e}");
            }
        }
    }

    /// The +18 tab open (S12i, S12j), as the mock-ups: unlocked with the
    /// PIN asked on opening and entered; S12j's videos from [`AdultNet`].
    /// Every other screen: locked, no network.
    fn adult(cx: &mut Cx, id: ScreenId) {
        if !matches!(id, ScreenId::S12i | ScreenId::S12j) {
            return;
        }
        cx.prefs.adult = crate::prefs::AdultPrefs {
            unlocked: true,
            declared_18: true,
            declared_at: Some(0),
            pin: Some(crate::prefs::hash_pin(&crate::prefs::DEFAULT_PIN, [7; 16])),
            pin_on_open: true,
            ..Default::default()
        };
        cx.adult_pin_ok = true;
        cx.adult_net =
            std::sync::Arc::new(crate::iptv::adult::adult_net(std::sync::Arc::new(AdultNet)));
    }

    /// Rádio Online as S11a-S11c show it: the Brasil tab from the
    /// directory (a fake one, its cache in the fixture), Antena 1 playing
    /// "Djavan · Flor de Lis" and a favourite (S11a), Rádio Inconfidência
    /// on its first try (S11b), the search for "mpb" (S11c).
    fn radio(&self, cx: &mut Cx, id: ScreenId) {
        if !matches!(id, ScreenId::S11a | ScreenId::S11b | ScreenId::S11c) {
            return;
        }
        let body = if id == ScreenId::S11c {
            stations_json(&MPB_RESULTS)
        } else {
            stations_json(&STATIONS)
        };
        cx.net = std::sync::Arc::new(crate::net::Net::new(
            std::sync::Arc::new(Directory { body }),
            self.root.join(format!("cache-{}", id.code())),
            1 << 20,
        ));
        cx.radio_tab = crate::radio::RadioTab::Regional;
        let radio = |n: usize| Snapshot {
            kind: Some(Kind::Radio),
            playing: true,
            queue_len: STATIONS.len(),
            index: n,
            item: Some(Item {
                path: station_url(STATIONS[n].0),
                title: Some(STATIONS[n].0.into()),
                artist: None,
                album: None,
                headers: Vec::new(),
                variants: Vec::new(),
            }),
            ..Snapshot::default()
        };
        match id {
            ScreenId::S11a => {
                cx.now_playing = Some(Snapshot {
                    pos: 754.,
                    stream_title: Some("Djavan · Flor de Lis".into()),
                    ..radio(0)
                });
                cx.radio_favorites.toggle(&crate::radio::Station {
                    uuid: None,
                    name: STATIONS[0].0.into(),
                    url: station_url(STATIONS[0].0),
                    tags: String::new(),
                    country: String::new(),
                    codec: "STREAM".into(),
                    bitrate: 0,
                    favicon: None,
                });
            }
            ScreenId::S11b => {
                cx.now_playing = Some(Snapshot {
                    reconnect: Some(archr_player_proto::Reconnect { attempt: 1, of: 3 }),
                    ..radio(2)
                });
            }
            _ => {}
        }
    }

    /// The music player as S08a-S08d show it: Águas de Março at 1:21 of
    /// 3:32 with the first nine songs queued (Peixe Vivo at 1:02 of 2:15
    /// on S08b), shuffle on, volume at 70 %.
    fn music(&self, cx: &mut Cx, id: ScreenId) {
        let audio = Some(AudioInfo {
            codec: "flac".into(),
            rate: 44_100,
            channels: 2,
            bitrate: Some(921_000),
            // What FFmpeg decodes it to; S08a's "16 bit" is the file's
            // (Mockups::create writes its FLAC headers).
            bits: Some(16),
            float: false,
        });
        let (items, pos, dur) = if id == ScreenId::S08b {
            let item = Item {
                path: self.peixe.to_string_lossy().into_owned(),
                title: Some("Peixe Vivo".into()),
                artist: Some("Cantigas de Minas".into()),
                album: Some("Cantigas de Minas".into()),
                headers: Vec::new(),
                variants: Vec::new(),
            };
            (vec![item], 62., 135.)
        } else {
            let items = self
                .index
                .entries
                .iter()
                .zip(QUEUE_ARTISTS)
                .map(|(e, artist)| Item {
                    path: e.path.to_string_lossy().into_owned(),
                    title: Some(e.title.clone()),
                    artist: Some(artist.into()),
                    album: e.album.clone(),
                    headers: Vec::new(),
                    variants: Vec::new(),
                })
                .collect();
            (items, 81., 212.)
        };
        cx.daemon.feed(Event::Queue {
            items: items.clone(),
            index: 0,
        });
        cx.now_playing = Some(Snapshot {
            kind: Some(Kind::Music),
            playing: true,
            index: 0,
            queue_len: items.len(),
            item: items.first().cloned(),
            pos,
            dur: Some(dur),
            volume: 70,
            shuffle: true,
            audio,
            ..Snapshot::default()
        });
    }
}

impl Mockups {
    /// The video as S09a-S09g show it (`media.js`, videoScreen): Trilha
    /// Serra do Cipó at 12:08 of 35:39, Metropolis with its subtitles
    /// (S09d) and its three sizes picked by hand (S09i), the show with its
    /// audio tracks (S09e), NASA TV live (S09f) with its four sizes
    /// (S09h: Automática playing 480p; `media.js` Q_LIVE, Q_FILM).
    fn video(&self, cx: &mut Cx, id: ScreenId) {
        use archr_player_proto::{Track, TrackInfo, Variant, VideoInfo};
        let size = |height, bitrate| Variant {
            height,
            bitrate,
            path: None,
        };
        let videos = self.root.join("storage/roms/videos");
        let track =
            |track, id, lang: Option<&str>, title: Option<&str>, channels, selected| TrackInfo {
                track,
                id,
                title: title.map(Into::into),
                lang: lang.map(Into::into),
                channels,
                selected,
            };
        let item = |file: &str, title: &str, artist: Option<&str>, album: Option<&str>| Item {
            path: videos.join(file).to_string_lossy().into_owned(),
            title: Some(title.into()),
            artist: artist.map(Into::into),
            album: album.map(Into::into),
            headers: Vec::new(),
            variants: Vec::new(),
        };
        let mut snap = Snapshot {
            kind: Some(Kind::Video),
            playing: true,
            queue_len: 1,
            item: Some(item(
                "Trilha Serra do Cipó.mkv",
                "Trilha Serra do Cipó",
                None,
                None,
            )),
            pos: 728.,
            dur: Some(2139.),
            video: Some(VideoInfo {
                codec: "h264".into(),
                w: 1280,
                h: 720,
            }),
            tracks: vec![track(Track::Audio, 1, Some("por"), None, Some(2), true)],
            ..Snapshot::default()
        };
        match id {
            ScreenId::S09d | ScreenId::S09i => {
                snap.variants = vec![
                    size(1080, Some(3_800_000)),
                    size(720, Some(1_900_000)),
                    size(480, Some(900_000)),
                ];
                if id == ScreenId::S09i {
                    snap.variant = Some(2);
                }
                snap.variant_now = Some(2);
                snap.item = Some(item(
                    "Metropolis (1927).mp4",
                    "Metropolis",
                    Some("Internet Archive"),
                    Some("1927"),
                ));
                (snap.pos, snap.dur) = (1060., Some(8880.));
                snap.tracks = vec![
                    track(Track::Audio, 1, None, None, Some(2), true),
                    track(Track::Sub, 1, Some("por"), None, None, true),
                    track(Track::Sub, 2, Some("eng"), None, None, false),
                    track(Track::Sub, 3, Some("spa"), None, None, false),
                ];
            }
            ScreenId::S09e => {
                snap.item = Some(item(
                    "Show em Ouro Preto.mp4",
                    "Show em Ouro Preto",
                    None,
                    None,
                ));
                (snap.pos, snap.dur) = (2650., Some(4360.));
                snap.video = Some(VideoInfo {
                    codec: "hevc".into(),
                    w: 1920,
                    h: 1080,
                });
                snap.tracks = vec![
                    track(Track::Audio, 1, Some("por"), None, Some(2), true),
                    track(Track::Audio, 2, Some("por"), None, Some(6), false),
                    track(
                        Track::Audio,
                        3,
                        Some("por"),
                        Some("Comentário"),
                        Some(2),
                        false,
                    ),
                ];
            }
            ScreenId::S09f | ScreenId::S09h => {
                snap.variants = vec![
                    size(1080, Some(4_200_000)),
                    size(720, Some(2_100_000)),
                    size(480, Some(1_000_000)),
                    size(360, None),
                ];
                snap.variant_now = Some(2);
                snap.kind = Some(Kind::Stream);
                snap.item = Some(Item {
                    path: "nasa-tv.m3u8".into(),
                    title: Some("NASA TV".into()),
                    artist: Some("Agora: ISS Live".into()),
                    album: Some("14:00 – 16:00".into()),
                    headers: Vec::new(),
                    variants: Vec::new(),
                });
                (snap.pos, snap.dur) = (42., None);
                snap.tracks.clear();
            }
            _ => {}
        }
        cx.now_playing = Some(snap);
    }
}

/// The art the mock-up of a video screen shows behind its controls (the
/// captures paint it where mpv's picture would be).
pub fn video_art(id: ScreenId) -> Option<&'static str> {
    match id {
        ScreenId::S09a | ScreenId::S09b | ScreenId::S09c | ScreenId::S09g => Some("serra"),
        ScreenId::S09d | ScreenId::S09i => Some("metropolis"),
        ScreenId::S09e => Some("show"),
        ScreenId::S09f | ScreenId::S09h => Some("nasa"),
        _ => None,
    }
}

impl Drop for Mockups {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// S08e's bars (`media.js`, s08e-visualizador, `hs`), in percent.
const SPECTRUM: [u8; crate::viz::styles::BARS] = [
    22, 38, 55, 72, 90, 84, 66, 78, 95, 70, 52, 61, 80, 92, 74, 58, 44, 63, 71, 49, 36, 52, 40, 28,
    33, 21, 26, 18,
];

/// 32 bands that the first style draws as the mock-up's 28 bars: every
/// band of a bar at its height.
pub fn spectrum_bands() -> [f32; crate::viz::BANDS] {
    let mut bands = [0.; crate::viz::BANDS];
    for (i, h) in SPECTRUM.iter().enumerate() {
        for b in crate::viz::styles::bar_bands(i) {
            bands[b] = f32::from(*h) / 100.;
        }
    }
    bands
}

/// The buttons that bring a screen to the focus its mock-up shows.
pub fn pose(id: ScreenId) -> &'static [Button] {
    match id {
        // Milton Nascimento, the eighth artist.
        ScreenId::S07c => &[Button::Down, Button::Right, Button::Right, Button::Right],
        // The second album.
        ScreenId::S07d => &[Button::Right],
        // S40f: Aplicar a todos on.
        ScreenId::S40f => &[Button::X],
        // S40g: Mover para a lixeira, the mock-up's lit button (Cancelar
        // has the focus at first).
        ScreenId::S40g => &[Button::Up, Button::Up],
        // S40i: Grupo · GRAVAR, the mock-up's lit cell.
        ScreenId::S40i => &[Button::Down, Button::Right],
        // The second track.
        ScreenId::S07e => &[Button::Down],
        // S08c: the third song of the queue.
        ScreenId::S08c => &[Button::Down, Button::Down],
        // The key "f".
        ScreenId::S07i => &[
            Button::Down,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Right,
        ],
        // S09b and S09c: the line below the one set; S09h: 720p, two
        // below Automática.
        ScreenId::S09b | ScreenId::S09c => &[Button::Down],
        ScreenId::S09h => &[Button::Down, Button::Down],
        // S10b: Qualidade padrão (s10b-opcoes-video-qualidade).
        ScreenId::S10b => &[Button::Down, Button::Down],
        // S03d: "Tenho 18 anos ou mais" on, Confirmar focused.
        ScreenId::S03d => &[Button::A, Button::Down, Button::Down],
        // S22: two of four; S22b: three; its confirmation: one.
        ScreenId::S22 => &[Button::Up, Button::Up],
        ScreenId::S22b => &[Button::Up, Button::Left, Button::Down],
        ScreenId::S22bConfirm => &[Button::Up],
        // S10e: Categoria.
        ScreenId::S10e => &[Button::Down],
        // S10d: Fonte.
        ScreenId::S10d => &[Button::Down, Button::Down],
        // S12a: Notícias (after Favoritos); S12b: TV Cultura; S12c: its
        // next programme (Roda Viva).
        ScreenId::S12a | ScreenId::S12b => &[Button::Down],
        ScreenId::S12c => &[Button::Down, Button::Right],
        // S12g: .m3u.
        ScreenId::S12g => &[Button::Right, Button::Right, Button::Right],
        // S12k: the key "v".
        ScreenId::S12k => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
        ],
        // S11c: the key "m".
        ScreenId::S11c => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
        ],
        // S21c: the name typed, confirmed with START.
        ScreenId::S21c => &[Button::Start],
        // S10k: Continuar tocando nos jogos.
        ScreenId::S10k => &[Button::Down],
        // S16a: Fotos 2025.zip and the Guia marked, the focus on the Guia
        // (the files come by name: abrir-videos.sh, Fotos, Guia).
        ScreenId::S16a => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Y,
            Button::Y,
            Button::Up,
        ],
        // S16f: the actions of the Guia.
        ScreenId::S16f => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::X,
        ],
        // S16g: both marked, Apagar (the last action), A.
        ScreenId::S16g => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Y,
            Button::Y,
            Button::Up,
            Button::X,
            Button::Up,
            Button::A,
        ],
        // S16h: Renomear (the fifth action) on Fotos 2025.zip, the key "n".
        ScreenId::S16h => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::X,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::A,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
        ],
        // S16i: the Trilha (the ninth line) under the dialog.
        ScreenId::S16i => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
        ],
        // S16d: the second station (Rádio Inconfidência).
        ScreenId::S16d => &[Button::Down],
        // S16j: L1, the shortcuts.
        ScreenId::S16j => &[Button::L],
        // S16k: A on abrir-videos.sh (the fifth line: the four folders, then
        // the files by name).
        ScreenId::S16k => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::A,
        ],
        // S40a: Donkey Kong Country marked, the focus on Super Mario World
        // (the engine's name order puts gamelist.xml before it), the right
        // pane's cursor on Golden Sun.
        ScreenId::S40a => &[
            Button::Down,
            Button::Down,
            Button::X,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::R,
            Button::Down,
            Button::Down,
            Button::Down,
            Button::L,
        ],
        // S40b: the focus on Jogos, the first shortcut (Locais opens there).
        ScreenId::S40b => &[],
        // S40d: Script, the mock-up's lit line.
        ScreenId::S40d => &[Button::Down],
        // S32c: Salvar (the bottom row's last key).
        // S33a, s33g: the first playlist (Viagem de carro); s33j: Quintal
        // de Domingo; s33l: the second song.
        ScreenId::S33a | ScreenId::S33g | ScreenId::S33j | ScreenId::S33l => &[Button::Down],
        // s33f: Barco de Papel, the third.
        ScreenId::S33f => &[Button::Down, Button::Down],
        // S33b: Caju, the second song (the first plays).
        ScreenId::S33b => &[Button::Down],
        // S33c: the key "n" (the mock-up's [2, 7]).
        ScreenId::S33c => &[
            Button::Down,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
            Button::Right,
        ],
        ScreenId::S32c => &[
            Button::Down,
            Button::Down,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Right,
        ],
        // S31c: the key "f".
        ScreenId::S31c => &[
            Button::Down,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Right,
        ],
        _ => &[],
    }
}
