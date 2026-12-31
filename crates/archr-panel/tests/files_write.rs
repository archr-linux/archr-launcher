//! Changing files: an upload is whole or it is not there, nothing is ever
//! overwritten, and nothing is written while a game is open.
mod common;
use archr_files::files::mounts::Fs;
use archr_files::files::ops::Env;
use common::{Answer, Console};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const GAME: &str = "/run/archr/current-game";

fn put(c: &Console, q: &str, body: &[u8]) -> Answer {
    c.send("PUT", &format!("/api/put?place=games&{q}"), "", body)
}

fn names(c: &Console, dir: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(c.at(dir))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    v.sort();
    v
}

/// Waits for the job to end: its last state.
fn ended(c: &Console) -> Value {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let v = c.get("/api/jobs").json()["job"].clone();
        if v["state"] != "running" {
            return v;
        }
        assert!(Instant::now() < until, "{v}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_upload_lands_whole_and_never_over_a_file() {
    let c = Console::new();
    c.put("/storage/roms/snes/a.sfc", "velho");
    let a = put(&c, "path=snes&name=a.sfc&size=4&offset=0&stamp=1", b"novo");
    assert_eq!(
        (a.code, a.json()["name"].as_str()),
        (200, Some("a (1).sfc"))
    );
    assert_eq!(
        fs::read(c.at("/storage/roms/snes/a.sfc")).unwrap(),
        b"velho"
    );
    assert_eq!(
        fs::read(c.at("/storage/roms/snes/a (1).sfc")).unwrap(),
        b"novo"
    );
    let a = put(&c, "path=snes&name=vazio.sfc&size=0&offset=0&stamp=1", b"");
    assert_eq!(a.code, 200);
    assert_eq!(
        names(&c, "/storage/roms/snes"),
        ["a (1).sfc", "a.sfc", "vazio.sfc"]
    );
}

#[test]
fn a_name_is_made_safe_or_refused() {
    let c = Console::new();
    fs::create_dir_all(c.at("/storage/roms/snes")).unwrap();
    let a = put(
        &c,
        "path=snes&name=..%2F..%2FA%C3%A7%C3%A3o%3F.sfc&size=1&offset=0&stamp=1",
        b"x",
    );
    assert_eq!(a.json()["name"], "Ação_.sfc");
    for name in ["", ".oculto", "..", "%2F"] {
        let a = put(
            &c,
            &format!("path=snes&name={name}&size=1&offset=0&stamp=1"),
            b"x",
        );
        assert_eq!((a.code, a.error().as_str()), (400, "name"), "{name}");
    }
    let long = "a".repeat(253);
    let a = put(
        &c,
        &format!("path=snes&name={long}&size=1&offset=0&stamp=1"),
        b"x",
    );
    assert_eq!((a.code, a.error().as_str()), (400, "name"));
    assert_eq!(
        put(&c, "path=nada&name=a&size=1&offset=0&stamp=1", b"x").code,
        404
    );
    assert_eq!(
        put(&c, "path=..&name=a&size=1&offset=0&stamp=1", b"x").code,
        403
    );
    // The sizes must agree.
    assert_eq!(
        put(&c, "path=snes&name=a&size=5&offset=0&stamp=1", b"x").code,
        400
    );
    assert_eq!(
        put(&c, "path=snes&name=a&size=1&offset=3&stamp=1", b"x").code,
        400
    );
    assert_eq!(names(&c, "/storage/roms/snes"), ["Ação_.sfc"]);
}

#[test]
fn a_cut_upload_goes_on_from_where_it_stopped() {
    let c = Console::new();
    fs::create_dir_all(c.at("/storage/roms/psp")).unwrap();
    let body: Vec<u8> = (0..500_000u32).map(|i| (i % 249) as u8).collect();
    let q = "path=psp&name=a.iso&size=500000&stamp=77";
    let mut s = c.connect();
    s.write_all(
        c.head(
            "PUT",
            &format!("/api/put?place=games&{q}&offset=0"),
            "",
            500_000,
        )
        .as_bytes(),
    )
    .unwrap();
    s.write_all(&body[..200_000]).unwrap();
    s.shutdown(std::net::Shutdown::Both).unwrap();
    let received = || {
        c.get(&format!("/api/put?place=games&{q}")).json()["received"]
            .as_u64()
            .unwrap()
    };
    until("the first part", || received() == 200_000);
    // Nothing under the final name, and the page does not list the rest.
    assert_eq!(names(&c, "/storage/roms/psp"), [".a.iso.part"]);
    assert_eq!(
        c.get("/api/list?place=games&path=psp").json()["entries"],
        json!([])
    );
    // From another point: refused, and told the right one.
    let a = put(&c, &format!("{q}&offset=100000"), &body[100_000..]);
    assert_eq!((a.code, a.error().as_str()), (409, "offset"));
    assert_eq!(a.json()["received"], 200_000);
    // Another file of the same name does not go on from this one's part.
    let other = c
        .get("/api/put?place=games&path=psp&name=a.iso&size=500000&stamp=78")
        .json();
    assert_eq!(other["received"], 0);
    assert_eq!(
        put(&c, &format!("{q}&offset=200000"), &body[200_000..]).code,
        200
    );
    assert_eq!(names(&c, "/storage/roms/psp"), ["a.iso"]);
    assert!(fs::read(c.at("/storage/roms/psp/a.iso")).unwrap() == body);
}

#[test]
fn a_new_connection_takes_over_one_that_hangs() {
    let c = Console::new();
    fs::create_dir_all(c.at("/storage/roms/psp")).unwrap();
    let q = "place=games&path=psp&name=a.iso&size=10&stamp=1";
    let mut hung = c.connect();
    hung.write_all(
        c.head("PUT", &format!("/api/put?{q}&offset=0"), "", 10)
            .as_bytes(),
    )
    .unwrap();
    hung.write_all(b"01234").unwrap();
    until("half", || {
        c.get(&format!("/api/put?{q}")).json()["received"] == 5
    });
    // Another file of that name must wait for the one on its way.
    let a = put(&c, "path=psp&name=a.iso&size=3&offset=0&stamp=9", b"abc");
    assert_eq!((a.code, a.error().as_str()), (409, "busy"));
    assert_eq!(
        put(&c, "path=psp&name=a.iso&size=10&stamp=1&offset=5", b"56789").code,
        200
    );
    let _ = hung.write_all(b"XXXXX");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(names(&c, "/storage/roms/psp"), ["a.iso"]);
    assert_eq!(
        fs::read(c.at("/storage/roms/psp/a.iso")).unwrap(),
        b"0123456789"
    );
}

#[test]
fn a_cancelled_upload_leaves_nothing() {
    let c = Console::new();
    fs::create_dir_all(c.at("/storage/roms/psp")).unwrap();
    let mut s = c.connect();
    let q = "/api/put?place=games&path=psp&name=a.iso&size=10&stamp=1";
    s.write_all(c.head("PUT", &format!("{q}&offset=0"), "", 10).as_bytes())
        .unwrap();
    s.write_all(b"01234").unwrap();
    until("half", || c.get(q).json()["received"] == 5);
    let a = c.post(
        "/api/put/cancel",
        &json!({ "place": "games", "path": "psp", "name": "a.iso" }),
    );
    assert_eq!(a.code, 200);
    let _ = s.write_all(b"56789");
    std::thread::sleep(Duration::from_millis(200));
    assert!(names(&c, "/storage/roms/psp").is_empty());
}

#[test]
fn no_room_and_a_file_too_big_for_the_card_are_told_before_a_byte() {
    const MB: u64 = 1024 * 1024;
    let free = Arc::new(AtomicU64::new(64 * MB + 3));
    let f = free.clone();
    let c = Console::with_env(Env {
        free: Arc::new(move |_| Ok(f.load(Ordering::SeqCst))),
        caps_of: Arc::new(|_| Fs::Vfat.caps()),
        ..Env::default()
    });
    fs::create_dir_all(c.at("/storage/roms/psp")).unwrap();
    // 64 MB stay free.
    let a = put(&c, "path=psp&name=a&size=4&offset=0&stamp=1", b"1234");
    assert_eq!((a.code, a.error().as_str()), (507, "no_space"));
    assert_eq!(
        put(&c, "path=psp&name=a&size=3&offset=0&stamp=1", b"123").code,
        200
    );
    free.store(u64::MAX, Ordering::SeqCst);
    let mut s = c.connect();
    let size = 4u64 << 30;
    let q = format!("/api/put?place=games&path=psp&name=b.iso&size={size}&offset=0&stamp=1");
    s.write_all(c.head("PUT", &q, "", size).as_bytes()).unwrap();
    let a = Console::receive(s);
    assert_eq!((a.code, a.error().as_str()), (413, "too_big"));
    assert_eq!(names(&c, "/storage/roms/psp"), ["a"]);
}

#[test]
fn every_change_is_refused_while_a_game_is_open() {
    let c = Console::new();
    c.put("/storage/roms/snes/a.sfc", "jogo");
    let game = c.put(GAME, "/roms/x\n1\n");
    let one = json!({ "place": "games", "path": "snes", "name": "n", "paths": ["snes/a.sfc"], "to_place": "games", "to": "" });
    for api in ["mkdir", "rename", "delete", "copy", "move", "put/cancel"] {
        let a = c.post(&format!("/api/{api}"), &one);
        assert_eq!((a.code, a.error().as_str()), (409, "paused"), "{api}");
    }
    let a = put(&c, "path=snes&name=b&size=1&offset=0&stamp=1", b"x");
    assert_eq!((a.code, a.error().as_str()), (409, "paused"));
    assert_eq!(names(&c, "/storage/roms/snes"), ["a.sfc"]);
    let ask = "/api/put?place=games&path=snes&name=b&size=1&stamp=1";
    assert_eq!(c.get(ask).json()["paused"], true);
    fs::remove_file(game).unwrap();
    assert_eq!(c.get(ask).json()["paused"], false);
}

#[test]
fn an_upload_under_way_waits_for_the_game_and_ends_whole() {
    let c = Console::new();
    fs::create_dir_all(c.at("/storage/roms/psp")).unwrap();
    let body = vec![9u8; 400_000];
    let q = "/api/put?place=games&path=psp&name=a.iso&size=400000&stamp=1";
    let mut s = c.connect();
    s.write_all(
        c.head("PUT", &format!("{q}&offset=0"), "", 400_000)
            .as_bytes(),
    )
    .unwrap();
    s.write_all(&body[..100_000]).unwrap();
    until("the first part", || c.get(q).json()["received"] == 100_000);
    let game = c.put(GAME, "/roms/x\n1\n");
    std::thread::sleep(Duration::from_millis(100));
    s.write_all(&body[100_000..]).unwrap();
    std::thread::sleep(Duration::from_millis(900));
    // The read that was already waiting may bring one block.
    assert!(c.get(q).json()["received"].as_u64().unwrap() <= 100_000 + 64 * 1024);
    fs::remove_file(game).unwrap();
    assert_eq!(Console::receive(s).code, 200);
    assert!(fs::read(c.at("/storage/roms/psp/a.iso")).unwrap() == body);
}

#[test]
fn a_folder_is_made_and_an_item_renamed() {
    let c = Console::new();
    c.put("/storage/roms/snes/quebra\nde \"linha\".sfc", "x");
    c.put("/storage/roms/snes/b.sfc", "b");
    let mk = |path: &str, name: &str| {
        c.post(
            "/api/mkdir",
            &json!({ "place": "games", "path": path, "name": name }),
        )
    };
    assert_eq!(mk("snes", "Traduções").code, 200);
    assert!(c.at("/storage/roms/snes/Traduções").is_dir());
    let a = mk("snes", "Traduções");
    assert_eq!((a.code, a.error().as_str()), (409, "exists"));
    let ren = |path: &str, name: &str| {
        c.post(
            "/api/rename",
            &json!({ "place": "games", "path": path, "name": name }),
        )
    };
    assert_eq!(
        ren("snes/quebra\nde \"linha\".sfc", "Bom nome #1.sfc").code,
        200
    );
    assert_eq!(ren("snes/b.sfc", "Bom nome #1.sfc").error(), "exists");
    for bad in ["", "..", "a/b", "a\u{0}b", "a?b", ".x", "x."] {
        assert_eq!(ren("snes/b.sfc", bad).error(), "name", "{bad:?}");
        assert_eq!(mk("snes", bad).error(), "name", "{bad:?}");
    }
    assert_eq!(ren("snes/nada", "x").code, 404);
    assert_eq!(
        names(&c, "/storage/roms/snes"),
        ["Bom nome #1.sfc", "Traduções", "b.sfc"]
    );
}

#[test]
fn deleting_removes_folders_and_links_but_never_a_links_target() {
    let c = Console::new();
    c.put("/etc/fica", "x");
    c.put("/storage/roms/snes/hack/a/b.sfc", "x");
    c.put("/storage/roms/snes/c.sfc", "x");
    symlink(c.at("/etc"), c.at("/storage/roms/snes/hack/link")).unwrap();
    symlink(c.at("/etc"), c.at("/storage/roms/snes/atalho")).unwrap();
    let a = c.post(
        "/api/delete",
        &json!({ "place": "games", "paths": ["snes/hack", "snes/atalho"] }),
    );
    assert_eq!(a.code, 200, "{}", a.error());
    let end = ended(&c);
    assert_eq!(
        (end["state"].as_str(), end["kind"].as_str()),
        (Some("done"), Some("delete"))
    );
    assert_eq!(names(&c, "/storage/roms/snes"), ["c.sfc"]);
    assert!(c.at("/etc/fica").exists());
}

#[test]
fn the_places_themselves_cannot_be_changed() {
    let c = Console::new();
    c.put("/storage/roms/bios/a.bin", "x");
    c.put("/storage/roms/snes/a.sfc", "x");
    for (place, path) in [
        ("games", "bios"),
        ("games", ""),
        ("internal", "roms"),
        ("games", "."),
    ] {
        let body = json!({ "place": place, "path": path, "paths": [path], "name": "n", "to_place": "games", "to": "snes" });
        for api in ["rename", "delete", "move"] {
            let a = c.post(&format!("/api/{api}?advanced=1"), &body);
            assert_eq!(a.code, 403, "{api} {place} {path:?}: {}", a.error());
        }
    }
    let out =
        json!({ "place": "games", "paths": ["../.config"], "to_place": "games", "to": "snes" });
    for api in ["delete", "move", "copy"] {
        assert_eq!(c.post(&format!("/api/{api}"), &out).code, 403);
    }
    for paths in [json!([]), json!("snes"), json!([7]), Value::Null] {
        assert_eq!(
            c.post("/api/delete", &json!({ "place": "games", "paths": paths }))
                .code,
            400
        );
    }
    assert_eq!(names(&c, "/storage/roms"), ["bios", "snes"]);
}

#[test]
fn copy_and_move_keep_both_when_the_name_exists() {
    let c = Console::new();
    c.put("/storage/roms/snes/a.sfc", "um");
    c.put("/storage/roms/gba/a.sfc", "dois");
    let go = |api: &str, paths: Value, to: &str| {
        c.post(
            &format!("/api/{api}"),
            &json!({ "place": "games", "paths": paths, "to_place": "games", "to": to }),
        )
    };
    assert_eq!(go("copy", json!(["snes/a.sfc"]), "gba").code, 200);
    assert_eq!(ended(&c)["state"], "done");
    assert_eq!(names(&c, "/storage/roms/gba"), ["a (1).sfc", "a.sfc"]);
    assert_eq!(
        fs::read(c.at("/storage/roms/gba/a (1).sfc")).unwrap(),
        b"um"
    );
    assert_eq!(go("move", json!(["gba/a.sfc"]), "snes").code, 200);
    assert_eq!(ended(&c)["state"], "done");
    assert_eq!(names(&c, "/storage/roms/snes"), ["a (1).sfc", "a.sfc"]);
    // Into itself, and to where it already is.
    assert_eq!(go("move", json!(["snes"]), "snes").error(), "into_itself");
    assert_eq!(go("move", json!(["snes/a.sfc"]), "snes").error(), "same");
    assert_eq!(names(&c, "/storage/roms/snes"), ["a (1).sfc", "a.sfc"]);
}

#[test]
fn a_copy_tells_its_progress_waits_for_a_game_and_cancels_clean() {
    let c = Console::new();
    c.put("/storage/roms/psp/a.iso", vec![1u8; 48 * 1024 * 1024]);
    fs::create_dir_all(c.at("/storage/roms/ps2")).unwrap();
    let body =
        json!({ "place": "games", "paths": ["psp/a.iso"], "to_place": "games", "to": "ps2" });
    assert_eq!(c.post("/api/copy", &body).code, 200);
    let game = c.put(GAME, "/roms/x\n1\n");
    std::thread::sleep(Duration::from_millis(300));
    let job = || c.get("/api/jobs").json()["job"].clone();
    let one = job();
    if one["state"] == "running" {
        std::thread::sleep(Duration::from_millis(500));
        let two = job();
        assert_eq!(two["bytes"], one["bytes"], "went on during the game");
        assert_eq!(two["total"], 48 * 1024 * 1024);
        assert_eq!(two["current"], "a.iso");
        fs::remove_file(&game).unwrap();
        c.put(GAME, "/roms/x\n1\n");
        assert_eq!(c.post("/api/jobs/cancel", &json!({})).code, 200);
        assert_eq!(ended(&c)["state"], "cancelled");
        assert!(names(&c, "/storage/roms/ps2").is_empty());
    } else {
        panic!("the copy ended before the game: make the file bigger");
    }
}

#[test]
fn one_job_at_a_time() {
    let gate = Arc::new(AtomicU64::new(0));
    let g = gate.clone();
    let c = Console::with_env(Env {
        on_block: Some(Arc::new(move || {
            while g.load(Ordering::SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
        })),
        ..Env::default()
    });
    c.put("/storage/roms/psp/a.iso", vec![1u8; 1024 * 1024]);
    fs::create_dir_all(c.at("/storage/roms/ps2")).unwrap();
    assert_eq!(c.get("/api/jobs").json()["job"], Value::Null);
    let body =
        json!({ "place": "games", "paths": ["psp/a.iso"], "to_place": "games", "to": "ps2" });
    assert_eq!(c.post("/api/copy", &body).code, 200);
    let a = c.post("/api/copy", &body);
    assert_eq!((a.code, a.error().as_str()), (409, "busy"));
    gate.store(1, Ordering::SeqCst);
    assert_eq!(ended(&c)["state"], "done");
    assert_eq!(names(&c, "/storage/roms/ps2"), ["a.iso"]);
}

#[test]
fn a_part_nobody_touched_for_a_day_is_swept() {
    let c = Console::new();
    let old = c.put("/storage/roms/snes/.velho.iso.part", "x");
    let new = c.put("/storage/roms/snes/.novo.iso.part", "x");
    let mine = c.put("/storage/roms/snes/meu.part", "x");
    let day = Duration::from_secs(25 * 3600);
    for p in [&old, &mine] {
        let f = fs::File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() - day).unwrap();
    }
    let game = c.put(GAME, "/roms/x\n1\n");
    c.get("/api/list?place=games&path=snes");
    assert!(old.exists(), "swept during a game");
    fs::remove_file(game).unwrap();
    c.get("/api/list?place=games&path=snes");
    assert!(!old.exists() && new.exists() && mine.exists());
}

#[test]
fn the_launcher_is_told_which_game_folders_changed() {
    let c = Console::new();
    let told = |what: &str, folders: &[&str]| {
        let dir = c.at("/run/archr/lists");
        let read = || {
            let mut l: Vec<String> = fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().into_string().unwrap())
                .collect();
            l.sort();
            l
        };
        until(what, || read() == folders);
        fs::remove_dir_all(&dir).unwrap();
    };
    for dir in ["snes/hacks", "gba", "bios"] {
        fs::create_dir_all(c.at("/storage/roms").join(dir)).unwrap();
    }
    assert_eq!(
        put(
            &c,
            "path=snes/hacks&name=a.sfc&size=1&stamp=1&offset=0",
            b"x"
        )
        .code,
        200
    );
    told("an upload", &["snes"]);
    c.post(
        "/api/rename",
        &json!({ "place": "games", "path": "snes/hacks/a.sfc", "name": "b.sfc" }),
    );
    told("a rename", &["snes"]);
    c.post("/api/move", &json!({ "place": "games", "paths": ["snes/hacks/b.sfc"], "to_place": "games", "to": "gba" }));
    told("a move, both ends", &["gba", "snes"]);
    c.post(
        "/api/copy",
        &json!({ "place": "games", "paths": ["gba/b.sfc"], "to_place": "games", "to": "snes" }),
    );
    told("a copy, only where it goes", &["snes"]);
    c.post(
        "/api/copy",
        &json!({ "place": "games", "paths": ["gba"], "to_place": "games", "to": "snes" }),
    );
    told("a folder copied into another", &["snes"]);
    c.post(
        "/api/delete",
        &json!({ "place": "games", "paths": ["gba/b.sfc"] }),
    );
    told("a delete", &["gba"]);
}
