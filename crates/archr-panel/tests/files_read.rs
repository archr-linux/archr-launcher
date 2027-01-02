//! Reading files: which places there are, that nothing outside them can be
//! reached, and that what is downloaded is what is on the card.
mod common;
use common::Console;
use serde_json::Value;
use std::io::Read;
use std::os::unix::fs::symlink;
use std::time::Duration;

fn ids(c: &Console, query: &str) -> Vec<String> {
    let v = c.get(&format!("/api/places{query}")).json();
    let list = v["places"].as_array().unwrap();
    list.iter()
        .map(|p| p["id"].as_str().unwrap().to_owned())
        .collect()
}

fn names(v: &Value) -> Vec<&str> {
    v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect()
}

#[test]
fn only_the_places_this_console_has_are_offered() {
    let c = Console::new();
    assert_eq!(ids(&c, ""), ["games"]);
    for d in [
        "bios",
        "savestates",
        "screenshots",
        "themes",
        "modules",
        "bootscreens",
        "music",
    ] {
        std::fs::create_dir_all(c.at("/storage/roms").join(d)).unwrap();
    }
    assert_eq!(
        ids(&c, ""),
        [
            "games",
            "bios",
            "saves",
            "screenshots",
            "themes",
            "modules",
            "bootscreens",
            "music"
        ]
    );
    // The second card's folder is always there; the card is not.
    std::fs::create_dir_all(c.at("/storage/games-external")).unwrap();
    assert!(!ids(&c, "").contains(&"card2".into()));
    c.put(
        "/proc/self/mountinfo",
        "36 25 179:65 / /storage/games-external rw,noatime - exfat /dev/mmcblk0p1 rw\n",
    );
    assert!(ids(&c, "").contains(&"card2".into()));
    assert!(!ids(&c, "").contains(&"internal".into()));
    assert!(ids(&c, "?advanced=1").contains(&"internal".into()));
    let v = c.get("/api/places").json();
    assert!(v["places"][0]["total"].as_u64().unwrap() > 0);
    assert!(v["places"][0]["free"].as_u64().unwrap() > 0);
}

#[test]
fn a_folder_lists_folders_first_and_numbers_by_value() {
    let c = Console::new();
    for f in ["Jogo 10.sfc", "jogo 2.sfc", "Ação \"é\" <b>.sfc", ".oculto"] {
        c.put(&format!("/storage/roms/snes/{f}"), "12345");
    }
    std::fs::create_dir_all(c.at("/storage/roms/snes/zeta")).unwrap();
    let a = c.get("/api/list?place=games&path=snes");
    assert_eq!(a.code, 200);
    let v = a.json();
    assert_eq!(
        names(&v),
        ["zeta", "Ação \"é\" <b>.sfc", "jogo 2.sfc", "Jogo 10.sfc"]
    );
    assert_eq!(v["entries"][0]["dir"], true);
    assert_eq!(v["entries"][2]["size"], 5);
    assert!(v["entries"][2]["modified"].as_u64().unwrap() > 1_600_000_000);
    assert_eq!(v["truncated"], false);
    let v = c.get("/api/list?place=games&path=snes&advanced=1").json();
    assert!(names(&v).contains(&".oculto"));
    assert_eq!(c.get("/api/list?place=games&path=nada").code, 404);
    assert_eq!(c.get("/api/list?place=nada&path=").code, 404);
}

#[test]
fn nothing_outside_a_place_can_be_reached() {
    let c = Console::new();
    c.put("/etc/shadow", "segredo");
    c.put("/storage/.config/system/x", "segredo");
    c.put("/storage/roms/snes/a.sfc", "jogo");
    symlink(c.at("/etc"), c.at("/storage/roms/fora")).unwrap();
    symlink(c.at("/etc/shadow"), c.at("/storage/roms/snes/link.sfc")).unwrap();
    for path in [
        "..",
        "../.config/system/x",
        "%2e%2e/.config/system/x",
        "snes/../../.config/system/x",
        "/etc/shadow",
        "fora/shadow",
        "fora",
        "snes/link.sfc",
        "snes%00",
    ] {
        for api in ["get", "list", "zip"] {
            let a = c.get(&format!("/api/{api}?place=games&path={path}"));
            assert_eq!(a.code, 403, "{api} {path}: {}", a.head);
            assert!(!String::from_utf8_lossy(&a.body).contains("segredo"));
        }
    }
    // The advanced place needs the switch.
    assert_eq!(c.get("/api/list?place=internal&path=").code, 404);
    assert_eq!(c.get("/api/list?place=internal&path=&advanced=1").code, 200);
}

#[test]
fn a_link_from_one_place_to_another_works() {
    let c = Console::new();
    c.put(
        "/proc/self/mountinfo",
        "36 25 179:65 / /storage/games-external rw - exfat /dev/mmcblk0p1 rw\n",
    );
    c.put("/storage/games-external/psp/a.iso", "disco");
    symlink(
        c.at("/storage/games-external/psp"),
        c.at("/storage/roms/psp"),
    )
    .unwrap();
    assert_eq!(c.get("/api/get?place=games&path=psp/a.iso").body, b"disco");
}

#[test]
fn a_file_downloads_whole_or_in_part_and_never_opens_as_a_page() {
    let c = Console::new();
    let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    c.put("/storage/roms/snes/Ação \"é\" #1.sfc", &body);
    let q = "/api/get?place=games&path=snes/A%C3%A7%C3%A3o%20%22%C3%A9%22%20%231.sfc";
    let a = c.get(q);
    assert_eq!((a.code, a.body.len()), (200, body.len()));
    assert!(a.body == body);
    assert_eq!(
        a.header("Content-Type").as_deref(),
        Some("application/octet-stream")
    );
    assert_eq!(
        a.header("Content-Disposition").as_deref(),
        Some("attachment; filename*=UTF-8''A%C3%A7%C3%A3o%20%22%C3%A9%22%20%231.sfc")
    );
    assert_eq!(a.header("Accept-Ranges").as_deref(), Some("bytes"));
    let part = |r: &str| c.send("GET", q, &format!("Range: {r}\r\n"), b"");
    let a = part("bytes=5-9");
    assert_eq!((a.code, a.body.as_slice()), (206, &body[5..10]));
    assert_eq!(
        a.header("Content-Range").as_deref(),
        Some("bytes 5-9/200000")
    );
    assert_eq!(part("bytes=199990-").body, body[199_990..]);
    assert_eq!(part("bytes=199990-999999").body, body[199_990..]);
    assert_eq!(part("bytes=-4").body, body[199_996..]);
    let a = part("bytes=200000-");
    assert_eq!(
        (a.code, a.header("Content-Range").unwrap().as_str()),
        (416, "bytes */200000")
    );
    // Several ranges, or nonsense: the whole file.
    for r in ["bytes=0-1,4-5", "bytes=9-5", "lines=1-2", "bytes=a-b"] {
        assert_eq!(part(r).code, 200, "{r}");
    }
    c.put("/storage/roms/snes/vazio.sfc", "");
    let a = c.get("/api/get?place=games&path=snes/vazio.sfc");
    assert_eq!((a.code, a.body.len()), (200, 0));
    assert_eq!(c.get("/api/get?place=games&path=snes").code, 404);
}

#[test]
fn a_selection_downloads_as_one_zip() {
    let c = Console::new();
    let big: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 253) as u8).collect();
    c.put("/storage/roms/snes/Ação.sfc", &big);
    c.put("/storage/roms/snes/media/a/b.png", "png");
    c.put("/storage/roms/snes/outro.sfc", "fora da escolha");
    c.put("/etc/shadow", "segredo");
    symlink(c.at("/etc/shadow"), c.at("/storage/roms/snes/media/link")).unwrap();
    let a = c.get("/api/zip?place=games&path=snes/A%C3%A7%C3%A3o.sfc&path=snes/media");
    assert_eq!(a.code, 200, "{}", a.head);
    assert!(a.header("Content-Disposition").unwrap().ends_with(".zip"));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(a.body)).unwrap();
    let mut found: Vec<String> = z
        .file_names()
        .map(str::to_owned)
        .filter(|n| !n.ends_with('/'))
        .collect();
    found.sort();
    assert_eq!(found, ["Ação.sfc", "media/a/b.png"]);
    let mut out = Vec::new();
    z.by_name("Ação.sfc")
        .unwrap()
        .read_to_end(&mut out)
        .unwrap();
    assert!(out == big);
    assert_eq!(c.get("/api/zip?place=games").code, 400);
}

#[test]
fn with_a_game_open_files_list_but_do_not_download() {
    let c = Console::new();
    c.put("/storage/roms/snes/a.sfc", "jogo");
    c.put("/run/archr/current-game", "/roms/snes/a.sfc\n1\n");
    assert_eq!(c.get("/api/list?place=games&path=snes").code, 200);
    for api in ["get", "zip"] {
        let a = c.get(&format!("/api/{api}?place=games&path=snes/a.sfc"));
        assert_eq!((a.code, a.error().as_str()), (409, "paused"));
    }
}

#[test]
fn a_download_under_way_waits_for_the_game_to_close() {
    use std::io::Write;
    let c = Console::new();
    let big = vec![7u8; 40 * 1024 * 1024];
    c.put("/storage/roms/psp/a.iso", &big);
    let mut s = c.connect();
    s.write_all(
        c.head("GET", "/api/get?place=games&path=psp/a.iso", "", 0)
            .as_bytes(),
    )
    .unwrap();
    let mut first = [0u8; 4096];
    s.read_exact(&mut first).unwrap();
    let game = c.put("/run/archr/current-game", "/roms/x\n1\n");
    let reader = std::thread::spawn(move || {
        let mut all = first.to_vec();
        s.read_to_end(&mut all).unwrap();
        all.len()
    });
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!reader.is_finished(), "went on during the game");
    std::fs::remove_file(game).unwrap();
    assert!(reader.join().unwrap() > big.len());
}
