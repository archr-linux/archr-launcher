//! IPTV data (Task 9): the M3U parser (F093), the built-in and public
//! lists (F091), groups (F092), the user's lists (F097), favourites
//! (F098) and the lists' cache (F100). A fake `Http` stands for the
//! network: nothing here goes online.
use archr_player::iptv::favorites::{IptvFavorites, Toggle, MAX_FAVORITES};
use archr_player::iptv::sources::{
    builtin, cached_public, fetch_public, iptv_org_urls, lang3, looks_like_m3u,
};
use archr_player::iptv::user::{add_url, user_lists, MAX_USER_LISTS};
use archr_player::iptv::{
    adult_channels, channels_of, groups, header_epg_urls, is_adult_group, merge, parse_m3u, search,
    Channel, Source, GROUP_ALL, GROUP_FAVORITES, GROUP_WORLD, MAX_CHANNELS, MAX_LINE,
};
use archr_player::net::Net;
use archr_scraper::{Http, NetError, Response};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/iptv")
        .join(name)
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).unwrap()
}

/// Serves fixed bodies by URL; anything else fails. Records every URL.
#[derive(Default)]
struct Server {
    bodies: Mutex<HashMap<String, Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

impl Server {
    fn new(bodies: &[(&str, &[u8])]) -> Arc<Self> {
        let s = Server::default();
        for (url, body) in bodies {
            s.bodies
                .lock()
                .unwrap()
                .insert((*url).to_owned(), body.to_vec());
        }
        Arc::new(s)
    }
    fn set(&self, url: &str, body: Option<&[u8]>) {
        let mut b = self.bodies.lock().unwrap();
        match body {
            Some(body) => b.insert(url.to_owned(), body.to_vec()),
            None => b.remove(url),
        };
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Http for Server {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push(url.to_owned());
        match self.bodies.lock().unwrap().get(url) {
            Some(body) => Ok(Response {
                status: 200,
                body: body.clone(),
            }),
            None => Err(NetError::Failed),
        }
    }
}

fn channel(name: &str, url: &str, group: &str, source: Source) -> Channel {
    Channel {
        name: name.into(),
        url: url.into(),
        logo: None,
        group: group.into(),
        tvg_id: None,
        source,
        adult: is_adult_group(group),
    }
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn m3u_reads_attributes_and_name() {
    let chs = parse_m3u(&read("small.m3u"), Source::IptvOrg);
    let names: Vec<&str> = chs.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Canal Um (1080p)",
            "Canal Dois, o infantil",
            "Canal Três",
            "Sem Grupo"
        ]
    );
    let one = &chs[0];
    assert_eq!(one.url, "https://example.com/live/canal1.m3u8");
    assert_eq!(one.tvg_id.as_deref(), Some("Canal1.br@SD"));
    assert_eq!(
        one.logo.as_deref(),
        Some("https://example.com/logos/canal1.png")
    );
    assert_eq!(one.group, "News");
    assert_eq!(one.source, Source::IptvOrg);
    assert!(!one.adult);
    // A comma inside a quoted attribute is not the name's comma; an empty
    // tvg-id is none; a logo that is not http(s) is dropped.
    let two = &chs[1];
    assert_eq!(two.group, "Kids, Family");
    assert_eq!(two.tvg_id, None);
    assert_eq!(two.logo, None);
    // #EXTGRP gives the group when there is no group-title.
    assert_eq!(chs[3].group, "Music");
}

#[test]
fn m3u_drops_non_http_and_overlong_lines() {
    let text = read("huge-line.m3u");
    assert!(text.split(|&b| b == b'\n').any(|l| l.len() > MAX_LINE));
    let chs = parse_m3u(&text, Source::User("huge".into()));
    let names: Vec<&str> = chs.iter().map(|c| c.name.as_str()).collect();
    // The entry whose #EXTINF is 9 KB and the one whose URL is 9 KB go,
    // and so do rtmp:, file: and javascript:; the others stay.
    assert_eq!(names, ["Antes", "Depois"]);
    assert!(chs
        .iter()
        .all(|c| c.url.starts_with("https://") || c.url.starts_with("http://")));
}

#[test]
fn m3u_caps_at_20000() {
    let mut text = String::from("#EXTM3U\n");
    for i in 0..(MAX_CHANNELS + 500) {
        text.push_str(&format!(
            "#EXTINF:-1 group-title=\"G\",C{i}\nhttps://example.com/{i}.m3u8\n"
        ));
    }
    let chs = parse_m3u(text.as_bytes(), Source::IptvOrg);
    assert_eq!(chs.len(), MAX_CHANNELS);
    assert_eq!(chs[0].name, "C0");
}

#[test]
fn m3u_non_utf8_names_lossy_not_panic() {
    let mut text =
        b"#EXTM3U\n#EXTINF:-1 group-title=\"Not\xedcias\",Canal \xe9 \xff\xfe\n".to_vec();
    text.extend_from_slice(b"https://example.com/a.m3u8\n");
    // Control characters in a name are dropped.
    text.extend_from_slice(
        b"#EXTINF:-1,Sinal\x07 \x1b[31mvermelho\n https://example.com/b.m3u8 \n",
    );
    let chs = parse_m3u(&text, Source::IptvOrg);
    assert_eq!(chs.len(), 2);
    assert!(chs[0].name.starts_with("Canal "));
    assert!(chs[0].name.contains('\u{fffd}'));
    assert!(chs[0].group.starts_with("Not"));
    assert!(!chs[1].name.chars().any(char::is_control));
    assert_eq!(chs[1].url, "https://example.com/b.m3u8");
    // Garbage gives nothing, never a panic.
    assert!(parse_m3u(&[0xff, 0x00, 0xfe, b'\n', b'#'], Source::IptvOrg).is_empty());
    assert!(parse_m3u(b"", Source::IptvOrg).is_empty());
}

#[test]
fn header_epg_urls_read() {
    assert_eq!(
        header_epg_urls(&read("small.m3u")),
        [
            "https://example.com/guide.xml.gz",
            "https://example.org/epg.xml",
            "https://example.net/tv.xml.gz"
        ]
    );
    assert!(header_epg_urls(b"#EXTM3U\n").is_empty());
    assert!(header_epg_urls(b"#EXTM3U url-tvg=\"file:///etc/passwd\"\n").is_empty());
    // Only the header line: an attribute further down is not the list's.
    assert!(header_epg_urls(
        b"#EXTINF:-1 url-tvg=\"https://example.com/x.xml\",A\nhttps://example.com/a\n"
    )
    .is_empty());
}

#[test]
fn adult_groups_flagged() {
    let chs = parse_m3u(&read("adult-groups.m3u"), Source::IptvOrg);
    let flagged: Vec<(&str, bool)> = chs.iter().map(|c| (c.group.as_str(), c.adult)).collect();
    assert_eq!(
        flagged,
        [
            ("XXX", true),
            ("Adult", true),
            ("+18", true),
            ("Adult Contemporary Hits", false),
            ("Movies;XXX", true),
            ("News", false),
        ]
    );
    for g in ["xxx", " ADULT ", "Adulto", "adultos", "18+"] {
        assert!(is_adult_group(g), "{g}");
    }
    for g in ["Adult Contemporary Hits", "Adultos e Crianças", "News", ""] {
        assert!(!is_adult_group(g), "{g}");
    }
}

#[test]
fn adult_channels_stay_out_of_groups_lists_and_search() {
    let chs = parse_m3u(&read("adult-groups.m3u"), Source::IptvOrg);
    let mut favs = IptvFavorites::default();
    // A favourite made while the section was open.
    favs.toggle("https://example.com/a1.m3u8");
    let gs = groups(&chs, &favs);
    assert!(gs.iter().all(|g| !is_adult_group(&g.label)));
    assert!(gs.iter().all(|g| g.key != GROUP_FAVORITES));
    let all = gs.iter().find(|g| g.key == GROUP_ALL).unwrap();
    assert_eq!(all.count, 2);
    for g in &gs {
        assert!(channels_of(&chs, &g.key, &favs).iter().all(|c| !c.adult));
    }
    assert!(channels_of(&chs, GROUP_FAVORITES, &favs).is_empty());
    assert!(search(&chs, "adulto").is_empty());
    assert_eq!(search(&chs, "noticias").len(), 1);
    // Only with the gate open (tests/adult_gate.rs): a context unlocked.
    let mut cx = archr_player::app::Cx::fixture(640, 480);
    assert!(archr_player::screens::adult::pass(&cx).is_none());
    cx.prefs.adult.unlocked = true;
    cx.prefs.adult.declared_18 = true;
    let pass = archr_player::screens::adult::pass(&cx).unwrap();
    assert_eq!(adult_channels(&chs, &pass).len(), 4);
}

#[test]
fn merge_dedupes_official_wins() {
    let official = vec![channel(
        "TV Câmara",
        "https://stream3.camara.leg.br/tv1/manifest.m3u8",
        "Legislativo",
        Source::Official,
    )];
    let mut org_dupe = channel(
        "TV Camara (1080p)",
        "https://stream3.camara.leg.br/tv1/other.m3u8",
        "Legislative",
        Source::IptvOrg,
    );
    org_dupe.logo = Some("https://example.com/camara.png".into());
    let org = vec![
        org_dupe,
        channel(
            "TV Camara",
            "https://mirror.example.com/camara.m3u8",
            "Legislative",
            Source::IptvOrg,
        ),
        channel(
            "Canal Um",
            "https://example.com/1.m3u8",
            "News",
            Source::IptvOrg,
        ),
        channel(
            "Canal Um",
            "https://example.com/1.m3u8",
            "News",
            Source::User("x".into()),
        ),
    ];
    // The official list comes last and still wins.
    let merged = merge(vec![org, official]);
    let rows: Vec<(&str, &str)> = merged
        .iter()
        .map(|c| (c.name.as_str(), c.url.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (
                "TV Câmara",
                "https://stream3.camara.leg.br/tv1/manifest.m3u8"
            ),
            ("TV Camara", "https://mirror.example.com/camara.m3u8"),
            ("Canal Um", "https://example.com/1.m3u8"),
        ]
    );
    assert_eq!(merged[0].source, Source::Official);
    // The winner takes the logo the duplicate had.
    assert_eq!(
        merged[0].logo.as_deref(),
        Some("https://example.com/camara.png")
    );
    let big = vec![(0..MAX_CHANNELS + 10)
        .map(|i| {
            channel(
                &format!("C{i}"),
                &format!("https://example.com/{i}"),
                "G",
                Source::IptvOrg,
            )
        })
        .collect()];
    assert_eq!(merge(big).len(), MAX_CHANNELS);
}

#[test]
fn groups_order_favorites_first_then_size() {
    let chs = vec![
        channel("A", "https://example.com/a", "News", Source::Official),
        channel("B", "https://example.com/b", "Kids", Source::IptvOrg),
        channel("C", "https://example.com/c", "Kids", Source::IptvOrg),
        channel("D", "https://example.com/d", "Sports", Source::IptvOrg),
        channel(
            "E",
            "https://example.com/e",
            "Kids",
            Source::User("l".into()),
        ),
        channel("F", "https://example.com/f", "", Source::IptvOrg),
        channel("G", "https://example.com/g", "Arts", Source::Official),
    ];
    let mut favs = IptvFavorites::default();
    favs.toggle("https://example.com/d");
    favs.toggle("https://example.com/zzz");
    let gs = groups(&chs, &favs);
    let rows: Vec<(&str, usize)> = gs.iter().map(|g| (g.label.as_str(), g.count)).collect();
    // Favoritos (only favourites in the lists), groups by size then
    // name, Mundial (iptv-org), Todos.
    assert_eq!(
        rows,
        [
            ("Favoritos", 1),
            ("Kids", 3),
            ("Arts", 1),
            ("News", 1),
            ("Sports", 1),
            ("Mundial", 4),
            ("Todos", 7),
        ]
    );
    assert_eq!(gs[0].key, GROUP_FAVORITES);
    assert_eq!(gs[5].key, GROUP_WORLD);
    assert_eq!(gs[6].key, GROUP_ALL);
    // No favourites: no Favoritos row; nothing loaded: no rows.
    assert_eq!(groups(&chs, &IptvFavorites::default())[0].label, "Kids");
    assert!(groups(&[], &favs).is_empty());
    // A group's channels: favourites pinned first (F098).
    let kids_key = &gs[1].key;
    let mut favs = IptvFavorites::default();
    favs.toggle("https://example.com/e");
    let kids: Vec<&str> = channels_of(&chs, kids_key, &favs)
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(kids, ["E", "B", "C"]);
}

#[test]
fn public_lists_follow_the_system_language_and_drop_loose_ips() {
    assert_eq!(
        iptv_org_urls("BR", "por"),
        [
            "https://iptv-org.github.io/iptv/countries/br.m3u",
            "https://iptv-org.github.io/iptv/languages/por.m3u"
        ]
    );
    // Only letters reach the path.
    assert_eq!(
        iptv_org_urls("../x", "e/n"),
        [
            "https://iptv-org.github.io/iptv/countries/us.m3u",
            "https://iptv-org.github.io/iptv/languages/eng.m3u"
        ]
    );
    for (lang, code) in [
        ("pt_BR", "por"),
        ("en", "eng"),
        ("es", "spa"),
        ("ru", "rus"),
        ("de", "deu"),
        ("zh_CN", "zho"),
        ("fr", "fra"),
        ("xx", "eng"),
    ] {
        assert_eq!(lang3(lang), code, "{lang}");
    }
    // Restreams on loose IPs stay out of the public lists, not out of the
    // user's own.
    let text = b"#EXTM3U\n#EXTINF:-1,Solta\nhttp://45.177.114.115/TV/index.m3u8\n#EXTINF:-1,V6\nhttp://[2001:db8::1]/a.m3u8\n#EXTINF:-1,Ok\nhttps://example.com/ok.m3u8\n";
    assert_eq!(parse_m3u(text, Source::IptvOrg).len(), 1);
    assert_eq!(parse_m3u(text, Source::Official).len(), 1);
    assert_eq!(parse_m3u(text, Source::User("minha".into())).len(), 3);
}

#[test]
fn public_lists_fetched_cached_and_stale_on_error() {
    let dir = tempfile::tempdir().unwrap();
    let [country, language] = iptv_org_urls("BR", "por");
    let small = read("small.m3u");
    let lang = b"#EXTM3U\n#EXTINF:-1 group-title=\"News\",Canal Um (1080p)\nhttps://example.com/live/canal1.m3u8\n#EXTINF:-1 group-title=\"Music\",Outro\nhttps://example.com/outro.m3u8\n";
    let server = Server::new(&[(&country, &small), (&language, lang)]);
    let net = Net::new(server.clone(), dir.path().to_path_buf(), 1 << 20);
    assert!(cached_public(&net, "BR", "por").is_none());
    let lists = fetch_public(&net, "BR", "por", false, &no()).unwrap();
    assert!(!lists.stale);
    // Deduplicated across the two lists.
    assert_eq!(lists.channels.len(), 5);
    assert!(lists.channels.iter().all(|c| c.source == Source::IptvOrg));
    assert_eq!(lists.epg_urls.len(), 3);
    // Read back without the network (F090/F100).
    let asked = server.asked().len();
    assert_eq!(cached_public(&net, "BR", "por").unwrap().channels.len(), 5);
    assert_eq!(server.asked().len(), asked);
    // A captive portal answers HTML: the older copies come back, stale.
    let portal: &[u8] = b"<html><body>Login</body></html>";
    server.set(&country, Some(portal));
    server.set(&language, None);
    let lists = fetch_public(&net, "BR", "por", true, &no()).unwrap();
    assert!(lists.stale);
    assert_eq!(lists.channels.len(), 5);
    // Nothing cached and nothing answers: an error.
    let empty = tempfile::tempdir().unwrap();
    let net = Net::new(Server::new(&[]), empty.path().to_path_buf(), 1 << 20);
    assert!(fetch_public(&net, "BR", "por", false, &no()).is_err());
    assert!(looks_like_m3u(b"\xef\xbb\xbf\n#EXTM3U\n"));
    assert!(looks_like_m3u(b"https://example.com/a.m3u8\n"));
    assert!(!looks_like_m3u(b"<!DOCTYPE html>"));
}

fn user_dir() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("iptv");
    std::fs::create_dir(&dir).unwrap();
    (tmp, dir)
}

#[test]
fn user_dir_lists_files_and_playlists_txt() {
    let (_tmp, dir) = user_dir();
    std::fs::copy(fixture("playlists.txt"), dir.join("playlists.txt")).unwrap();
    std::fs::copy(fixture("small.m3u"), dir.join("Lista da família.m3u")).unwrap();
    std::fs::write(
        dir.join("b.txt"),
        "#EXTINF:-1,Local\nhttp://192.168.1.20:8080/local.m3u8\n",
    )
    .unwrap();
    std::fs::write(dir.join("readme.txt"), "https://example.com/not-a-list\n").unwrap();
    std::fs::write(dir.join(".hidden.m3u"), "https://example.com/h.m3u8\n").unwrap();
    std::fs::write(dir.join("notes.doc"), "https://example.com/d.m3u8\n").unwrap();
    std::fs::create_dir(dir.join("pasta.m3u")).unwrap();
    let familia = "#EXTM3U\n#EXTINF:-1,Vovó TV\nhttps://example.com/vovo.m3u8\n#EXTINF:-1 group-title=\"XXX\",Escondido\nhttps://example.com/x.m3u8\n".as_bytes();
    let user = Server::new(&[("https://example.com/familia.m3u", familia)]);
    let remote = Server::new(&[]);
    let cache = tempfile::tempdir().unwrap();
    let net = Net::new(remote.clone(), cache.path().to_path_buf(), 1 << 20).user_http(user.clone());
    let lists = user_lists(&dir, &net, false, &no());
    let rows: Vec<(&str, &str, usize)> = lists
        .iter()
        .map(|(l, _)| (l.label.as_str(), l.origin.as_str(), l.count))
        .collect();
    let shown = dir.display().to_string();
    // playlists.txt first (its order; file: and rtmp: lines dropped, a bare
    // URL labelled by its host), then the files in name order. Adult
    // channels are not counted.
    assert_eq!(
        rows,
        [
            ("Canais da família", "example.com", 1),
            ("lists.example.org", "lists.example.org", 0),
            ("Lista da família.m3u", shown.as_str(), 4),
            ("b.txt", shown.as_str(), 1),
        ]
    );
    // The user's URLs go through the LAN-capable client, never the remote one.
    assert!(remote.asked().is_empty());
    assert_eq!(
        user.asked(),
        [
            "https://example.com/familia.m3u",
            "https://lists.example.org/news.m3u8"
        ]
    );
    let (_, chs) = &lists[0];
    assert_eq!(chs[0].source, Source::User("Canais da família".into()));
    // Entries without a group take the list's name; a file's channels
    // are its own (a LAN address in the user's own file is kept).
    assert_eq!(chs[0].group, "Canais da família");
    assert!(chs[1].adult);
    assert_eq!(lists[3].1[0].group, "b");
    assert_eq!(lists[3].1[0].url, "http://192.168.1.20:8080/local.m3u8");
    // A captive portal on refresh keeps the copy already fetched.
    user.set(
        "https://example.com/familia.m3u",
        Some(b"<html>portal</html>"),
    );
    let again = user_lists(&dir, &net, true, &no());
    assert_eq!(again[0].0.count, 1);
    // No folder: nothing.
    assert!(user_lists(&dir.join("none"), &net, false, &no()).is_empty());
}

#[test]
fn add_url_refuses_file_and_rtmp() {
    let (_tmp, dir) = user_dir();
    for bad in [
        "file:///etc/passwd",
        "rtmp://example.com/live",
        "javascript:alert(1)",
        "https://",
        "https://example.com/a b.m3u",
        "https://example.com/a\tb.m3u",
        "https://example.com/a\nb.m3u",
    ] {
        assert!(add_url(&dir, "x", bad).is_err(), "{bad:?}");
    }
    let long = format!("https://example.com/{}", "a".repeat(2048));
    assert!(add_url(&dir, "longa", &long).is_err());
    assert!(!dir.join("playlists.txt").exists());
    add_url(&dir, "Minha\tlista\n", "https://example.com/a.m3u").unwrap();
    add_url(&dir, "", "http://lists.example.org/b.m3u8").unwrap();
    // The same address again is not a second line.
    add_url(&dir, "outra", "https://example.com/a.m3u").unwrap();
    let text = std::fs::read_to_string(dir.join("playlists.txt")).unwrap();
    assert_eq!(
        text,
        "Minha lista\thttps://example.com/a.m3u\nlists.example.org\thttp://lists.example.org/b.m3u8\n"
    );
    for i in 2..MAX_USER_LISTS {
        add_url(&dir, "l", &format!("https://example.com/{i}.m3u")).unwrap();
    }
    assert!(add_url(&dir, "l", "https://example.com/full.m3u").is_err());
    // The folder is made when missing.
    let (_tmp2, dir2) = user_dir();
    let nested = dir2.join("novo");
    add_url(&nested, "n", "https://example.com/n.m3u").unwrap();
    assert!(nested.join("playlists.txt").is_file());
}

#[test]
fn favorites_cap_128_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("data/iptv-favorites.cfg");
    let mut favs = IptvFavorites::default();
    for i in 0..MAX_FAVORITES {
        assert_eq!(
            favs.toggle(&format!("https://example.com/{i}.m3u8")),
            Toggle::Added
        );
    }
    assert_eq!(favs.toggle("https://example.com/extra.m3u8"), Toggle::Full);
    assert_eq!(favs.toggle("https://example.com/5.m3u8"), Toggle::Removed);
    assert!(!favs.contains("https://example.com/5.m3u8"));
    // Only playable addresses are kept.
    assert_ne!(favs.toggle("rtmp://example.com/x"), Toggle::Added);
    assert!(!favs.contains("rtmp://example.com/x"));
    favs.save(&path).unwrap();
    let back = IptvFavorites::load(&path);
    assert_eq!(back.len(), MAX_FAVORITES - 1);
    assert!(back.contains("https://example.com/0.m3u8"));
    assert!(back.contains("https://example.com/127.m3u8"));
    assert!(!back.contains("https://example.com/5.m3u8"));
    // KPlayer's format: one URL a line; bad lines dropped alone.
    std::fs::write(
        &path,
        "https://example.com/a.m3u8\n\nfile:///etc/passwd\nhttps://example.com/a.m3u8\nhttp://example.com/b\n",
    )
    .unwrap();
    let back = IptvFavorites::load(&path);
    assert_eq!(back.len(), 2);
    assert!(IptvFavorites::load(&tmp.path().join("missing")).is_empty());
}

/// Hosts reviewed for the built-in list: each broadcaster's own.
/// NASA TV left on 2026-12-16: its stream answers 404 "Stream not found"
/// (NASA moved to NASA+, with no public stream address).
const REVIEWED_HOSTS: [&str; 4] = [
    "stream3.camara.leg.br",
    "player-tvcultura.stream.uol.com.br",
    "live.france24.com",
    "dwamdstream102.akamaized.net",
];

#[test]
fn builtin_list_has_only_reviewed_hosts() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/iptv/oficiais.m3u");
    let text = std::fs::read_to_string(&path).unwrap();
    let urls: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert_eq!(
        urls.len(),
        6,
        "TV Câmara, TV Cultura, Rádio Câmara, France 24 EN/FR, DW"
    );
    for url in &urls {
        assert!(url.starts_with("https://"), "{url}");
        let host = url["https://".len()..].split(['/', ':']).next().unwrap();
        assert!(REVIEWED_HOSTS.contains(&host), "{host}");
        assert!(host.parse::<std::net::IpAddr>().is_err(), "{host}");
    }
    // Every attribute URL (logos, guides) is a reviewed host too.
    let attrs = text
        .lines()
        .filter(|l| l.starts_with("#EXT"))
        .flat_map(|l| l.split('"').skip(1).step_by(2));
    for attr in attrs.filter(|s| s.contains("://")) {
        let host = attr
            .split("://")
            .nth(1)
            .unwrap()
            .split(['/', ':'])
            .next()
            .unwrap();
        assert!(REVIEWED_HOSTS.contains(&host), "{attr}");
    }
    // Each stream says where the broadcaster publishes it.
    let lines: Vec<&str> = text.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("https://") {
            assert!(
                lines[..i].iter().rev().take(3).any(|p| p.starts_with("# ")),
                "{l}"
            );
        }
    }
    let chs = builtin(&path);
    assert_eq!(chs.len(), 6);
    assert!(chs.iter().all(|c| c.source == Source::Official && !c.adult));
    assert!(builtin(Path::new("/nonexistent/oficiais.m3u")).is_empty());
}

#[test]
fn a_list_file_holding_only_a_link_is_read_as_that_list() {
    // A user saved their provider's address in a notepad as link.m3u and
    // sent it as IPTV: the one line is the list, not a channel.
    let (_tmp, dir) = user_dir();
    let link = "http://tv.example.com/get.php?username=a&password=b&type=m3u_plus";
    std::fs::write(dir.join("link.m3u"), format!("{link}\n")).unwrap();
    // A single stream (HLS) in a file stays the one channel it was.
    std::fs::write(dir.join("canal.m3u"), "https://example.com/live.m3u8\n").unwrap();
    // A single address that does not answer stays a channel too.
    std::fs::write(dir.join("off.m3u"), "#EXTM3U\nhttps://example.com/off\n").unwrap();
    let provider = "#EXTM3U\n#EXTINF:-1 group-title=\"Notícias\",Um\nhttp://tv.example.com/1.ts\n#EXTINF:-1,Dois\nhttp://tv.example.com/2.ts\n".as_bytes();
    let hls =
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-STREAM-INF:BANDWIDTH=800000\nlow.m3u8\n".as_bytes();
    let user = Server::new(&[(link, provider), ("https://example.com/live.m3u8", hls)]);
    let remote = Server::new(&[]);
    let cache = tempfile::tempdir().unwrap();
    let net = Net::new(remote.clone(), cache.path().to_path_buf(), 1 << 20).user_http(user.clone());
    let lists = user_lists(&dir, &net, false, &no());
    let shown = dir.display().to_string();
    let rows: Vec<(&str, &str, usize)> = lists
        .iter()
        .map(|(l, _)| (l.label.as_str(), l.origin.as_str(), l.count))
        .collect();
    assert_eq!(
        rows,
        [
            ("canal.m3u", shown.as_str(), 1),
            ("link.m3u", "tv.example.com", 2),
            ("off.m3u", shown.as_str(), 1),
        ]
    );
    let (_, chs) = &lists[1];
    assert_eq!(chs[0].url, "http://tv.example.com/1.ts");
    assert_eq!(chs[0].group, "Notícias");
    assert_eq!(chs[1].group, "link");
    assert_eq!(lists[0].1[0].url, "https://example.com/live.m3u8");
    assert!(remote.asked().is_empty());
}
