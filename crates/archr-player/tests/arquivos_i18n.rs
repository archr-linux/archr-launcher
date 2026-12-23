//! Arquivos in the six languages: every `arquivos.` key (and the launcher's
//! three module keys for it) in each catalog, translated (not left in
//! English), and every S40 screen drawn in each language with no text off
//! screen or cut. PNGs go to target/arch-player-captures/i18n/<lang>/ so the
//! owner can look.
use archr_player::app::{capture_all_in, Fixture, Job};
use archr_player::screens::REGISTERED;
use std::collections::BTreeSet;
use std::path::PathBuf;

const LANGUAGES: [&str; 6] = ["pt_BR", "en", "es", "de", "ru", "zh_CN"];

/// The launcher's keys for Arquivos (Módulos › system apps, Task 22).
const MODULE_KEYS: [&str; 3] = [
    "modules.system_arquivos",
    "modules.perm_files",
    "modules.system_missing",
];

/// Values that are right as the English text in a translation, so the
/// "still in English" check lets them through. Technical names and codes
/// (BIOS, SHA-256, Bash/INI/M3U, "Ports" as the launcher names the system
/// in every catalog, the app's name), patterns with no words, and words that
/// are the same in German or Spanish. Keyed by the key, with the languages.
const SAME_AS_ENGLISH: &[(&str, &[&str])] = &[
    ("arquivos.place_bios", &["es", "de", "ru", "zh_CN"]),
    ("arquivos.place_ports", &["es", "de", "ru", "zh_CN"]),
    ("arquivos.crumb_player", &["es", "de", "ru", "zh_CN"]),
    ("arquivos.props_sha", &["es", "de", "ru", "zh_CN"]),
    ("arquivos.hint_sha", &["es", "de", "ru", "zh_CN"]),
    ("arquivos.ed_lang_sh", &["es", "de", "ru", "zh_CN"]),
    ("arquivos.ed_lang_ini", &["es", "de", "ru", "zh_CN"]),
    ("arquivos.ed_lang_m3u", &["es", "de", "ru", "zh_CN"]),
    // "—" and "{kind} (.{ext})".
    ("arquivos.props_none", &["es", "de", "ru", "zh_CN"]),
    ("arquivos.kind_ext", &["es", "de", "ru", "zh_CN"]),
    // Spanish: "Script", "Audio", "{count} byte(s)".
    ("arquivos.new_sh", &["es"]),
    ("arquivos.kind_audio", &["es", "de"]),
    ("arquivos.props_bytes", &["es"]),
    // German: Videos, System, Text, Name, Video.
    ("arquivos.place_videos", &["de"]),
    ("arquivos.place_system", &["de"]),
    ("arquivos.new_txt", &["de"]),
    ("arquivos.sort_name", &["de"]),
    ("arquivos.kind_text", &["de"]),
    ("arquivos.kind_video", &["de"]),
    ("arquivos.ed_lang_plain", &["de"]),
];

fn locales() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../locales")
}

fn catalog(lang: &str) -> toml::Table {
    let path = locales().join(format!("{lang}.toml"));
    toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn arquivos_keys(table: &toml::Table) -> BTreeSet<String> {
    table
        .keys()
        .filter(|k| k.starts_with("arquivos."))
        .cloned()
        .collect()
}

#[test]
fn every_arquivos_key_in_six_locales() {
    let source = catalog("pt_BR");
    let english = catalog("en");
    let wanted = arquivos_keys(&source);
    assert!(
        wanted.len() > 200,
        "pt_BR has {} arquivos keys",
        wanted.len()
    );
    let mut bad = Vec::new();
    for lang in LANGUAGES {
        let table = catalog(lang);
        let have = arquivos_keys(&table);
        for k in wanted.difference(&have) {
            bad.push(format!("{lang}: missing {k}"));
        }
        for k in have.difference(&wanted) {
            bad.push(format!("{lang}: extra {k}"));
        }
        for k in MODULE_KEYS {
            if !table.contains_key(k) {
                bad.push(format!("{lang}: missing {k}"));
            }
        }
        if matches!(lang, "pt_BR" | "en") {
            continue;
        }
        for k in wanted.iter().map(String::as_str).chain(MODULE_KEYS) {
            let (Some(theirs), Some(en)) = (table.get(k), english.get(k)) else {
                continue;
            };
            let allowed = SAME_AS_ENGLISH
                .iter()
                .any(|(key, langs)| *key == k && langs.contains(&lang));
            if theirs == en && !allowed {
                bad.push(format!("{lang}: {k} still in English: {en}"));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} problems:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// Every `arquivos.` value of a catalog (plural forms one by one).
fn arquivos_texts(table: &toml::Table) -> Vec<String> {
    let mut out = Vec::new();
    for (key, value) in table {
        if !key.starts_with("arquivos.") {
            continue;
        }
        match value {
            toml::Value::String(s) => out.push(s.clone()),
            toml::Value::Table(t) => {
                out.extend(t.values().filter_map(|v| v.as_str()).map(str::to_owned))
            }
            _ => {}
        }
    }
    out
}

/// A label the screen cut to fit (`panes::fit` ends it with "…" before it
/// is drawn, so its box holds it whole): `text` is the start of a catalog
/// text (before its first placeholder) plus "…", and not a catalog text
/// itself ("Apagar…"). Gives the catalog text.
fn shortened<'a>(text: &str, texts: &'a [String]) -> Option<&'a str> {
    let stem = text.strip_suffix('…')?.trim_end();
    if stem.chars().count() < 2 || texts.iter().any(|t| t == text) {
        return None;
    }
    texts
        .iter()
        .find(|t| {
            let head = t.split('{').next().unwrap_or("").trim_end();
            head.len() > stem.len() && head.starts_with(stem)
        })
        .map(String::as_str)
}

fn check_sizes(sizes: &[(u32, u32)]) {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/arch-player-captures/i18n");
    let mut bad = Vec::new();
    for lang in LANGUAGES {
        let labels = arquivos_texts(&catalog(lang));
        let dir = root.join(lang);
        std::fs::create_dir_all(&dir).unwrap();
        let mut jobs = Vec::new();
        for id in REGISTERED.iter().filter(|id| id.arquivos()) {
            for &(w, h) in sizes {
                let out = dir.join(format!("{}-{w}x{h}.png", id.slug()));
                let _ = std::fs::remove_file(&out);
                jobs.push(Job {
                    id: *id,
                    w,
                    h,
                    out,
                    fixture: Fixture::Mockups,
                });
            }
        }
        assert!(!jobs.is_empty(), "no S40 screen registered");
        let captures = capture_all_in(&jobs, lang).unwrap();
        assert_eq!(captures.len(), jobs.len());
        for (job, boxes) in jobs.iter().zip(&captures) {
            let name = format!("{lang} {}-{}x{}", job.id.slug(), job.w, job.h);
            assert!(!boxes.is_empty(), "{name}: no text drawn");
            for b in boxes {
                let r = b.rect;
                if !(r.x() >= 0
                    && r.y() >= 0
                    && r.right() <= job.w as i32
                    && r.bottom() <= job.h as i32)
                {
                    bad.push(format!("{name}: off screen: {:?} {r:?}", b.text));
                }
                if b.width > r.width() {
                    bad.push(format!(
                        "{name}: cut ({} px in {} px): {:?}",
                        b.width,
                        r.width(),
                        b.text
                    ));
                }
                if let Some(whole) = shortened(&b.text, &labels) {
                    bad.push(format!("{name}: cut with …: {:?} (of {whole:?})", b.text));
                }
                if u32::from(b.size) > r.height() {
                    bad.push(format!(
                        "{name}: taller than its box ({} px in {} px): {:?}",
                        b.size,
                        r.height(),
                        b.text
                    ));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} texts off or cut:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// At 640x480 (the brief) and at 480x320 (the owner requires it for every
/// S40 screen). One test: SDL starts on one thread only.
#[test]
fn captures_fit_in_every_language() {
    check_sizes(&[(640, 480), (480, 320)]);
}
