//! The whole Settings tree as JSON, for the site's reference page: every
//! page under the root, each row with its catalog keys, system.cfg key,
//! default and choices (named in pt-BR and English).
//! `ARCHR_SETTINGS_TREE=<file> cargo test -p archr-ui --lib settings_tree -- --ignored`
use super::{remote, Id, Kind, Page, Settings, CATEGORIES};
use crate::i18n::I18n;
use serde_json::{json, Value};

/// The page each link row opens.
fn opens(id: Id) -> Option<Page> {
    Some(match id {
        Id::WifiLink => Page::Wifi,
        Id::BluetoothLink => Page::Bluetooth,
        Id::UsbAdaptersLink => Page::UsbAdapters,
        Id::ImageLink => Page::Image,
        Id::LauncherLink => Page::LauncherControls,
        Id::HotkeysLink => Page::Hotkeys,
        Id::PadTestLink => Page::PadTest,
        Id::RumbleLink => Page::Rumble,
        Id::LedsLink => Page::StickLeds,
        Id::ResumeLink => Page::Resume,
        Id::NetplayLink => Page::Netplay,
        Id::BiosLink => Page::Bios,
        Id::CompatLink => Page::Compat,
        Id::RaImportLink => Page::RaImport,
        Id::RaPreview => Page::RaImportList,
        Id::ScraperLink => Page::Scraper,
        Id::ScraperMedia => Page::ScraperMedia,
        Id::ThemeStore => Page::Store,
        Id::BootScreen => Page::Screens,
        Id::ThemeOptionsLink => Page::ThemeOptions,
        Id::ShortcutsLink => Page::Shortcuts,
        Id::ToastsLink => Page::Toasts,
        Id::IdleScreenLink => Page::IdleScreen,
        Id::MangohudLink => Page::Mangohud,
        Id::MangohudItems => Page::MangohudItems,
        Id::InGameLink => Page::InGame,
        Id::RomsLink => Page::Roms,
        Id::SaveSyncLink => Page::SaveSync,
        Id::SaveSyncTargetLink => Page::SaveSyncTarget,
        Id::DateTime => Page::DateTime,
        Id::InfoLink => Page::Info,
        Id::Update => Page::Updates,
        Id::ModulesLink => Page::Modules,
        Id::DiagLink => Page::Diagnostics,
        Id::ReportsLink => Page::ErrorReports,
        Id::RemoteLink => Page::RemoteSupport,
        Id::LauncherLog => Page::LauncherLog,
        _ => return None,
    })
}

fn rows(page: Page) -> &'static [super::Row] {
    match page {
        Page::RemoteSupport => remote::IDLE,
        page => page.rows(),
    }
}

fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Toggle => "toggle",
        Kind::Slider { .. } => "slider",
        Kind::Value => "value",
        Kind::Action => "action",
        Kind::Check => "check",
    }
}

fn page_json(page: Page, state: &Settings, pt: &I18n, en: &I18n) -> Value {
    let mut out = Vec::new();
    for row in rows(page) {
        let choices: Vec<Value> = row
            .id
            .choices()
            .iter()
            .map(|c| {
                json!({
                    "value": c,
                    "pt": state.choice_text(row.id, c, pt),
                    "en": state.choice_text(row.id, c, en),
                })
            })
            .collect();
        let default = row.id.default_value();
        out.push(json!({
            "id": format!("{:?}", row.id),
            "label": row.label,
            "subtitle": row.subtitle,
            "section": row.section,
            "kind": kind(row.kind),
            "key": row.id.key(),
            "default": default,
            "default_pt": if default.is_empty() { String::new() } else { state.choice_text(row.id, default, pt) },
            "default_en": if default.is_empty() { String::new() } else { state.choice_text(row.id, default, en) },
            "choices": choices,
            "opens": opens(row.id).map(|p| page_json(p, state, pt, en)),
            "opens_page": opens(row.id).map(|p| format!("{p:?}")),
            "opens_title": opens(row.id).map(|p| p.title()),
        }));
    }
    json!({ "page": format!("{page:?}"), "title": page.title(), "rows": out })
}

#[test]
#[ignore = "writes the tree for the site, ARCHR_SETTINGS_TREE required"]
fn settings_tree() {
    let Some(path) = std::env::var_os("ARCHR_SETTINGS_TREE") else {
        return;
    };
    let pt = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
    let en = I18n::load(std::path::Path::new("/nonexistent"), Some("en"), None);
    let state = Settings::default();
    let root: Vec<Value> = CATEGORIES
        .iter()
        .map(|(page, detail, _)| {
            let mut page_value = page_json(*page, &state, &pt, &en);
            page_value["detail"] = json!(detail);
            page_value
        })
        .collect();
    std::fs::write(path, serde_json::to_string_pretty(&root).unwrap()).unwrap();
}

/// Every row of every page is reached from the root, once: nothing of the
/// tree before 0.8.0 is left without a place.
#[test]
fn every_row_is_reached_from_the_root_once() {
    fn walk(page: Page, seen: &mut Vec<(Id, Page)>) {
        for row in rows(page) {
            seen.push((row.id, page));
            if let Some(next) = opens(row.id) {
                walk(next, seen);
            }
        }
    }
    let mut seen = Vec::new();
    for (page, ..) in CATEGORIES {
        walk(*page, &mut seen);
    }
    for id in [
        Id::Ssh,
        Id::Samba,
        Id::Http,
        Id::RootPassword,
        Id::UsbMode,
        Id::Adhoc,
        Id::Player,
        Id::Channel,
        Id::NetplayEnabled,
        Id::Gpu,
        Id::Governor,
        Id::Turbo,
        Id::Suspend,
        Id::Idle,
        Id::OpenAt,
        Id::ResumeBoot,
        Id::PreviewVideo,
        Id::ThemeMusic,
        Id::FactoryReset,
        Id::Backup,
        Id::SaveSync,
        Id::Compat,
        Id::RaRun,
        Id::ScraperStart,
        Id::Mangohud,
        Id::GameWifi,
        Id::RestartLauncher,
        Id::LauncherVersion,
        Id::DebugMode,
        Id::ErrorReports,
        Id::ShowEmpty,
        Id::HiddenSystems,
        Id::Toasts,
        Id::BatteryPercent,
        Id::KeyboardLayout,
        Id::Cheevos,
        Id::Rumble,
        Id::LedsMode,
        Id::Gamma,
        Id::UpdateBoot,
        Id::RomsMove,
    ] {
        let found: Vec<_> = seen.iter().filter(|(seen, _)| *seen == id).collect();
        assert!(!found.is_empty(), "{id:?} has no place");
    }
    // One place each, NetplayEnabled included (no duplicate on Network);
    // a theme's options show on Appearance and, when many, on their page.
    let mut ids: Vec<Id> = seen
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !matches!(id, Id::ThemeOption(_)))
        .collect();
    ids.sort();
    let mut twice: Vec<Id> = ids
        .windows(2)
        .filter(|w| w[0] == w[1])
        .map(|w| w[0])
        .collect();
    twice.dedup();
    assert!(twice.is_empty(), "in two places: {twice:?}");
}
