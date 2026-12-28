//! What the Clássico draws is text a person reads: never a catalog key, a
//! `key|name=value` reference or an `@` literal marker (the forms the
//! settings core hands both launchers). Every Settings page, every row's
//! panel, the System information items, Diagnostics and Error reports,
//! in Portuguese and English, with readings that fill every template;
//! and no row with an empty label.
use archr_launcher::{paths::Paths, settings::Backend};
use archr_mini::{
    grid::Grid,
    model::{self, Focus, Look},
    palette::VERDE,
};
use archr_ui::{
    i18n::I18n,
    settings::{diag, information_value, reports, Id, Page, Settings},
    shell::Shell,
    state::{App, DataSource},
};
use std::{fs, os::unix::fs::symlink, path::Path, time::SystemTime};

#[path = "../../archr-ui/tests/common/mod.rs"]
mod common;

/// A console root: the host's /proc and /sys for the readings, a battery
/// of its own, an ArcherOS release and a system.cfg with the services on.
fn console() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    symlink("/proc", r.join("proc")).unwrap();
    let battery = r.join("sys/class/power_supply/battery");
    fs::create_dir_all(&battery).unwrap();
    for (name, value) in [
        ("type", "Battery"),
        ("capacity", "91"),
        ("status", "Discharging"),
        ("voltage_now", "3760000"),
        ("current_now", "-727000"),
        ("health", "Good"),
        ("charge_full_design", "4000000"),
    ] {
        fs::write(battery.join(name), value).unwrap();
    }
    fs::create_dir_all(r.join("etc")).unwrap();
    fs::write(
        r.join("etc/os-release"),
        "NAME=ArcherOS\nVERSION=3.3.1\nBUILD_ID=20261223\nOS_BUILD=20261223.2\n",
    )
    .unwrap();
    let cfg = r.join("storage/.config/system/configs");
    fs::create_dir_all(&cfg).unwrap();
    fs::write(
        cfg.join("system.cfg"),
        "samba.enabled=1\nhttp.enabled=1\nssh.enabled=1\nroot.password=archr\n",
    )
    .unwrap();
    fs::create_dir_all(r.join("storage/roms")).unwrap();
    fs::create_dir_all(r.join("tmp")).unwrap();
    fs::create_dir_all(r.join("run/archr-launcher")).unwrap();
    root
}

/// The loaded state with what the host reads later filled in too.
fn loaded(root: &Path) -> Settings {
    let backend = Backend::new(Paths::new(Some(root.to_owned())));
    let mut state = backend.load().unwrap();
    state.minimal = true;
    state.loading = false;
    state.host = "archr-dd4b".into();
    state.access_ip = "192.168.3.10".into();
    for id in [Id::Samba, Id::Http, Id::Ssh] {
        state.values.insert(id, "1".into());
    }
    // The system card with its ROMs partition, the newest backup.
    state.storage.card = Some(archr_ui::settings::storage::Card {
        name: "settings.card_internal".into(),
        detail: "settings.card_parts|system=@1.2 GB|roms=@15.2 GB".into(),
        percent: 40,
    });
    state.storage.second = Some(archr_ui::settings::storage::Card {
        name: "settings.card_external|label=GAMES".into(),
        detail: "settings.used_total|used=@3.1 GB|total=@29.7 GB".into(),
        percent: 10,
    });
    state.diag.facts = Some(diag::Facts {
        backend: Some("ramoops".into()),
        crashes: 2,
        last: Some(diag::Report {
            name: "archr-relatorio-20261218-1903.zip".into(),
            bytes: 57 * 1024,
            at: SystemTime::now(),
        }),
    });
    state.reports.facts = Some(reports::Facts {
        queued: 1,
        sent_today: 2,
        last: Some(reports::Last::new(
            "2026-12-27_21-04-11.txt".into(),
            true,
            "21:05".into(),
            "ArchR error report\nwhen: 2026-12-27 21:04:11 -0300\nevent: game\n\
             what: mupen64plus-arch\nsystem: n64 (Nintendo 64)\n\
             game: Super Mario 64 (USA).z64\nexit: 139 (SIGSEGV) after 42 s\n",
        )),
        console_id: Some("e053aa15d3d9".into()),
    });
    state
}

/// What one frame says, joined.
fn said(g: &mut Grid, data: &common::FakeData, shell: &Shell, state: &Settings) -> Vec<String> {
    let look = Look {
        palette: VERDE,
        shelf: false,
        games_carousel: false,
        systems_carousel: false,
    };
    g.said = Some(Vec::new());
    let app = App::new(10);
    model::draw(
        g,
        &look,
        &app,
        data as &dyn DataSource,
        shell,
        Some(state),
        Focus::default(),
        1_766_900_000,
    );
    g.said.take().unwrap_or_default()
}

/// Why `text` is not something a person reads, if it is not.
fn raw(text: &str) -> Option<&'static str> {
    if text.contains('|') {
        return Some("a `|` reference");
    }
    if let Some(open) = text.find('{') {
        if text[open..].contains('}') {
            return Some("an unfilled {placeholder}");
        }
    }
    for token in text.split_whitespace() {
        let token = token.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | '·' | ':' | '…'));
        if token.starts_with('@') && token.len() > 1 {
            return Some("an `@` literal");
        }
        let lower = token.to_lowercase();
        let mut parts = lower.split('.');
        let key = parts.next().is_some_and(|p| {
            !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        }) && parts.clone().count() >= 1
            && parts
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        // Host names and files (archr-dd4b, .zip) are not keys; a key has a
        // known namespace before its first dot.
        let namespace = lower.split('.').next().unwrap_or_default();
        if key
            && [
                "settings", "info", "power", "diag", "reports", "launcher", "mini", "menu",
                "remote", "storage", "updates", "modules", "compat", "network", "time", "store",
                "hint", "cheevos", "savesync", "roms", "bios", "pad", "idle",
            ]
            .contains(&namespace)
        {
            return Some("a raw key");
        }
    }
    None
}

fn pages(state: &Settings) -> Vec<Page> {
    use Page::*;
    let mut all = vec![
        Root,
        Sound,
        System,
        Region,
        Info,
        Network,
        Wifi,
        Bluetooth,
        Games,
        Netplay,
        Scraper,
        ScraperMedia,
        Storage,
        Mangohud,
        MangohudItems,
        Achievements,
        Controls,
        LauncherControls,
        Hotkeys,
        Updates,
        UpdatePackages,
        Modules,
        ModuleStore,
        RaImport,
        Roms,
        UsbAdapters,
        Diagnostics,
        Bios,
        Resume,
        Power,
        IdleScreen,
        InGame,
        Performance,
        Image,
        Rumble,
        StickLeds,
        SaveSync,
        Shortcuts,
        Toasts,
        ErrorReports,
        PadTest,
        DateTime,
        Launcher,
        LauncherLog,
        Compat,
        RemoteSupport,
        Classic,
    ];
    all.extend((0..state.info.cards.len()).map(InfoDetail));
    all
}

#[test]
fn every_page_says_text_not_keys_in_both_languages() {
    let root = console();
    let base = loaded(root.path());
    assert!(base.info.cards.len() >= 5, "{:?}", base.info.cards.len());
    let data = common::FakeData::default();
    let mut g = Grid::new(640, 480, false);
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
    let mut problems = Vec::new();
    let mut frames = 0;
    for language in ["pt_BR", "en"] {
        let shell = Shell {
            catalog: I18n::load(&locales, Some(language), None),
            ..Shell::default()
        };
        for page in pages(&base) {
            let mut state = base.clone();
            state.open(page);
            let rows = state.visible_rows();
            // Each row's panel, the page's own drawing when it has none.
            let cursors = if rows.is_empty() {
                (0..6).collect::<Vec<_>>()
            } else {
                (0..rows.len()).collect()
            };
            for cursor in cursors {
                state.cursor = cursor;
                for text in said(&mut g, &data, &shell, &state) {
                    if let Some(why) = raw(&text) {
                        problems.push(format!("{language} {page:?} row {cursor}: {why}: {text:?}"));
                    }
                }
                frames += 1;
            }
            for row in &rows {
                let label = information_value(&shell.catalog, &state.label(row));
                if label.trim().is_empty() {
                    problems.push(format!("{language} {page:?}: {:?} has no label", row.id));
                }
            }
        }
    }
    problems.sort();
    problems.dedup();
    assert!(
        problems.is_empty(),
        "{frames} frames:\n{}",
        problems.join("\n")
    );
}

/// A long value is cut before the label it stands beside, and a label is
/// never left empty for it (Atualizações with 6 updates, the version).
#[test]
fn a_long_value_never_takes_the_label() {
    use archr_mini::ui::{self, Place, Row, Rows, Words};
    let rows = [
        Row::new("Atualizações").right("v3.3.1 · 20261223.2 · 6 atualizações"),
        Row::new("Versão do launcher").right("09c5370 · Ellegance"),
        Row {
            value: Some("Clássico — o que só usa texto e linhas".into()),
            ..Row::new("Tipo de launcher")
        },
    ];
    for x1 in [200, 260, 320] {
        for selected in 0..rows.len() {
            let mut g = Grid::new(640, 480, false);
            g.said = Some(Vec::new());
            let row = |i: usize| rows[i].clone();
            let words = Words {
                on: "Ligado",
                off: "Desligado",
            };
            ui::list(
                &mut g,
                &Rows::of(rows.len(), &row),
                Place {
                    x0: 0,
                    x1,
                    top: 18,
                    bottom: 100,
                    selected,
                },
                &words,
            );
            let said = g.said.take().unwrap();
            for label in ["Atualizações", "Versão do launcher", "Tipo de launcher"] {
                assert!(
                    said.iter().any(|s| s == label),
                    "{x1} {selected}: {label} in {said:?}"
                );
            }
        }
    }
}

/// The version row names no theme in the Clássico (it has none), and its
/// label stays whole.
#[test]
fn the_version_row_is_the_version_alone() {
    let root = console();
    let mut state = loaded(root.path());
    state.open(Page::System);
    state.launcher_facts(archr_ui::settings::launcher::Facts {
        games: 1,
        missing: 0,
        cover_bytes: 0,
        hidden: 0,
        recent: 0,
        synced: None,
        version: "09c5370".into(),
        semver: "0.21.17".into(),
    });
    state.cursor = state.row_of(Id::LauncherVersion);
    let data = common::FakeData::default();
    let mut g = Grid::new(640, 480, false);
    let said = said(&mut g, &data, &Shell::default(), &state);
    // The row may cut it; its panel says it whole, with no theme.
    let all = said.join(" ");
    assert!(
        all.contains("Launcher in use: 0.21.17 · 09c5370"),
        "{said:?}"
    );
    assert!(!all.contains("theme"), "{said:?}");
    assert!(said.iter().any(|s| s == "Launcher version"), "{said:?}");
}

/// A connected Wi-Fi reads on the Network card and its page: the
/// interface, the address, the network's name and the signal.
#[test]
fn a_connected_wifi_shows_on_the_card_and_its_page() {
    use archr_launcher::settings::{network_card, Net};
    let root = console();
    let mut state = loaded(root.path());
    let at = 4;
    state.info.cards[at] = network_card(&Net {
        interface: "wlan0".into(),
        ip: "192.168.3.22".into(),
        wireless: true,
        ssid: "doppel".into(),
        signal: Some(-49),
        wifi_on: true,
        gateway: "192.168.3.1".into(),
        dns: "192.168.3.1".into(),
        mac: "e8:4e:06:12:34:56".into(),
        hostname: "archr-dd4b".into(),
    });
    let data = common::FakeData::default();
    let mut g = Grid::new(640, 480, false);
    let shell = Shell::default();
    state.open(Page::Info);
    let card = said(&mut g, &data, &shell, &state).join("\n");
    assert!(card.contains("Wi-Fi connected"), "{card}");
    assert!(card.contains("192.168.3.22 · archr-dd4b"), "{card}");
    state.open(Page::InfoDetail(at));
    let page = said(&mut g, &data, &shell, &state).join("\n");
    for want in [
        "wlan0",
        "192.168.3.22",
        "doppel",
        "-49 dBm",
        "e8:4e:06:12:34:56",
    ] {
        assert!(page.contains(want), "{want}: {page}");
    }
}
