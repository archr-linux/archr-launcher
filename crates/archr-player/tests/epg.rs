//! The programme guide (Task 10, F094): XMLTV read as a stream, only the
//! loaded lists' channels and a 26 h window kept, gzip read as it comes,
//! every bound held. The memory measures are in `epg_memory.rs` (a binary
//! of their own). Nothing here goes online: a fake `Http` stands for it.
use archr_player::iptv::epg::{
    key_for, load, parse_time, sources, wanted, Guide, EPG_BR_URLS, EPG_MAX_PROGRAMMES, EPG_TTL,
};
use archr_player::iptv::{Channel, Source};
use archr_player::net::Net;
use archr_scraper::{Http, NetError, Response};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/iptv")
        .join(name)
}

fn channel(name: &str, tvg_id: Option<&str>) -> Channel {
    Channel {
        name: name.into(),
        url: format!("https://example.com/{}.m3u8", name.len()),
        logo: None,
        group: String::new(),
        tvg_id: tvg_id.map(Into::into),
        source: Source::IptvOrg,
        adult: false,
    }
}

/// 2026-12-08 at `h:m` in São Paulo (-03:00).
fn sp(h: u64, m: u64) -> SystemTime {
    // 2026-12-08 00:00 UTC = 1_796_688_000.
    UNIX_EPOCH + Duration::from_secs(1_796_688_000 + (h + 3) * 3600 + m * 60)
}

fn cultura() -> Channel {
    channel("TV Cultura", Some("TVCultura.br@SD"))
}

fn the_channels() -> Vec<Channel> {
    vec![
        cultura(),
        channel("Record News", None),
        channel("TV Câmara HD", None),
        channel("France 24", Some("France24.fr")),
    ]
}

fn fixture_guide(name: &str, now: SystemTime) -> Result<Guide, String> {
    let file = BufReader::new(File::open(fixture(name)).unwrap());
    Guide::parse(file, &wanted(&the_channels()), now)
}

fn titles(progs: &[archr_player::iptv::epg::Programme]) -> Vec<&str> {
    progs.iter().map(|p| p.title.as_str()).collect()
}

#[test]
fn parses_fixture_now_next() {
    let now = sp(14, 32);
    let guide = fixture_guide("guide.xml", now).unwrap();
    let (cur, next) = guide.now_next(&cultura(), now);
    let cur = cur.expect("a programme now");
    assert_eq!(cur.title, "Cartão Verde");
    assert_eq!(cur.start, sp(14, 0));
    assert_eq!(cur.stop, sp(15, 0));
    assert_eq!(next.expect("a next programme").title, "Roda Viva");
}

#[test]
fn matches_by_tvg_id_then_name() {
    let now = sp(14, 10);
    let guide = fixture_guide("guide.xml", now).unwrap();
    // tvg-id first: the guide's "France24.fr" (a programme with no
    // <channel>), not the other channel whose display name is "France 24".
    let fr = channel("France 24", Some("France24.fr"));
    assert_eq!(
        guide.now_next(&fr, sp(14, 10)).0.unwrap().title,
        "France 24 News"
    );
    // No tvg-id: by name, without "TV", "HD" and accents.
    let camara = channel("TV Câmara HD", None);
    assert_eq!(
        guide.now_next(&camara, now).0.unwrap().title,
        "Sessão do Plenário"
    );
    // A display name that carries a region before the channel's name.
    let record = channel("Record News", None);
    assert_eq!(
        guide.now_next(&record, now).0.unwrap().title,
        "Record News Agora"
    );
    // The feed suffix of iptv-org's ids does not count.
    assert_eq!(
        key_for(&cultura())[0],
        key_for(&channel("x", Some("TVCultura.br")))[0]
    );
    // A channel the guide does not have.
    assert_eq!(
        guide.now_next(&channel("Rede Nenhuma", None), now),
        (None, None)
    );
}

#[test]
fn keeps_only_wanted_channels_and_window() {
    let now = sp(14, 30);
    let guide = fixture_guide("guide.xml", now).unwrap();
    // Cultura, Record, Câmara and France 24 (twice through two keys: one
    // channel each); "Canal Que Ninguém Lista" is not loaded.
    let outro = channel("Canal Que Ninguém Lista", None);
    assert_eq!(guide.now_next(&outro, now), (None, None));
    let all = guide.window(
        &cultura(),
        sp(0, 0),
        sp(0, 0) + Duration::from_secs(5 * 86400),
    );
    // 10:00 ends before now - 2 h; the 10/12 one starts after now + 24 h.
    assert_eq!(
        titles(all),
        ["Jornal da Tarde", "Cartão Verde", "Roda Viva"]
    );
    let part = guide.window(&cultura(), sp(14, 59), sp(15, 1));
    assert_eq!(titles(part), ["Cartão Verde", "Roda Viva"]);
    assert!(guide.window(&cultura(), sp(16, 0), sp(17, 0)).is_empty());
    assert!(guide.programmes() <= 7, "{}", guide.programmes());
}

#[test]
fn gzip_read_streaming() {
    let now = sp(14, 32);
    let plain = fixture_guide("guide.xml", now).unwrap();
    // Seven bytes at a time: the reader is never read whole.
    let gz = BufReader::with_capacity(7, File::open(fixture("guide.xml.gz")).unwrap());
    let packed = Guide::parse(gz, &wanted(&the_channels()), now).unwrap();
    for ch in the_channels() {
        assert_eq!(
            plain.now_next(&ch, now),
            packed.now_next(&ch, now),
            "{}",
            ch.name
        );
    }
    assert_eq!(plain.programmes(), packed.programmes());
    assert!(packed.programmes() > 0);
}

#[test]
fn malformed_xml_gives_partial_guide_not_panic() {
    let now = sp(14, 32);
    let guide = fixture_guide("bad.xml", now).expect("a partial guide");
    let (cur, next) = guide.now_next(&cultura(), now);
    assert_eq!(cur.unwrap().title, "Cartão Verde");
    assert_eq!(next.unwrap().title, "Roda Viva");
    // Nonsense from the start: an empty guide, no panic.
    for junk in [
        &b"\xff\xfe\x00<<<>>>&&&"[..],
        b"",
        b"<tv><programme channel=",
        b"\x1f\x8b\x08junk",
    ] {
        let _ = Guide::parse(Cursor::new(junk.to_vec()), &wanted(&the_channels()), now);
    }
}

#[test]
fn programmes_capped_at_50000() {
    let now = sp(0, 0);
    let mut xml = String::from("<tv>");
    for i in 0..60_000u64 {
        let at = |s: u64| {
            // From 00:00 -03:00 on, one second each (16.7 h: in the window).
            let t = s;
            format!(
                "20261208{:02}{:02}{:02} -0300",
                t / 3600,
                t / 60 % 60,
                t % 60
            )
        };
        xml.push_str(&format!(
            "<programme channel=\"TVCultura.br\" start=\"{}\" stop=\"{}\"><title>P{i}</title></programme>",
            at(i),
            at(i + 1)
        ));
    }
    xml.push_str("</tv>");
    let guide = Guide::parse(Cursor::new(xml.into_bytes()), &wanted(&[cultura()]), now).unwrap();
    assert_eq!(guide.programmes(), EPG_MAX_PROGRAMMES);
    assert_eq!(guide.now_next(&cultura(), now).0.unwrap().title, "P0");
}

#[test]
fn timezone_offsets_applied() {
    let utc_17 = UNIX_EPOCH + Duration::from_secs(1_796_688_000 + 17 * 3600);
    assert_eq!(parse_time("20261208140000 -0300"), Some(utc_17));
    assert_eq!(parse_time("20261208170000 +0000"), Some(utc_17));
    assert_eq!(parse_time("20261208183000 +0130"), Some(utc_17));
    assert_eq!(parse_time("20261208170000"), Some(utc_17));
    for bad in [
        "",
        "2026120817",
        "20261308170000 +0000",
        "20261208170000 -03:00x",
        "abcdefghijklmn",
    ] {
        assert_eq!(parse_time(bad), None, "{bad}");
    }
    // In a programme: the São Paulo times give the same instant.
    let guide = fixture_guide("guide.xml", sp(14, 0)).unwrap();
    let camara = guide
        .now_next(&channel("TV Câmara HD", None), sp(14, 0))
        .0
        .unwrap()
        .clone();
    assert_eq!((camara.start, camara.stop), (sp(14, 0), sp(15, 0)));
}

#[test]
fn sources_list_first_then_kplayers_two() {
    let list = vec![
        "https://example.com/guide.xml.gz".to_owned(),
        "https://example.com/guide.xml.gz".to_owned(),
    ];
    let got = sources(&list);
    assert_eq!(got[0], "https://example.com/guide.xml.gz");
    assert_eq!(&got[1..], &EPG_BR_URLS.map(String::from)[..]);
    // No http(s), no source.
    assert_eq!(sources(&["file:///etc/passwd".to_owned()]).len(), 2);
    assert_eq!(EPG_TTL, Duration::from_secs(3 * 3600));
}

/// Answers each URL with its body (missing: the network fails for it),
/// counting the calls per URL.
#[derive(Default)]
struct Server {
    bodies: HashMap<String, Vec<u8>>,
    calls: Mutex<Vec<String>>,
}

impl Server {
    fn new(bodies: &[(&str, Vec<u8>)]) -> Arc<Self> {
        Arc::new(Server {
            bodies: bodies
                .iter()
                .map(|(u, b)| (u.to_string(), b.clone()))
                .collect(),
            calls: Mutex::default(),
        })
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Http for Server {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.calls.lock().unwrap().push(url.to_owned());
        match self.bodies.get(url) {
            Some(body) => Ok(Response {
                status: 200,
                body: body.clone(),
            }),
            None => Err(NetError::Failed),
        }
    }
}

fn guide_bytes(gz: bool) -> Vec<u8> {
    std::fs::read(fixture(if gz { "guide.xml.gz" } else { "guide.xml" })).unwrap()
}

#[test]
fn load_reads_users_guides_with_the_user_client_only() {
    let mine = "http://192.168.0.5/guide.xml";
    let theirs = "https://example.com/guide.xml.gz";
    let remote = Server::new(&[
        (theirs, guide_bytes(true)),
        (EPG_BR_URLS[0], guide_bytes(true)),
    ]);
    let user = Server::new(&[(mine, guide_bytes(false))]);
    let cache = tempfile::tempdir().unwrap();
    let net = Net::new(remote.clone(), cache.path().to_path_buf(), 8 << 20).user_http(user.clone());
    let now = sp(14, 32);
    let got = load(
        &net,
        &[mine.to_owned()],
        &sources(&[theirs.to_owned()]),
        &wanted(&the_channels()),
        now,
        false,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(user.calls(), [mine]);
    // epgshare01 answered, so open-epg (its stand-in in KPlayer) is skipped.
    assert_eq!(remote.calls(), [theirs, EPG_BR_URLS[0]]);
    assert!(!got.stale);
    assert_eq!(
        got.guide.now_next(&cultura(), now).0.unwrap().title,
        "Cartão Verde"
    );
}

#[test]
fn load_takes_open_epg_when_epgshare_fails_and_old_copies_when_all_fail() {
    let remote = Server::new(&[(EPG_BR_URLS[1], guide_bytes(true))]);
    let cache = tempfile::tempdir().unwrap();
    let net = Net::new(remote.clone(), cache.path().to_path_buf(), 8 << 20);
    let now = sp(14, 32);
    let cancel = AtomicBool::new(false);
    let w = wanted(&the_channels());
    let got = load(&net, &[], &sources(&[]), &w, now, false, &cancel).unwrap();
    assert_eq!(remote.calls(), EPG_BR_URLS);
    assert_eq!(
        got.guide.now_next(&cultura(), now).1.unwrap().title,
        "Roda Viva"
    );
    // Everything down: the kept copy, marked stale; refresh forces the
    // network first.
    let down = Server::new(&[]);
    let net = Net::new(down.clone(), cache.path().to_path_buf(), 8 << 20);
    let got = load(&net, &[], &sources(&[]), &w, now, true, &cancel).unwrap();
    assert!(got.stale);
    assert_eq!(
        got.guide.now_next(&cultura(), now).0.unwrap().title,
        "Cartão Verde"
    );
    // Nothing kept and nothing answers: an error the screen can show.
    let empty = tempfile::tempdir().unwrap();
    let net = Net::new(down, empty.path().to_path_buf(), 8 << 20);
    assert!(load(&net, &[], &sources(&[]), &w, now, false, &cancel).is_err());
}

#[test]
fn load_refuses_a_captive_portal_page() {
    let html = b"<!DOCTYPE html><html><body>Login to the Wi-Fi</body></html>".to_vec();
    let remote = Server::new(&[(EPG_BR_URLS[0], html), (EPG_BR_URLS[1], guide_bytes(false))]);
    let cache = tempfile::tempdir().unwrap();
    let net = Net::new(remote.clone(), cache.path().to_path_buf(), 8 << 20);
    let now = sp(14, 32);
    let got = load(
        &net,
        &[],
        &sources(&[]),
        &wanted(&the_channels()),
        now,
        false,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(
        got.guide.now_next(&cultura(), now).0.unwrap().title,
        "Cartão Verde"
    );
    let cancelled = AtomicBool::new(true);
    assert!(load(
        &net,
        &[],
        &sources(&[]),
        &wanted(&the_channels()),
        now,
        true,
        &cancelled
    )
    .is_err());
}

#[test]
fn wanted_holds_both_keys_of_each_channel() {
    let w: HashSet<String> = wanted(&[cultura(), channel("TV", None)]);
    // "TV" folds to nothing and gives no key.
    assert_eq!(w.len(), 2, "{w:?}");
    assert!(key_for(&channel("TV", None)).is_empty());
}

#[test]
fn a_name_inside_takes_the_shortest_guide_name() {
    let xml = r#"<tv>
<channel id="a"><display-name>São Paulo/SP  Band Sports HD</display-name></channel>
<channel id="b"><display-name>São Paulo/SP  Band HD</display-name></channel>
<channel id="c"><display-name>São Paulo/SP  Band News</display-name></channel>
<programme channel="a" start="20261208140000 -0300" stop="20261208150000 -0300"><title>Futebol</title></programme>
<programme channel="b" start="20261208140000 -0300" stop="20261208150000 -0300"><title>Novela</title></programme>
<programme channel="c" start="20261208140000 -0300" stop="20261208150000 -0300"><title>Jornal</title></programme>
</tv>"#;
    let band = channel("Band", None);
    let now = sp(14, 30);
    let guide = Guide::parse(
        Cursor::new(xml.as_bytes().to_vec()),
        &wanted(std::slice::from_ref(&band)),
        now,
    )
    .unwrap();
    assert_eq!(guide.now_next(&band, now).0.unwrap().title, "Novela");
}
