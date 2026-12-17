//! The OSD's own copy of its texts: of the launcher's catalogs
//! (locales/*.toml) the keys its sources name, built in. The installed
//! catalog (/usr/share/archr-launcher/locales) comes from the launcher's
//! package and may be older than this binary (no `player.*` keys on a
//! console whose launcher predates the player): what it lacks is taken
//! from here, in the same language, never raw English.
use std::{fmt::Write as _, fs, path::Path};

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let locales = dir.join("../../locales");
    let src = dir.join("src");
    println!("cargo:rerun-if-changed={}", locales.display());
    println!("cargo:rerun-if-changed={}", src.display());
    let mut sources = String::new();
    let mut files: Vec<_> = fs::read_dir(&src)
        .expect("src")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    for f in files {
        sources.push_str(&fs::read_to_string(f).expect("source"));
    }
    let mut names: Vec<_> = fs::read_dir(&locales)
        .expect("locales")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    names.sort();
    let mut out = String::from("pub static CATALOGS: &[(&str, &[(&str, &str)])] = &[\n");
    for path in names {
        let language = path.file_stem().unwrap().to_string_lossy().into_owned();
        let table: toml::Table = toml::from_str(&fs::read_to_string(&path).expect("catalog"))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        writeln!(out, "    ({language:?}, &[").unwrap();
        for (key, value) in &table {
            let Some(value) = value.as_str() else {
                continue;
            };
            if sources.contains(&format!("\"{key}\"")) {
                writeln!(out, "        ({key:?}, {value:?}),").unwrap();
            }
        }
        out.push_str("    ]),\n");
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("catalogs.rs");
    fs::write(dest, out).expect("catalogs.rs");
}
