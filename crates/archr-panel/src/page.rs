//! The page itself: its files, inside this program, and its texts in the
//! console's language. Neither asks for a session: the sign in needs them.
use crate::app::App;
use crate::http::{Content, Response};
use archr_ui::i18n::I18n;
use serde_json::{json, Map, Value};

const LOCALES: &str = "/usr/share/archr-launcher/locales";
/// The name every console has until its owner gives it another.
const SHIPPED: &str = "archr";

pub fn asset(path: &str) -> Response {
    let (kind, bytes): (&'static str, &'static [u8]) = match path {
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../assets/index.html"),
        ),
        "/panel.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../assets/panel.css"),
        ),
        "/panel.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/panel.js"),
        ),
        "/icon.svg" => ("image/svg+xml", include_bytes!("../assets/icon.svg")),
        "/r36s.svg" => ("image/svg+xml", include_bytes!("../assets/r36s.svg")),
        "/onest-latin.woff2" => ("font/woff2", include_bytes!("../assets/onest-latin.woff2")),
        "/onest-cyrillic.woff2" => (
            "font/woff2",
            include_bytes!("../assets/onest-cyrillic.woff2"),
        ),
        _ => return Response::error(404, "not_found"),
    };
    let page = Response::new(200, kind, Content::Fixed(bytes));
    // An update changes the page at once; the drawings and the letters stay.
    if kind.starts_with("text/") {
        page
    } else {
        page.with("Cache-Control", "max-age=86400")
    }
}

/// `GET /texts.json`: the language, the console's name, the page's texts.
pub fn texts(app: &App) -> Response {
    // As the launcher does: the setting, else the system's own.
    let language = app.setting("system.language");
    let system = std::env::var("LANG").ok();
    let catalog = I18n::load(&app.at(LOCALES), language.as_deref(), system.as_deref());
    let texts: Map<String, Value> = catalog
        .section("webpanel.")
        .into_iter()
        .map(|(key, mut forms)| {
            let value = match forms.len() {
                1 => forms.remove("other").map_or(Value::Null, Value::String),
                _ => json!(forms),
            };
            (key, value)
        })
        .collect();
    Response::json(&json!({ "lang": catalog.language(), "name": name(app), "texts": texts }))
}

/// The owner's name for the console, or its model's.
fn name(app: &App) -> String {
    let host = std::fs::read_to_string(app.at("/etc/hostname")).unwrap_or_default();
    let given = [app.setting("system.hostname"), Some(host.trim().to_owned())];
    let own = |n: &String| !n.is_empty() && !n.eq_ignore_ascii_case(SHIPPED);
    let model = || {
        let model = std::fs::read(app.at("/proc/device-tree/model")).ok()?;
        let model = String::from_utf8_lossy(&model);
        let model = model.trim_matches(|c: char| c == '\0' || c.is_whitespace());
        (!model.is_empty()).then(|| model.to_owned())
    };
    given
        .into_iter()
        .flatten()
        .find(own)
        .or_else(model)
        .unwrap_or_else(|| "ArcherOS".into())
}
