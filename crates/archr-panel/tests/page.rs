//! The page: nothing from outside, nothing inline, every text in every
//! language.
mod common;
use archr_ui::i18n::I18n;
use common::Console;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const HTML: &str = include_str!("../assets/index.html");
const JS: &str = include_str!("../assets/panel.js");
const CSS: &str = include_str!("../assets/panel.css");
const LANGUAGES: [&str; 6] = ["en", "pt_BR", "es", "de", "ru", "zh_CN"];

type Texts = BTreeMap<String, BTreeMap<String, String>>;

fn texts(language: &str) -> Texts {
    I18n::load(Path::new("/nonexistent"), Some(language), None).section("webpanel.")
}

/// What stands between `open` and `close`, everywhere in `s`.
fn between<'s>(s: &'s str, open: &str, close: char) -> Vec<&'s str> {
    let parts = s.split(open).skip(1);
    parts.filter_map(|p| p.split(close).next()).collect()
}

/// The keys the page asks for, and the starts of those it puts together.
fn used() -> (BTreeSet<String>, BTreeSet<String>) {
    let mut keys = BTreeSet::new();
    for a in ["data-t=\"", "data-tp=\"", "data-ta=\"", "data-tl=\""] {
        keys.extend(between(HTML, a, '"').into_iter().map(str::to_owned));
    }
    // A key is any quoted word with a dot after a known first part.
    let first: BTreeSet<String> = texts("en")
        .keys()
        .filter_map(|k| Some(k.split_once('.')?.0.to_owned()))
        .collect();
    let mut starts = BTreeSet::new();
    let quoted = JS.split('\'').skip(1).step_by(2);
    for q in quoted {
        let Some((a, rest)) = q.split_once('.') else {
            continue;
        };
        if !first.contains(a) || q.contains(' ') {
            continue;
        }
        if rest.is_empty() {
            starts.insert(q.to_owned());
        } else {
            keys.insert(q.to_owned());
        }
    }
    keys.extend(["cancel", "close", "offline"].map(str::to_owned));
    (keys, starts)
}

#[test]
fn every_text_of_the_page_is_in_every_language() {
    let (keys, starts) = used();
    assert!(keys.len() > 100, "{}", keys.len());
    let english = texts("en");
    for k in &keys {
        // 'files.' + what + '_ask' and the like leave no whole key.
        assert!(english.contains_key(k), "{k} is in no catalog");
    }
    let built = |k: &str| starts.iter().any(|s| k.starts_with(s.as_str()));
    for k in english.keys() {
        assert!(keys.contains(k) || built(k), "{k} is never shown");
    }
    for l in LANGUAGES {
        let source = std::fs::read_to_string(format!(
            "{}/../../locales/{l}.toml",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let t = texts(l);
        for (k, forms) in &english {
            assert!(source.contains(&format!("\"webpanel.{k}\" = ")), "{l}: {k}");
            let marks = |f: &BTreeMap<String, String>| -> BTreeSet<String> {
                let all = f.values().flat_map(|s| between(s, "{", '}'));
                all.map(str::to_owned).collect()
            };
            assert_eq!(marks(forms), marks(&t[k]), "{l}: {k}");
        }
    }
}

#[test]
fn every_word_of_a_file_action_has_its_text() {
    let english = texts("en");
    for word in [
        "session",
        "password",
        "paused",
        "busy",
        "name",
        "exists",
        "no_space",
        "too_big",
        "missing",
        "outside",
        "protected",
        "removed",
        "same",
        "into_itself",
        "io",
        "screen",
        "no_game",
        "no_state",
    ] {
        assert!(english.contains_key(&format!("error.{word}")), "{word}");
    }
}

#[test]
fn nothing_is_inline_and_nothing_comes_from_outside() {
    assert!(!HTML.contains("<style") && !HTML.contains("style=") && !HTML.contains("javascript:"));
    assert_eq!(HTML.matches("<script").count(), 1);
    assert!(HTML.contains("<script src=\"/panel.js\" defer></script>"));
    for word in HTML.split_whitespace() {
        assert!(!word.starts_with("on"), "{word}");
    }
    for unsafe_ in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
        "eval(",
        "new Function",
    ] {
        assert!(!JS.contains(unsafe_), "{unsafe_}");
    }
    for (name, s) in [("html", HTML), ("js", JS), ("css", CSS)] {
        assert!(!s.contains("http:") && !s.contains("https:"), "{name}");
        assert!(!s.contains("url(//") && !s.contains("src=\"//"), "{name}");
    }
}

#[test]
fn the_page_opens_without_a_session() {
    let c = Console::locked("x");
    for (path, kind, body) in [
        ("/", "text/html; charset=utf-8", HTML.as_bytes()),
        ("/panel.css", "text/css; charset=utf-8", CSS.as_bytes()),
        ("/panel.js", "text/javascript; charset=utf-8", JS.as_bytes()),
    ] {
        let a = c.get(path);
        assert_eq!(
            (a.code, a.header("Content-Type").unwrap().as_str()),
            (200, kind)
        );
        assert_eq!(a.body, body);
        assert!(a
            .header("Content-Security-Policy")
            .unwrap()
            .starts_with("default-src 'self'"));
    }
    for src in between(HTML, "src=\"", '"')
        .into_iter()
        .chain(between(CSS, "url(", ')'))
    {
        assert_eq!(c.get(src).code, 200, "{src}");
    }
    assert_eq!(c.get("/outra").code, 404);
}

#[test]
fn the_texts_follow_the_consoles_language_and_say_nothing_else() {
    let c = Console::locked("segredo");
    c.put("/etc/hostname", "archr\n");
    c.setting("system.language", "en");
    let v = c.get("/texts.json").json();
    assert_eq!(
        (v["lang"].as_str(), v["name"].as_str()),
        (Some("en"), Some("ArcherOS"))
    );
    assert_eq!(v["texts"]["nav.home"], "Home");
    assert_eq!(v["texts"]["files.items"]["one"], "{n} item");
    c.put("/proc/device-tree/model", "R36S Clone\0");
    c.setting("system.language", "pt_BR");
    let v = c.get("/texts.json").json();
    assert_eq!(
        (v["lang"].as_str(), v["name"].as_str()),
        (Some("pt_BR"), Some("R36S Clone"))
    );
    assert_eq!(v["texts"]["nav.home"], "Início");
    c.setting("system.hostname", "sala");
    let a = c.get("/texts.json");
    assert_eq!(a.json()["name"], "sala");
    assert_eq!(a.json().as_object().unwrap().len(), 3);
    assert!(!String::from_utf8_lossy(&a.body).contains("segredo"));
}
