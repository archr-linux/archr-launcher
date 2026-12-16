//! Converts an EmulationStation theme (Batocera/ArkOS XML, with the ES-DE
//! wrappers when present) into an archr-launcher theme folder: a
//! `theme.toml` of free screens (docs/temas.md, Telas livres), the
//! pictures and fonts it uses, the original's license files and a report,
//! `CONVERSAO.md`. Runs on a PC; the launcher never reads XML.
//!
//! The theme is read once per screen shape (the Ratio subset, when it has
//! one) and once per choice of each other subset. What changes between the
//! reads becomes variables: `[aspect.<shape>.vars]` for the shapes,
//! `[options.<id>]` choices for the subsets.
pub mod build;
pub mod es;
pub mod map;
pub mod store;
mod vector;
pub mod xml;

use build::{Built, SHAPES};
use map::{Model, OutEl, Shape};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::{Path, PathBuf},
};
use toml::{Table, Value};

#[derive(Clone, Debug)]
pub struct Options {
    /// The language of the theme's own texts: `en`, `pt`, `es`...
    pub lang: String,
    /// The converted theme's name; the source folder's when None.
    pub name: Option<String>,
    /// The store's metadata, over what the converter writes: authors,
    /// the description in English and Portuguese, the short license.
    pub author: Option<String>,
    pub description: Option<(String, String)>,
    pub license: Option<String>,
    /// Made for the theme store (`--store`): only the files the theme
    /// names, pictures no larger than a 1024x768 screen draws them, clips
    /// re-encoded small or, past the budget, left to their stills.
    pub store: bool,
    /// The systems the console runs (`--systems <es_systems.cfg>`): with
    /// `store`, pictures of other systems are left out.
    pub systems: Option<store::Systems>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            lang: "en".into(),
            name: None,
            author: None,
            description: None,
            license: None,
            store: false,
            systems: None,
        }
    }
}

/// What a conversion made.
#[derive(Debug, Default)]
pub struct Conversion {
    pub views: Vec<String>,
    pub options: Vec<String>,
    pub files: usize,
    pub bytes: u64,
    /// The launcher's warnings reading the result: none, when all went well.
    pub warnings: Vec<String>,
    pub notes: BTreeSet<String>,
}

/// The sizes the result is checked at.
pub const SIZES: [(u32, u32); 4] = [(640, 480), (720, 720), (1024, 768), (854, 480)];

pub fn convert(src: &Path, out: &Path, opts: &Options) -> Result<Conversion, String> {
    let probe = es::load(src, &opts.lang, &BTreeMap::new())?;
    let subsets = probe.subsets.clone();
    let logos = map::logo_dir(&probe);
    let ratio = subsets
        .iter()
        .find(|s| s.is_ratio() || s.name == "aspectRatio")
        .cloned();
    let variants: Vec<Option<String>> = match subsets.iter().find(|s| s.name == "variant") {
        Some(v) => v.choices.iter().map(|c| Some(c.name.clone())).collect(),
        None => vec![None],
    };
    let optional: Vec<es::Subset> = subsets
        .iter()
        .filter(|s| {
            Some(&s.name) != ratio.as_ref().map(|r| &r.name)
                && s.name != "variant"
                && s.choices.len() >= 2
        })
        .cloned()
        .collect();
    let mut choices: Vec<Option<(String, String)>> = vec![None];
    for s in &optional {
        for c in s.choices.iter().skip(1) {
            choices.push(Some((s.name.clone(), c.name.clone())));
        }
    }
    let mut at = Vec::new();
    for choice in &choices {
        for (_, shape_ratio) in SHAPES {
            let mut model = Model::default();
            let mut vars = BTreeMap::new();
            for variant in &variants {
                let mut picked = BTreeMap::new();
                if let Some(r) = &ratio {
                    if let Some(c) = r.nearest(shape_ratio) {
                        picked.insert(r.name.clone(), c.to_owned());
                    }
                }
                if let Some(v) = variant {
                    picked.insert("variant".into(), v.clone());
                }
                if let Some((s, c)) = choice {
                    picked.insert(s.clone(), c.clone());
                }
                let es = es::load(src, &opts.lang, &picked)?;
                if vars.is_empty() {
                    vars.clone_from(&es.vars);
                }
                let mut m = map::model(&es, src, Shape { ratio: shape_ratio }, logos.as_deref());
                if let Some(v) = variant {
                    for view in &mut m.views {
                        view.id = format!("{}-{}", map::id_of(v), view.id);
                        // The variant's label in the theme's capabilities.
                        if let Some(label) = variant_label(&subsets, v) {
                            view.name = label;
                        }
                    }
                }
                model.views.extend(m.views);
                if model.top.is_empty() {
                    model.top = m.top;
                }
                model.notes.extend(m.notes);
                model.notes.extend(es.notes);
                model.mapped.extend(m.mapped);
                model.files.extend(m.files);
                model.stills.extend(m.stills);
                model.music_files.extend(m.music_files);
                model.esde_assets |= m.esde_assets;
            }
            at.push(build::Read { model, vars });
        }
    }
    let reads = build::Reads { choices, at };
    // Names in English and Portuguese, when the theme has both.
    let names = |lang: &str| es::load(src, lang, &BTreeMap::new()).ok();
    let (en, pt) = (names("en"), names("pt"));

    let mut notes: BTreeSet<String> = BTreeSet::new();
    let mut files = BTreeSet::new();
    let mut mapped = BTreeSet::new();
    let mut stills = BTreeSet::new();
    let mut music = BTreeSet::new();
    let esde_assets = reads.at.iter().any(|r| r.model.esde_assets);
    for r in &reads.at {
        music.extend(r.model.music_files.iter().cloned());
        stills.extend(r.model.stills.iter().cloned());
        notes.extend(r.model.notes.iter().cloned());
        files.extend(r.model.files.iter().cloned());
        mapped.extend(r.model.mapped.iter().cloned());
    }
    let mut built = build::build(&reads, &optional, en.as_ref(), pt.as_ref(), &mut notes);
    // Two options that set the same values: their choices read together.
    {
        let classic = SHAPES[0].1;
        let read = |picks: &[(String, String)]| -> Option<Model> {
            let mut model = Model::default();
            for variant in &variants {
                let mut picked = BTreeMap::new();
                if let Some(r) = &ratio {
                    if let Some(n) = r.nearest(classic) {
                        picked.insert(r.name.clone(), n.to_owned());
                    }
                }
                if let Some(v) = variant {
                    picked.insert("variant".into(), v.clone());
                }
                for (subset, choice) in picks {
                    picked.insert(subset.clone(), choice.clone());
                }
                let es = es::load(src, &opts.lang, &picked).ok()?;
                let mut m = map::model(&es, src, Shape { ratio: classic }, logos.as_deref());
                if let Some(v) = variant {
                    for view in &mut m.views {
                        view.id = format!("{}-{}", map::id_of(v), view.id);
                    }
                }
                model.views.extend(m.views);
            }
            Some(model)
        };
        build::combos(&mut built, read, &mut notes);
    }
    // ES-DE files read per system: the classic read with the defaults
    // again for each system, what differs carried as system variables.
    let per_system = systems_of(src, &probe.per_system);
    if !per_system.is_empty() && (probe.esde || !probe.per_system.is_empty()) {
        let classic = SHAPES[0].1;
        // Each system read on the classic screen, on choice `choice`.
        let read_systems = |choice: usize,
                            files: &mut BTreeSet<_>|
         -> Result<
            (
                Vec<(String, Model)>,
                Vec<(String, BTreeMap<String, String>)>,
            ),
            String,
        > {
            let mut models = Vec::new();
            let mut system_es_vars = Vec::new();
            for system in &per_system {
                let system = system.clone();
                let mut model = Model::default();
                let mut es_vars = None;
                for variant in &variants {
                    let mut picked = BTreeMap::new();
                    if let Some(r) = &ratio {
                        if let Some(c) = r.nearest(classic) {
                            picked.insert(r.name.clone(), c.to_owned());
                        }
                    }
                    if let Some(v) = variant {
                        picked.insert("variant".into(), v.clone());
                    }
                    if let Some(Some((subset, c))) = reads.choices.get(choice) {
                        picked.insert(subset.clone(), c.clone());
                    }
                    let es = es::load_for(src, &opts.lang, &picked, Some(&system))?;
                    if es_vars.is_none() {
                        es_vars = Some(es.vars.clone());
                    }
                    let mut m = map::model(&es, src, Shape { ratio: classic }, logos.as_deref());
                    if let Some(v) = variant {
                        for view in &mut m.views {
                            view.id = format!("{}-{}", map::id_of(v), view.id);
                            // The variant's label in the theme's capabilities.
                            if let Some(label) = variant_label(&subsets, v) {
                                view.name = label;
                            }
                        }
                    }
                    model.views.extend(m.views);
                    files.extend(m.files);
                }
                system_es_vars.push((system.clone(), es_vars.unwrap_or_default()));
                models.push((system, model));
            }
            Ok((models, system_es_vars))
        };
        let (models, system_es_vars) = read_systems(0, &mut files)?;
        let wants = build::per_system(&mut built, reads.base(), &models, &mut notes);
        // A choice that shows what the defaults hide (Atelier's room light
        // in its atmosphere schemes, in each system's color): the systems
        // read on it too, what they change there carried as well.
        if let Some(c) = shown_by_choice(&reads) {
            let (on_choice, _) = read_systems(c, &mut files)?;
            build::per_system(&mut built, &reads.get(0, c).model, &on_choice, &mut notes);
        }
        build::per_system_text(&mut built, &reads.at[0].vars, &system_es_vars);
        // A games screen's list or carousel a system draws its own way:
        // that system read again on each choice and shape that moves it.
        let mut family_files = BTreeSet::new();
        let read = |system: &str, c: usize, s: usize| -> Option<Model> {
            let shape_ratio = SHAPES[s].1;
            let mut model = Model::default();
            for variant in &variants {
                let mut picked = BTreeMap::new();
                if let Some(r) = &ratio {
                    if let Some(n) = r.nearest(shape_ratio) {
                        picked.insert(r.name.clone(), n.to_owned());
                    }
                }
                if let Some(v) = variant {
                    picked.insert("variant".into(), v.clone());
                }
                if let Some(Some((subset, choice))) = reads.choices.get(c) {
                    picked.insert(subset.clone(), choice.clone());
                }
                let es = es::load_for(src, &opts.lang, &picked, Some(system)).ok()?;
                let mut m = map::model(&es, src, Shape { ratio: shape_ratio }, logos.as_deref());
                if let Some(v) = variant {
                    for view in &mut m.views {
                        view.id = format!("{}-{}", map::id_of(v), view.id);
                    }
                }
                model.views.extend(m.views);
                family_files.extend(m.files);
            }
            Some(model)
        };
        build::family_vars(&mut built, &reads, &wants, read, &mut notes);
        files.extend(family_files);
    }

    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let (count, bytes) = copy_files(src, out, &files, &mut notes)?;
    write_stills(src, out, &stills, &mut notes);
    write_music(out, &music, &mut notes);
    if esde_assets {
        write_esde_assets(out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    let license = license_of(src);
    let name = opts.name.clone().unwrap_or_else(|| {
        src.file_name()
            .map_or("ES theme".into(), |n| n.to_string_lossy().into_owned())
    });
    let license = opts.license.clone().unwrap_or(license);
    let written = write_toml(&built, &name, src, &license, opts);
    for (file, text) in &written {
        let path = out.join(&file);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        if text.len() as u64 > 256 * 1024 {
            notes.insert(format!(
                "{file} passa de 256 KiB: o launcher não o lê; divida a visualização à mão"
            ));
        }
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let (count, bytes) = if opts.store {
        store::prepare(out, &written, opts.systems.as_ref(), &mut notes)?
    } else {
        (count, bytes)
    };
    let warnings = check(out);
    let conversion = Conversion {
        views: built.views.iter().map(|v| v.id.clone()).collect(),
        options: built.options.iter().map(|o| o.id.clone()).collect(),
        files: count,
        bytes,
        warnings,
        notes,
    };
    let report = report(
        src,
        &name,
        &license,
        &conversion,
        &built,
        &mapped,
        &optional,
    );
    std::fs::write(out.join("CONVERSAO.md"), report).map_err(|e| e.to_string())?;
    Ok(conversion)
}

/// A variant's label (capabilities.xml), when it has one of its own.
fn variant_label(subsets: &[es::Subset], name: &str) -> Option<String> {
    subsets
        .iter()
        .find(|s| s.name == "variant")?
        .choices
        .iter()
        .find(|c| c.name == name)
        .map(|c| c.display.clone())
        .filter(|d| !d.is_empty() && d != name)
}

/// The systems an ES-DE theme has files for: the names in the folders of
/// its per-system includes (`_default` and the like left out).
fn systems_of(src: &Path, patterns: &[String]) -> Vec<String> {
    let mut found = BTreeSet::new();
    // A system's own folder with its theme.xml (ES-DE's per-system files).
    for e in std::fs::read_dir(src).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with(['_', '.']) && e.path().join("theme.xml").is_file() {
            found.insert(name);
        }
    }
    for pattern in patterns {
        let (dir, name) = pattern.rsplit_once('/').unwrap_or(("", pattern));
        let Some((prefix, suffix)) = name.split_once("${system.theme}") else {
            continue;
        };
        let Some(Ok(entries)) = es::contained(src, dir).map(std::fs::read_dir) else {
            continue;
        };
        for e in entries.flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            let Some(system) = file
                .strip_prefix(prefix)
                .and_then(|f| f.strip_suffix(suffix))
            else {
                continue;
            };
            if !system.is_empty()
                && !system.starts_with('_')
                && system
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_+.".contains(c))
            {
                found.insert(system.to_owned());
            }
        }
    }
    found.into_iter().collect()
}

/// The oldest launcher that draws what the theme uses: 0.5.0 for free
/// screens; 0.6.0 when it has system variables, shows an element only on
/// collections or only on systems (`when.collection`) or hides one with
/// opacity 0 (a choice, shape or system that leaves it out).
fn min_launcher(b: &Built) -> &'static str {
    let collection = b.views.iter().any(|v| {
        v.systems
            .iter()
            .chain(&v.games)
            .any(|e| e.t.get("when").and_then(|w| w.get("collection")).is_some())
    });
    // An element at opacity 0 in some choice, shape or system: before
    // 0.6.0 a text drew whole there.
    let zero = |v: &Value| v.as_float() == Some(0.) || v.as_integer() == Some(0);
    let values_of = |name: &str| -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        let lists = b.aspect_vars.values().chain(b.system_vars.values()).chain(
            b.options
                .iter()
                .flat_map(|o| o.choices.iter().map(|c| &c.2)),
        );
        for list in std::iter::once(&b.vars).chain(lists) {
            out.extend(
                list.iter()
                    .filter(|(n, _)| n == name)
                    .map(|(_, v)| v.clone()),
            );
        }
        out
    };
    let hidden = b.views.iter().any(|v| {
        v.systems
            .iter()
            .chain(&v.games)
            .any(|e| match e.t.get("opacity") {
                Some(Value::String(var)) => var
                    .strip_prefix('$')
                    .is_some_and(|n| values_of(n).iter().any(zero)),
                Some(v) => zero(v),
                None => false,
            })
    });
    let count = b.views.iter().any(|v| {
        v.systems.iter().chain(&v.games).any(|e| {
            e.t.values()
                .any(|x| x.to_string().contains("${game.players.count}"))
        })
    });
    // A tinted picture with rounded corners kept its own colors before.
    let rounded_tint = b.views.iter().any(|v| {
        v.systems.iter().chain(&v.games).any(|e| {
            e.t.get("kind").and_then(Value::as_str) == Some("image")
                && e.t.contains_key("tint")
                && e.t.get("radius").is_some_and(|r| r.as_float() != Some(0.))
        })
    });
    // ES-DE's selector block (`selected.fill`) and a grid item's own size:
    // an older launcher draws no selection and stretches the pictures.
    let selector = b.views.iter().any(|v| {
        v.systems.iter().chain(&v.games).any(|e| {
            e.t.get("selected").and_then(|s| s.get("fill")).is_some()
                || e.t.get("item").and_then(|i| i.get("tint")).is_some()
                || e.t.values().any(|x| {
                    let x = x.to_string();
                    x.contains("${game.rating.short}")
                        || x.contains("${game.date")
                        || x.contains("${game.playcount}")
                        || x.contains("${game.playtime}")
                        || x.contains("${system.games.full}")
                        || (x.contains("${") && x.contains('|'))
                        || x.contains("${game.last_played.never}")
                })
                || (e.t.get("kind").and_then(Value::as_str) == Some("grid")
                    && e.t.get("item").and_then(|i| i.get("w")).is_some())
        })
    });
    // ES-DE themes draw their help, clock, status, sounds and music with
    // the 0.6.2 keys, and their containers, narrow selectors, glows under
    // the picture and empty ratings with 0.7.1's.
    if selector || b.top.contains_key("collections") {
        return "0.7.1";
    }
    if rounded_tint {
        return "0.6.1";
    }
    if !b.system_vars.is_empty() || collection || hidden || count {
        "0.6.0"
    } else {
        "0.5.0"
    }
}

// ---------------------------------------------------------------- TOML

fn key(k: &str) -> String {
    if !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        k.to_owned()
    } else {
        Value::String(k.to_owned()).to_string()
    }
}
fn inline(v: &Value) -> String {
    match v {
        Value::Table(t) => {
            let items: Vec<String> = t
                .iter()
                .map(|(k, v)| format!("{} = {}", key(k), inline(v)))
                .collect();
            format!("{{ {} }}", items.join(", "))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(inline).collect::<Vec<_>>().join(", ")),
        Value::Float(f) if f.fract() == 0. && f.abs() < 1e15 => format!("{f:.1}"),
        other => other.to_string(),
    }
}
fn names(en: &str, pt: &str) -> String {
    if en == pt {
        format!("{{ en = {} }}", inline(&Value::String(en.into())))
    } else {
        format!(
            "{{ en = {}, pt_BR = {} }}",
            inline(&Value::String(en.into())),
            inline(&Value::String(pt.into()))
        )
    }
}
const ORDER: &[&str] = &[
    "kind", "base", "text", "src", "fallback", "of", "axis", "columns", "rows", "visible", "rect",
    "anchor",
];
fn element(out: &mut String, at: &str, e: &OutEl) {
    let _ = writeln!(out, "\n[[{at}.el]]");
    let _ = writeln!(out, "id = {}", inline(&Value::String(e.id.clone())));
    for k in ORDER {
        if let Some(v) = e.t.get(*k) {
            let _ = writeln!(out, "{} = {}", key(k), inline(v));
        }
    }
    for (k, v) in &e.t {
        if !ORDER.contains(&k.as_str()) {
            let _ = writeln!(out, "{} = {}", key(k), inline(v));
        }
    }
}

/// The theme's files: `theme.toml` with the top keys and the includes,
/// then `parts/*.toml` (each file of a theme is read up to 64 KiB).
fn write_toml(
    b: &Built,
    name: &str,
    src: &Path,
    license: &str,
    opts: &Options,
) -> Vec<(String, String)> {
    let folder = src
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut vars = String::new();
    if !b.vars.is_empty() {
        let _ = writeln!(
            vars,
            "# Variáveis: o que muda com o formato da tela e com as opções.\n[vars]"
        );
        for (k, v) in &b.vars {
            let _ = writeln!(vars, "{} = {}", key(k), inline(v));
        }
    }
    for (shape, list) in &b.aspect_vars {
        let _ = writeln!(vars, "\n[aspect.{shape}.vars]");
        for (k, v) in list {
            let _ = writeln!(vars, "{} = {}", key(k), inline(v));
        }
    }
    if !vars.is_empty() {
        parts.push(("parts/vars.toml".into(), vars));
    }
    // System variables, in files under the launcher's 64 KiB each.
    let mut chunk = String::new();
    let mut n = 1;
    for (system, list) in &launcher_system_vars(b, opts.systems.as_ref()) {
        let mut table = format!("\n[system.{}.vars]\n", key(system));
        for (k, v) in list {
            let _ = writeln!(table, "{} = {}", key(k), inline(v));
        }
        if !chunk.is_empty() && chunk.len() + table.len() > 60 * 1024 {
            parts.push((
                format!("parts/systems-{n}.toml"),
                std::mem::take(&mut chunk),
            ));
            n += 1;
        }
        if chunk.is_empty() {
            chunk.push_str("# O que cada sistema mostra do seu jeito (os arquivos por sistema do tema original).\n");
        }
        chunk.push_str(&table);
    }
    if !chunk.is_empty() {
        parts.push((format!("parts/systems-{n}.toml"), chunk));
    }
    let mut options = String::new();
    for o in &b.options {
        let _ = writeln!(options, "[options.{}]", key(&o.id));
        let _ = writeln!(options, "# o subset \"{}\" do tema original", o.subset);
        let _ = writeln!(options, "name = {}", names(&o.name.0, &o.name.1));
        let _ = writeln!(
            options,
            "default = {}",
            inline(&Value::String(o.choices[0].0.clone()))
        );
        // The original's order in the menu (the launcher sorts by id).
        let order: Vec<Value> = o
            .choices
            .iter()
            .map(|(id, ..)| Value::String(id.clone()))
            .collect();
        let _ = writeln!(options, "order = {}", inline(&Value::Array(order)));
        for (id, (en, pt), set) in &o.choices {
            let mut line = format!("choices.{} = {{ name = {}", key(id), names(en, pt));
            if !set.is_empty() {
                let items: Vec<String> = set
                    .iter()
                    .map(|(k, v)| format!("{} = {}", key(k), inline(v)))
                    .collect();
                let _ = write!(line, ", vars = {{ {} }}", items.join(", "));
            }
            // With another option's choice: both read together.
            if let Some(pairs) = b.with.get(&(o.id.clone(), id.clone())) {
                let mut by: BTreeMap<&str, Vec<String>> = BTreeMap::new();
                for (other, pick, vars) in pairs {
                    let items: Vec<String> = vars
                        .iter()
                        .map(|(k, v)| format!("{} = {}", key(k), inline(v)))
                        .collect();
                    by.entry(other.as_str()).or_default().push(format!(
                        "{} = {{ {} }}",
                        key(pick),
                        items.join(", ")
                    ));
                }
                let parts: Vec<String> = by
                    .iter()
                    .map(|(other, picks)| format!("{} = {{ {} }}", key(other), picks.join(", ")))
                    .collect();
                let _ = write!(line, ", with = {{ {} }}", parts.join(", "));
            }
            line.push_str(" }");
            let _ = writeln!(options, "{line}\n");
        }
    }
    if !options.is_empty() {
        parts.push(("parts/options.toml".into(), options));
    }
    let overrides = media_overrides(src);
    for v in &b.views {
        let mut out = String::new();
        let _ = writeln!(out, "[view.{}]", key(&v.id));
        let _ = writeln!(out, "name = {}", names(&v.name.0, &v.name.1));
        // ES-DE's `noMedia` override: a system without these pictures is
        // drawn as another variant.
        if let Some((media, to)) = overrides
            .iter()
            .find_map(|(variant, rule)| {
                v.id.strip_prefix(&format!("{}-", map::id_of(variant)))
                    .map(|rest| (rule, rest))
            })
            .and_then(|((media, to), rest)| {
                let target = format!("{}-{rest}", map::id_of(to));
                b.views
                    .iter()
                    .any(|w| w.id == target)
                    .then(|| (media.clone(), target))
            })
        {
            let list: Vec<Value> = media.into_iter().map(Value::String).collect();
            let _ = writeln!(
                out,
                "no_media = {{ media = {}, view = {} }}",
                inline(&Value::Array(list)),
                inline(&Value::String(to))
            );
        }
        for e in &v.systems {
            element(&mut out, &format!("view.{}.systems", key(&v.id)), e);
        }
        for e in &v.games {
            element(&mut out, &format!("view.{}.games", key(&v.id)), e);
        }
        if !v.games.is_empty() {
            // An ES-DE theme: its games screen with the game in focus,
            // and its buttons in the list's colors and font.
            if b.top.get("collections").is_some() {
                esde_details(&mut out, v, &b.vars, theme_bar(&b.views));
            } else {
                details(&mut out, v, &b.vars);
            }
        }
        parts.push((format!("parts/view-{}.toml", v.id), out));
    }
    let mut top = String::new();
    let _ = writeln!(
        top,
        "# Convertido do tema do EmulationStation \"{folder}\" pelo archr-es2theme."
    );
    let _ = writeln!(
        top,
        "# Veja CONVERSAO.md: o que virou o quê e o que ficou de fora."
    );
    let includes: Vec<Value> = parts
        .iter()
        .map(|(p, _)| Value::String(p.clone()))
        .collect();
    if !includes.is_empty() {
        let _ = writeln!(top, "include = {}", inline(&Value::Array(includes)));
    }
    let _ = writeln!(top, "name = {}", inline(&Value::String(name.into())));
    // The view the theme opens with: EmulationStation's gamelist default,
    // "detailed", when the theme has it; else the first one converted.
    let opens = b
        .views
        .iter()
        .find(|v| v.id == "detailed")
        .or_else(|| b.views.first());
    if let Some(v) = opens {
        let _ = writeln!(
            top,
            "default_view = {}",
            inline(&Value::String(v.id.clone()))
        );
    }
    // ES-DE draws its letters at the font's own widths (FreeType's light
    // hinting): the launcher's snapped ones run wider at small sizes.
    if b.top.contains_key("collections") {
        let _ = writeln!(top, "font_hinting = \"light\"");
    }
    let (en, pt) = opts.description.clone().unwrap_or_else(|| {
        (
            format!("Converted from the EmulationStation theme \"{folder}\"."),
            format!("Convertido do tema \"{folder}\" do EmulationStation."),
        )
    });
    let _ = writeln!(top, "description = {}", names(&en, &pt));
    let author = opts
        .author
        .clone()
        .unwrap_or_else(|| format!("{folder} (original); converted by archr-es2theme"));
    let _ = writeln!(top, "author = {}", inline(&Value::String(author)));
    let _ = writeln!(top, "version = \"1.0.0\"");
    // The launcher it was converted for: the features it uses (frame tint,
    // default_view...) draw broken on an older one, which refuses it then.
    let _ = writeln!(top, "min_launcher = \"{}\"", min_launcher(b));
    let _ = writeln!(top, "license = {}", inline(&Value::String(license.into())));
    for (k, v) in &b.top {
        let _ = writeln!(top, "{} = {}", key(k), inline(v));
    }
    parts.insert(0, ("theme.toml".into(), top));
    parts
}

/// The details screen: the games screen, with the game's cover, facts and
/// buttons where its list was, and the description scrolling. It is drawn
/// in the theme's own style: the card in its tone (light on a theme with
/// dark text), the facts in its text's face and colors; and when the games
/// screen already shows the facts, only the cover and the buttons.
fn details(out: &mut String, v: &build::BuiltView, vars: &[(String, Value)]) {
    let at = format!("view.{}.details", key(&v.id));
    let _ = writeln!(
        out,
        "\n# Detalhes: a tela de jogos com a capa, a ficha e os botões no lugar da lista."
    );
    let _ = writeln!(out, "[{at}]");
    let _ = writeln!(out, "base = \"games\"");
    // The list goes, and its position ("7 / 24"), which would sit by the
    // details' longer button hints.
    let mut gone: Vec<Value> = v
        .collection
        .iter()
        .map(|c| Value::String(c.clone()))
        .collect();
    gone.extend(
        v.games
            .iter()
            .filter(|e| {
                e.t.get("text")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.contains("${list.index}"))
            })
            .map(|e| Value::String(e.id.clone())),
    );
    if !gone.is_empty() {
        let _ = writeln!(out, "remove = {}", inline(&Value::Array(gone)));
    }
    for d in &v.description {
        let _ = writeln!(
            out,
            "\n[[{at}.el]]\nid = {}\nlong_text = \"scroll\"",
            inline(&Value::String(d.clone()))
        );
    }
    let Some(r) = &v.collection_rect else { return };
    // The value a field has with the defaults: its own, or its variable's.
    let value = |v: &Value| -> Value {
        match v.as_str().and_then(|s| s.strip_prefix('$')) {
            Some(name) => vars
                .iter()
                .find(|(n, _)| n == name)
                .map_or(v.clone(), |(_, v)| v.clone()),
            None => v.clone(),
        }
    };
    let texts: Vec<&map::OutEl> = v
        .games
        .iter()
        .filter(|e| {
            e.t.get("kind").and_then(Value::as_str) == Some("text")
                && e.t.get("opacity").map(&value).and_then(|o| o.as_float()) != Some(0.)
        })
        .collect();
    let says = |data: &str| {
        texts.iter().any(|e| {
            e.t.get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| t.contains(data))
        })
    };
    // The theme's reading text: the description's, else the game's name's.
    let body = texts
        .iter()
        .find(|e| e.t.get("text").and_then(Value::as_str) == Some("${game.description}"))
        .or_else(|| {
            texts
                .iter()
                .find(|e| e.t.get("text").and_then(Value::as_str) == Some("${game.name}"))
        });
    let ink = body.and_then(|e| e.t.get("color")).cloned();
    let face = body.and_then(|e| e.t.get("font")).cloned();
    let light = ink
        .as_ref()
        .map(&value)
        .and_then(|c| c.as_str().and_then(map::color).map(|(c, _)| c))
        .and_then(|c| {
            let n = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).ok().map(f32::from);
            Some(0.299 * n(1)? + 0.587 * n(3)? + 0.114 * n(5)?)
        })
        .is_some_and(|l| l < 110.);
    let facts = [
        "${game.genre}",
        "${game.players}",
        "${game.developer}",
        "${game.publisher}",
        "${game.year}",
    ]
    .iter()
    .filter(|d| says(d))
    .count();
    let shown = facts >= 3;
    let get = |k: &str, d: f64| r.get(k).and_then(Value::as_float).unwrap_or(d);
    let (x, y, w, h) = (get("x", 0.), get("y", 0.15), get("w", 0.45), get("h", 0.75));
    // Inside the screen, clear of its edges and of the hints at the
    // bottom: a list that runs to the edge would cut the card there.
    let (x0, y0) = (x.max(0.02), y.max(0.04));
    let (x1, y1) = ((x + w).min(0.98), (y + h).min(0.9));
    let (x, y, w, h) = (x0, y0, (x1 - x0).max(0.2), (y1 - y0).max(0.3));
    let pad = (w * 0.06).min(0.03);
    let (x, w) = (x + pad, (w - 2. * pad).max(0.05));
    let box_of = |y0: f64, h0: f64| {
        let mut t = Table::new();
        t.insert("x".into(), Value::Float(map::r5(x as f32)));
        t.insert("y".into(), Value::Float(map::r5(y0 as f32)));
        t.insert("w".into(), Value::Float(map::r5(w as f32)));
        t.insert("h".into(), Value::Float(map::r5(h0 as f32)));
        inline(&Value::Table(t))
    };
    let ink_of = |k: &str| v.list_ink.get(k).map(inline);
    // A card behind them in the theme's tone, for any art under the list.
    let mut card = Table::new();
    card.insert("x".into(), Value::Float(map::r5((x - pad / 2.) as f32)));
    card.insert("y".into(), Value::Float(map::r5((y - pad / 2.) as f32)));
    card.insert("w".into(), Value::Float(map::r5((w + pad) as f32)));
    card.insert("h".into(), Value::Float(map::r5((h + pad) as f32)));
    let fill = if light { "#FFFFFFE6" } else { "#00000099" };
    let _ = writeln!(
        out,
        "\n[[{at}.el]]\nid = \"fundo-ficha\"\nkind = \"rect\"\nrect = {}\nfill = \"{fill}\"\nradius = 0.012\nz = 899",
        inline(&Value::Table(card))
    );
    let size = v
        .list_ink
        .get("size")
        .and_then(Value::as_float)
        .unwrap_or(0.035)
        .clamp(0.025, 0.045);
    // The facts already on the games screen: the cover takes their room.
    let cover_h = if shown { h * 0.84 } else { h * 0.5 };
    let _ = writeln!(
        out,
        "\n[[{at}.el]]\nid = \"capa\"\nkind = \"image\"\nsrc = [\"game.cover\", \"game.screenshot\"]\nrect = {}\nradius = 0.01\nz = 900",
        box_of(y, cover_h)
    );
    if !shown {
        let _ = writeln!(
            out,
            "\n[[{at}.el]]\nid = \"ficha\"\nkind = \"fields\"\nrows = [\n  {{ label = \"@genre\", value = \"${{game.genre}}\" }},\n  {{ label = \"@players\", value = \"${{game.players}}\" }},\n  {{ label = \"@developer\", value = \"${{game.developer}}\" }},\n  {{ label = \"@last_played\", value = \"${{game.last_played}}\" }},\n]\nrect = {}\nsize = {}\nupper_labels = true\nz = 900",
            box_of(y + h * 0.53, h * 0.32),
            inline(&Value::Float(map::r5((size * 0.85) as f32)))
        );
        // The theme's text, else the list's.
        let font = face.as_ref().map(inline).or_else(|| ink_of("font"));
        let color = ink.as_ref().map(inline).or_else(|| ink_of("color"));
        let label = ink_of("accent").or_else(|| light.then(|| "\"#555555FF\"".to_owned()));
        for (field, v) in [("font", font), ("color", color), ("label_color", label)] {
            if let Some(v) = v {
                let _ = writeln!(out, "{field} = {v}");
            }
        }
    }
    let _ = writeln!(
        out,
        "\n[[{at}.el]]\nid = \"botoes\"\nkind = \"actions\"\nrect = {}\nz = 900",
        box_of(y + h * 0.88, (h * 0.1).min(0.075))
    );
}

/// A picture of the game's, by the element's id (`game-art`, `md_image`,
/// `screenshot`...): what the details' buttons must not cover.
fn e_is_art(id: &str) -> bool {
    let id = id.to_lowercase();
    [
        "art",
        "image",
        "screenshot",
        "cover",
        "media",
        "video",
        "fanart",
        "marquee",
    ]
    .iter()
    .any(|k| id.contains(k))
        && (!id.contains("background")
            // A system's own picture behind the screen, however faint
            // (Alekfull's background art): art, not a ground.
            || ["background-art", "background-art-square", "background-art-wide"]
                .contains(&id.as_str()))
}

/// ES-DE's `<override>`s in capabilities.xml: for each variant, the
/// launcher's pictures whose absence on a system (`noMedia`, `noVideos`)
/// draws it as another variant, and that variant.
fn media_overrides(src: &Path) -> Vec<(String, (Vec<String>, String))> {
    let Ok(text) = std::fs::read_to_string(src.join("capabilities.xml")) else {
        return Vec::new();
    };
    let tag = |block: &str, t: &str| -> Option<String> {
        let open = format!("<{t}>");
        let a = block.find(&open)? + open.len();
        let b = a + block[a..].find(&format!("</{t}>"))?;
        Some(block[a..b].trim().to_owned())
    };
    let mut out = Vec::new();
    for chunk in text.split("<variant name=\"").skip(1) {
        let Some((name, body)) = chunk.split_once('"') else {
            continue;
        };
        let body = body.split("</variant>").next().unwrap_or("");
        for over in body.split("<override>").skip(1) {
            let over = over.split("</override>").next().unwrap_or("");
            let (Some(trigger), Some(to)) = (tag(over, "trigger"), tag(over, "useVariant")) else {
                continue;
            };
            let kinds = match trigger.as_str() {
                "noVideos" => "video".to_owned(),
                "noMedia" => tag(over, "mediaType").unwrap_or_else(|| "miximage".into()),
                _ => continue,
            };
            let mut media: Vec<String> = Vec::new();
            for k in kinds.split(',').map(str::trim) {
                let m = match k {
                    "cover" | "backcover" | "3dbox" | "physicalmedia" => "cover",
                    "miximage" | "screenshot" | "titlescreen" | "fanart" => "screenshot",
                    "marquee" => "logo",
                    "video" => "video",
                    _ => continue,
                };
                if !media.iter().any(|x| x == m) {
                    media.push(m.to_owned());
                }
            }
            if !media.is_empty() {
                out.push((name.trim().to_owned(), (media, to)));
            }
        }
    }
    out
}

/// ES-DE has no details screen: the theme's games screen stays as it is,
/// the game in focus, its description scrolling, and the buttons go in a
/// strip at the foot of the list's box in the list's own colors and font.
/// The narrow mark a theme's game list puts on its row (Atelier's tick,
/// `selected.bar`), in any of its views: its width and height as written.
fn theme_bar(views: &[build::BuiltView]) -> Option<(String, String)> {
    views.iter().flat_map(|v| &v.games).find_map(|e| {
        let bar = e.t.get("selected")?.get("bar")?;
        Some((inline(bar.get("w")?), inline(bar.get("h")?)))
    })
}

fn esde_details(
    out: &mut String,
    v: &build::BuiltView,
    vars: &[(String, Value)],
    theme_bar: Option<(String, String)>,
) {
    let at = format!("view.{}.details", key(&v.id));
    let _ = writeln!(
        out,
        "\n# Detalhes: a tela de jogos do tema, com os botões no pé da lista, nas cores dela."
    );
    let _ = writeln!(out, "[{at}]");
    let _ = writeln!(out, "base = \"games\"");
    // Without a list's box: a strip above the foot of the screen.
    let empty = Table::new();
    let r = v.collection_rect.as_ref().unwrap_or(&empty);
    let get = |k: &str, d: f64| r.get(k).and_then(Value::as_float).unwrap_or(d);
    let (x, y, w, h) = (
        get("x", 0.05),
        get("y", 0.15),
        get("w", 0.9),
        get("h", 0.75),
    );
    let strip = (h * 0.12).clamp(0.05, 0.08);
    let (mut bx, mut by, mut bw, mut bh) = (x, y + h - strip, w, strip);
    // The strip would lie on the theme's art (a game's picture or clip):
    // the buttons take the hints' place instead, and the hints go.
    let num = |v: &Value| -> Option<f64> {
        match v {
            Value::String(s) => s
                .strip_prefix('$')
                .and_then(|n| vars.iter().find(|(k, _)| k == n))
                .and_then(|(_, v)| v.as_float().or_else(|| v.as_integer().map(|i| i as f64))),
            v => v.as_float().or_else(|| v.as_integer().map(|i| i as f64)),
        }
    };
    let boxes: Vec<(String, &str, (f64, f64, f64, f64))> = v
        .games
        .iter()
        .filter(|e| {
            e.t.get("when")
                .and_then(|w| w.get("aspect"))
                .is_none_or(|a| a.to_string().contains("classic"))
        })
        .filter_map(|e| {
            let kind = e.t.get("kind")?.as_str()?;
            let r = e.t.get("rect")?.as_table()?;
            let g = |k: &str| r.get(k).and_then(&num);
            let (w0, h0) = (g("w")?, g("h")?);
            let (ax, ay) = match e.t.get("anchor").and_then(Value::as_str) {
                Some("left") => (0., 0.5),
                Some("center") => (0.5, 0.5),
                Some("right") => (1., 0.5),
                Some("top") => (0.5, 0.),
                Some("bottom") => (0.5, 1.),
                Some("top-right") => (1., 0.),
                Some("bottom-left") => (0., 1.),
                Some("bottom-right") => (1., 1.),
                _ => (0., 0.),
            };
            let (x0, y0) = (g("x")? - ax * w0, g("y")? - ay * h0);
            let (mut x0, mut x1) = (x0, x0 + w0);
            // A column of items (a vertical carousel, a wheel) fills only
            // its items' width, at its side of the box, however wide the
            // box: a little more for a wheel's drift.
            if kind == "carousel" && e.t.get("axis").and_then(Value::as_str) == Some("vertical") {
                let item = e.t.get("item").and_then(Value::as_table);
                let scale =
                    e.t.get("selected")
                        .and_then(|s| s.get("scale"))
                        .and_then(Value::as_float)
                        .unwrap_or(1.)
                        .max(1.);
                if let Some(iw) = item.and_then(|i| i.get("w")).and_then(&num) {
                    let col = iw * scale * if e.t.contains_key("wheel") { 1.35 } else { 1. };
                    match e.t.get("align").and_then(Value::as_str) {
                        Some("left") => x1 = x0 + col,
                        Some("right") => x0 = x1 - col,
                        _ => {
                            let mid = (x0 + x1) / 2.;
                            (x0, x1) = (mid - col / 2., mid + col / 2.);
                        }
                    }
                }
            }
            Some((e.id.clone(), kind, (x0, y0, x1, y0 + h0)))
        })
        .collect();
    // The list, carousel or grid on the classic screen, as placed: its box
    // even when the element's own is written with variables.
    let mut boxes = boxes;
    if let Some(r) = &v.collection_rect {
        let g = |k: &str| r.get(k).and_then(Value::as_float);
        if let (Some(cx), Some(cy), Some(cw), Some(ch)) = (g("x"), g("y"), g("w"), g("h")) {
            let kind = v
                .collection
                .first()
                .and_then(|id| v.games.iter().find(|e| &e.id == id))
                .and_then(|e| e.t.get("kind").and_then(Value::as_str))
                .unwrap_or("list");
            boxes.push(("collection".into(), kind, (cx, cy, cx + cw, cy + ch)));
        }
    }
    // A carousel of pictures: its foot is a picture too.
    let pictures = v
        .collection
        .first()
        .and_then(|id| v.games.iter().find(|e| &e.id == id))
        .is_some_and(|e| {
            matches!(
                e.t.get("kind").and_then(Value::as_str),
                Some("carousel" | "grid")
            )
        });
    let on_art = pictures
        || boxes.iter().any(|(id, kind, (x0, y0, x1, y1))| {
            // A picture or clip of the game's, not a screen's backdrop.
            let ground = (x1 - x0) >= 0.95 && (y1 - y0) >= 0.9;
            let art = !ground && (*kind == "video" || (*kind == "image" && e_is_art(id)));
            art && x0 < &(bx + bw) && x1 > &bx && y0 < &(by + bh) && y1 > &by
        });
    // A box for the buttons, from the foot up and from the left: on
    // nothing the theme shows (its texts, logos, art, lists), only on its
    // dressing (grounds, dividers, fades). First clear of the hints too;
    // else over them, and they go (the buttons say what they said).
    let dressing = |id: &str, kind: &str, (x0, y0, x1, y1): (f64, f64, f64, f64)| {
        let id = id.to_lowercase();
        // A full-screen picture is a ground, unless it is the game's art
        // (a clip, a screenshot): buttons never go on art.
        let art = kind == "video" || (kind == "image" && e_is_art(&id));
        let ground = !art && (x1 - x0) >= 0.95 && (y1 - y0) >= 0.9;
        let thin = (y1 - y0) <= 0.012 || (x1 - x0) <= 0.012;
        ground
            || (kind == "rect" && thin)
            || (kind == "image"
                && [
                    "fade",
                    "shadow",
                    "divider",
                    "background",
                    "gradient",
                    "overlay",
                ]
                .iter()
                .any(|w| id.contains(w))
                && !e_is_art(&id))
    };
    let blocked = |x: f64, y: f64, w: f64, h: f64, hints_too: bool, cut: bool| {
        boxes.iter().any(|(id, kind, (x0, y0, x1, y1))| {
            // Last resort: a grid's last row, cut by the screen's bar, may
            // go under a band (its top three quarters stay clear).
            let y1 = if cut && matches!(*kind, "grid" | "carousel") {
                &(*y0 + (*y1 - *y0) * 0.75)
            } else {
                y1
            };
            let (mx, my) = match *kind {
                "grid" | "carousel" => (0.0, 0.07),
                "hints" if hints_too => (0.01, 0.015),
                "hints" => return false,
                _ if dressing(id, kind, (*x0, *y0, *x1, *y1)) => return false,
                // Clear of the texts by half a button, above and below.
                _ => (0.008, 0.02),
            };
            *x0 - mx < x + w && *x1 + mx > x && *y0 - my < y + h && *y1 + my > y
        })
    };
    let search = |hints_too: bool, cut: bool| -> Option<(f64, f64, f64, f64)> {
        // Room for the three buttons whole; narrower, a label would be cut.
        for (wide, tall) in [(0.42, 0.045), (0.42, 0.04)] {
            let mut y = 0.985 - tall;
            while y > 0.02 {
                let mut x = 0.02;
                while x + wide <= 0.98 {
                    if !blocked(x, y, wide, tall, hints_too, cut) {
                        return Some((x, y, wide, tall));
                    }
                    x += 0.01;
                }
                y -= 0.005;
            }
        }
        None
    };
    let mut band = false;
    let mut right = false;
    // Never on the list, the art or a carousel: a place clear of all
    // (and of the hints), else the hints' place, else a band.
    let _ = on_art;
    {
        let gone = |out: &mut String| {
            let ids: Vec<Value> = boxes
                .iter()
                .filter(|(_, k, _)| *k == "hints")
                .map(|(id, _, _)| Value::String(id.clone()))
                .collect();
            if !ids.is_empty() {
                let _ = writeln!(out, "remove = {}", inline(&Value::Array(ids)));
            }
        };
        if let Some(place) = search(true, false) {
            (bx, by, bw, bh) = place;
        } else if let Some(place) = search(false, false) {
            (bx, by, bw, bh) = place;
            gone(out);
        } else if let Some(place) = search(false, true) {
            (bx, by, bw, bh) = place;
            band = true;
            gone(out);
        } else if let Some((_, _, (hx0, hy0, hx1, hy1))) =
            boxes.iter().find(|(_, k, _)| *k == "hints")
        {
            // No room anywhere: the buttons take the hints' place (they are
            // the screen's actions now), clear of what shares its band.
            let (mut x0, mut x1) = (*hx0, *hx1);
            for (_, kind, (ex0, ey0, ex1, ey1)) in &boxes {
                // Only what reaches the hints' middle line shares the band.
                let mid_y = (hy0 + hy1) / 2.;
                // Something small at the band's side (a counter) shares it
                // as soon as it reaches into it.
                let small = (ex1 - ex0) < 0.3;
                let reach = if small { *hy0 } else { mid_y };
                if *kind == "hints" || *ey1 <= reach || *ey0 >= *hy1 {
                    continue;
                }
                if matches!(*kind, "text" | "image" | "rect" | "carousel") && (ex1 - ex0) < 0.95 {
                    let mid = (ex0 + ex1) / 2.;
                    if mid < (x0 + x1) / 2. {
                        x0 = x0.max(*ex1 + 0.01);
                    } else {
                        x1 = x1.min(*ex0 - 0.01);
                    }
                }
            }
            // Under what ends inside the band (the title's foot), down to
            // the screen's edge.
            let floor = boxes
                .iter()
                .filter(|(_, k, (ex0, ey0, ex1, ey1))| {
                    matches!(*k, "text")
                        && (ex1 - ex0) >= 0.3
                        && *ey0 < *hy0
                        && *ey1 > *hy0
                        && *ex1 > x0
                        && *ex0 < x1
                })
                .map(|(_, _, (_, _, _, ey1))| *ey1)
                .fold(*hy0, f64::max);
            let h = (0.995 - floor).clamp(0.02, (hy1 - hy0).max(0.03));
            (bx, by, bw, bh) = (x0, floor, (x1 - x0).max(0.1), h);
            right = true;
            gone(out);
        } else {
            (bx, by, bw, bh) = (0., 0.94, 1., 0.06);
            band = true;
            gone(out);
        }
    }
    for d in &v.description {
        let _ = writeln!(
            out,
            "\n[[{at}.el]]\nid = {}\nlong_text = \"scroll\"",
            inline(&Value::String(d.clone()))
        );
    }
    let mut rect = Table::new();
    rect.insert("x".into(), Value::Float(map::r5(bx as f32)));
    rect.insert("y".into(), Value::Float(map::r5(by as f32)));
    rect.insert("w".into(), Value::Float(map::r5(bw as f32)));
    rect.insert("h".into(), Value::Float(map::r5(bh as f32)));
    if band {
        let _ = writeln!(
            out,
            "\n[[{at}.el]]\nid = \"faixa-botoes\"\nkind = \"rect\"\nrect = {{ x = {}, y = {}, w = {}, h = {} }}\nfill = \"#000000CC\"\nz = 899",
            map::r5((bx - 0.01).max(0.) as f32),
            map::r5((by - 0.008) as f32),
            map::r5((bw + 0.02).min(1.) as f32),
            map::r5((bh + 0.016) as f32)
        );
    }
    let _ = writeln!(
        out,
        "\n[[{at}.el]]\nid = \"botoes\"\nkind = \"actions\"\nrect = {}\nz = 900",
        inline(&Value::Table(rect))
    );
    if right {
        let _ = writeln!(out, "align = \"right\"");
    }
    // The list's (or grid's) own fields as written, variables and all: a
    // color scheme changes them.
    let own = v
        .collection
        .first()
        .and_then(|id| v.games.iter().find(|e| &e.id == id))
        .map(|e| e.t.clone())
        .unwrap_or_default();
    // The systems screen's list or grid: its focus when the games one has
    // none of its own (Adroit's games grid only grows the focus).
    let systems_own = v
        .systems
        .iter()
        .find(|e| {
            matches!(
                e.t.get("kind").and_then(Value::as_str),
                Some("list" | "grid" | "carousel")
            )
        })
        .map(|e| e.t.clone())
        .unwrap_or_default();
    let field = |path: &[&str]| -> Option<String> {
        let get = |t: &Table| -> Option<String> {
            let mut at = t.get(path[0])?;
            for k in &path[1..] {
                at = at.get(*k)?;
            }
            Some(inline(at))
        };
        get(&own).or_else(|| (path[0] == "selected").then(|| get(&systems_own)).flatten())
    };
    let ink = |k: &str| v.list_ink.get(k).map(inline);
    // A list of pictures only (a carousel of covers): the theme's reading
    // text gives the words, and its accent (a text in another color, the
    // genre in Colorful) the focus.
    let texts: Vec<&map::OutEl> = v
        .games
        .iter()
        .filter(|e| e.t.get("kind").and_then(Value::as_str) == Some("text"))
        .collect();
    let body = texts
        .iter()
        .find(|e| e.t.get("text").and_then(Value::as_str) == Some("${game.description}"))
        .or_else(|| texts.first());
    let body_field = |k: &str| body.and_then(|e| e.t.get(k)).map(inline);
    let genre = texts.iter().find(|e| {
        e.t.get("text")
            .and_then(Value::as_str)
            .is_some_and(|t| t.contains("${game.genre}"))
    });
    let accent = genre
        .and_then(|e| e.t.get("color"))
        .or_else(|| {
            texts
                .iter()
                .filter_map(|e| e.t.get("color"))
                .find(|c| body.and_then(|b| b.t.get("color")) != Some(*c))
        })
        .map(inline);
    let font = field(&["font"])
        .or_else(|| field(&["item", "font"]))
        .or_else(|| ink("font"))
        .or_else(|| body_field("font"));
    let color = field(&["color"])
        .or_else(|| field(&["item", "color"]))
        .or_else(|| ink("color"))
        .or_else(|| body_field("color"));
    // The focus: the list's band, or the grid's block or ring, and the
    // ink on it (its selected text, or the picture's tint there).
    let selected_fill = field(&["selected", "fill"])
        .or_else(|| field(&["selected", "frame", "color"]))
        .or_else(|| ink("accent"))
        .or_else(|| accent.clone());
    let selected_color = field(&["selected", "color"])
        .or_else(|| field(&["selected", "tint"]))
        .or_else(|| ink("accent_text"))
        .or_else(|| accent.as_ref().map(|_| "\"#FFFFFFFF\"".to_owned()));
    // The word on the focus must show: the same ink as its block takes
    // the list's own color, else black.
    // Its lightness, through the theme's variables (0 dark, 1 light).
    let light = |v: &str| -> Option<f32> {
        let raw = v.trim_matches('"');
        let hex = match raw.strip_prefix('$') {
            Some(name) => vars
                .iter()
                .find(|(k, _)| k == name)
                .and_then(|(_, v)| v.as_str())?
                .to_owned(),
            None => raw.to_owned(),
        };
        let h = hex.strip_prefix('#')?;
        let c = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(f32::from);
        Some((0.299 * c(0)? + 0.587 * c(2)? + 0.114 * c(4)?) / 255.)
    };
    // The list's narrow mark (`selected.bar`): its parts as written; a
    // view of covers takes the one its theme's lists have (its buttons are
    // words, as the lists').
    let bar = |k: &str| {
        own.get("selected")
            .and_then(|s| s.get("bar"))
            .and_then(|b| b.get(k))
            .map(inline)
            .or_else(|| {
                theme_bar
                    .as_ref()
                    .map(|(w, h)| if k == "w" { w.clone() } else { h.clone() })
            })
    };
    let selected_color = match (&selected_fill, selected_color) {
        // Beside a mark, no block: the list's own selected ink.
        (_, ink) if bar("w").is_some() => ink,
        (Some(fill), ink) => {
            let f = light(fill);
            let i = ink.as_deref().and_then(light);
            match (f, i) {
                // The same ink as its block, or too close to read: black
                // on a light block, white on a dark one.
                (Some(f), Some(i)) if (f - i).abs() < 0.35 => Some(if f > 0.5 {
                    "\"#000000FF\"".to_owned()
                } else {
                    "\"#FFFFFFFF\"".to_owned()
                }),
                _ if ink.as_ref() == Some(fill) => Some("\"#000000FF\"".to_owned()),
                _ => ink,
            }
        }
        (None, ink) => ink,
    };
    // At rest only the word, as the theme writes its list.
    let _ = writeln!(out, "fill = \"#00000000\"");
    for (field, value) in [
        ("font", font),
        ("color", color),
        ("selected_fill", selected_fill),
        ("selected_color", selected_color),
    ] {
        if let Some(value) = value {
            let _ = writeln!(out, "{field} = {value}");
        }
    }
    // The theme's list marks its row with a narrow bar (Atelier's tick):
    // the buttons' focus the same, no block.
    if let (Some(w), Some(h)) = (bar("w"), bar("h")) {
        let _ = writeln!(out, "selected_bar = {{ w = {w}, h = {h} }}");
    }
}

// ---------------------------------------------------------------- files

/// ES-DE's pictures for the help's buttons and the system status, its
/// help font and its license (MIT): the converted theme draws them as
/// ES-DE does.
const ESDE_ASSETS: &[(&str, &[u8])] = &[
    // ES-DE's own navigation sounds: what it plays where a theme has none.
    (
        "sounds/systembrowse.wav",
        include_bytes!("../assets/esde/sounds/systembrowse.wav"),
    ),
    (
        "sounds/quicksysselect.wav",
        include_bytes!("../assets/esde/sounds/quicksysselect.wav"),
    ),
    (
        "sounds/select.wav",
        include_bytes!("../assets/esde/sounds/select.wav"),
    ),
    (
        "sounds/back.wav",
        include_bytes!("../assets/esde/sounds/back.wav"),
    ),
    (
        "sounds/scroll.wav",
        include_bytes!("../assets/esde/sounds/scroll.wav"),
    ),
    (
        "sounds/favorite.wav",
        include_bytes!("../assets/esde/sounds/favorite.wav"),
    ),
    (
        "sounds/launch.wav",
        include_bytes!("../assets/esde/sounds/launch.wav"),
    ),
    ("help/a.svg", include_bytes!("../assets/esde/help/a.svg")),
    ("help/b.svg", include_bytes!("../assets/esde/help/b.svg")),
    ("help/x.svg", include_bytes!("../assets/esde/help/x.svg")),
    ("help/y.svg", include_bytes!("../assets/esde/help/y.svg")),
    (
        "help/start.svg",
        include_bytes!("../assets/esde/help/start.svg"),
    ),
    (
        "help/select.svg",
        include_bytes!("../assets/esde/help/select.svg"),
    ),
    ("help/lr.svg", include_bytes!("../assets/esde/help/lr.svg")),
    (
        "help/dpad.svg",
        include_bytes!("../assets/esde/help/dpad.svg"),
    ),
    (
        "help/dpad_updown.svg",
        include_bytes!("../assets/esde/help/dpad_updown.svg"),
    ),
    (
        "help/dpad_leftright.svg",
        include_bytes!("../assets/esde/help/dpad_leftright.svg"),
    ),
    (
        "status/bluetooth.svg",
        include_bytes!("../assets/esde/status/bluetooth.svg"),
    ),
    (
        "status/wifi.svg",
        include_bytes!("../assets/esde/status/wifi.svg"),
    ),
    (
        "status/cellular.svg",
        include_bytes!("../assets/esde/status/cellular.svg"),
    ),
    (
        "status/battery_full.svg",
        include_bytes!("../assets/esde/status/battery_full.svg"),
    ),
    (
        "status/battery_high.svg",
        include_bytes!("../assets/esde/status/battery_high.svg"),
    ),
    (
        "status/battery_medium.svg",
        include_bytes!("../assets/esde/status/battery_medium.svg"),
    ),
    (
        "status/battery_low.svg",
        include_bytes!("../assets/esde/status/battery_low.svg"),
    ),
    (
        "status/battery_charging.svg",
        include_bytes!("../assets/esde/status/battery_charging.svg"),
    ),
    (
        "Akrobat-Regular.ttf",
        include_bytes!("../assets/esde/Akrobat-Regular.ttf"),
    ),
    (
        "Akrobat-SemiBold.ttf",
        include_bytes!("../assets/esde/Akrobat-SemiBold.ttf"),
    ),
    (
        "LICENSE-ES-DE.txt",
        include_bytes!("../assets/esde/LICENSE-ES-DE"),
    ),
];

fn write_esde_assets(out: &Path) -> std::io::Result<()> {
    for (rel, bytes) in ESDE_ASSETS {
        let to = out.join(map::ESDE_DIR).join(rel);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(to, bytes)?;
    }
    Ok(())
}

/// The theme's music: each copied clip (`music/<name>.ogg`, a video
/// still) becomes its sound track alone, OGG Vorbis (ffmpeg). Without
/// ffmpeg, or without a sound track, it goes and the theme is silent.
fn write_music(out: &Path, music: &BTreeSet<String>, notes: &mut BTreeSet<String>) {
    for rel in music {
        let Some(to) = es::contained(out, rel) else {
            continue;
        };
        let clip = to.with_extension("clip");
        if std::fs::rename(&to, &clip).is_err() {
            continue;
        }
        let done = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(&clip)
            .args([
                "-vn",
                "-ac",
                "2",
                "-ar",
                "44100",
                "-c:a",
                "libvorbis",
                "-q:a",
                "3",
            ])
            .arg(&to)
            .status()
            .is_ok_and(|s| s.success());
        let _ = std::fs::remove_file(&clip);
        if done {
            notes.insert(format!(
                "música do tema: a trilha de áudio do vídeo virou `{rel}` (o vídeo fica mudo)"
            ));
        } else {
            let _ = std::fs::remove_file(&to);
            notes.insert(format!(
                "música do tema `{rel}`: o ffmpeg não extraiu o áudio do vídeo; o tema fica sem música"
            ));
        }
    }
}

fn copy_files(
    src: &Path,
    out: &Path,
    files: &BTreeSet<(String, String)>,
    notes: &mut BTreeSet<String>,
) -> Result<(usize, u64), String> {
    // By where each copy goes: one file may go to two places (a logo folder
    // read as `logos/` and by its own path too).
    let mut pairs: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
    for (from, to) in files {
        if from.contains("${") {
            let (_, name) = from.rsplit_once('/').unwrap_or(("", from));
            let start = name.find("${").unwrap_or(0);
            let end = name.rfind('}').map_or(name.len(), |e| e + 1);
            let (prefix, suffix) = (&name[..start], &name[end..]);
            let to_at = to.find("${");
            let to_end = to.rfind('}');
            for file in map::matches(src, from) {
                let fname = file
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let middle = &fname[prefix.len()..fname.len() - suffix.len()];
                let dest = match (to_at, to_end) {
                    (Some(a), Some(e)) => format!("{}{}{}", &to[..a], middle, &to[e + 1..]),
                    _ => to.clone(),
                };
                if es::contained(
                    src,
                    &file.strip_prefix(src).unwrap_or(&file).to_string_lossy(),
                )
                .is_some()
                    && safe_out(&dest)
                {
                    // ES-DE's automatic collections go by their own names:
                    // the launcher's collections take the same pictures.
                    if let (Some(a), Some(e), Some(ours)) = (to_at, to_end, launcher_name(middle)) {
                        let alias = format!("{}{}{}", &to[..a], ours, &to[e + 1..]);
                        if safe_out(&alias) {
                            pairs.entry(out.join(alias)).or_insert_with(|| file.clone());
                        }
                    }
                    pairs.insert(out.join(dest), file);
                } else {
                    notes.insert(format!("caminho fora do tema recusado: `{from}`"));
                }
            }
        } else if let Some(file) = es::contained(src, from).filter(|f| f.is_file()) {
            if safe_out(to) {
                pairs.insert(out.join(to), file);
            } else {
                notes.insert(format!("caminho fora do tema recusado: `{to}`"));
            }
        } else if !src.join(from).is_file() {
            // Not there: the report says so where the element is made.
        } else {
            notes.insert(format!("caminho fora do tema recusado: `{from}`"));
        }
    }
    // The original's license and credits go with it.
    if let Ok(entries) = std::fs::read_dir(src) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            let keep = [
                "license", "licence", "copying", "readme", "credits", "authors", "notice",
            ]
            .iter()
            .any(|k| name.starts_with(k));
            let inside = es::contained(src, &e.file_name().to_string_lossy()).is_some();
            if keep && inside && e.path().is_file() {
                let dest = out.join("original").join(e.file_name());
                pairs.insert(dest, e.path());
            }
        }
    }
    let (mut count, mut bytes) = (0, 0);
    for (to, from) in &pairs {
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        match std::fs::copy(from, to) {
            Ok(n) => {
                count += 1;
                bytes += n;
            }
            Err(e) => {
                notes.insert(format!("não copiou {}: {e}", from.display()));
            }
        }
    }
    Ok((count, bytes))
}

/// The theme's variables per system, also under the names the console's
/// launcher gives those systems: ES-DE's files are named after `<theme>`
/// (`pico8`, `auto-lastplayed`) where the launcher's row is `pico-8` or
/// `recent` (`@recent`). A name the theme already has keeps its own.
fn launcher_system_vars(
    b: &Built,
    systems: Option<&store::Systems>,
) -> BTreeMap<String, Vec<(String, Value)>> {
    let mut all = b.system_vars.clone();
    let Some(systems) = systems else {
        return all;
    };
    for row in &systems.rows {
        // The launcher looks a collection up without its `@`.
        let id = row.id.clone();
        if all.contains_key(&id) {
            continue;
        }
        let names = std::iter::once(&row.id).chain(&row.aliases);
        if let Some(list) = names.filter_map(|a| b.system_vars.get(a)).next() {
            all.insert(id, list.clone());
        }
    }
    all
}

/// The first choice that shows an element the defaults hide (its opacity
/// 0 there, above 0 on that choice), on the classic screen.
fn shown_by_choice(reads: &build::Reads) -> Option<usize> {
    let opacity = |t: &Value| -> f64 {
        match t.get("opacity") {
            Some(v) => v
                .as_float()
                .or_else(|| v.as_integer().map(|i| i as f64))
                .unwrap_or(1.),
            None => 1.,
        }
    };
    let base = &reads.get(0, 0).model;
    (1..reads.choices.len()).find(|&c| {
        let model = &reads.get(0, c).model;
        model.views.iter().any(|v| {
            let Some(b) = base.views.iter().find(|b| b.id == v.id) else {
                return false;
            };
            v.systems.iter().chain(&v.games).any(|e| {
                let t = Value::Table(e.t.clone());
                opacity(&t) > 0.
                    && b.systems
                        .iter()
                        .chain(&b.games)
                        .find(|o| o.id == e.id)
                        .is_none_or(|o| opacity(&Value::Table(o.t.clone())) <= 0.)
            })
        })
    })
}

/// The launcher's collection an ES-DE automatic collection's picture
/// stands for: `auto-lastplayed` is `recent`, `auto-favorites`
/// `favorites`, `auto-allgames` `all`.
pub fn launcher_name(esde: &str) -> Option<&'static str> {
    match esde {
        "auto-lastplayed" => Some("recent"),
        "auto-favorites" => Some("favorites"),
        "auto-allgames" => Some("all"),
        _ => None,
    }
}

/// A path the output is written at: relative, without `..`.
fn safe_out(rel: &str) -> bool {
    let rel = Path::new(rel);
    !rel.as_os_str().is_empty()
        && rel.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

/// The first frame of each clip a screen shows as a picture (the launcher
/// plays one clip per screen), written with ffmpeg when the PC has it.
fn write_stills(
    src: &Path,
    out: &Path,
    stills: &BTreeSet<(String, String)>,
    notes: &mut BTreeSet<String>,
) {
    for (clip, picture) in stills {
        // The picture's folder made first, inside the output, so the
        // check below can see where it is.
        if let Some(dir) = Path::new(picture).parent() {
            if safe_out(&dir.to_string_lossy()) {
                let _ = std::fs::create_dir_all(out.join(dir));
            }
        }
        let (Some(from), Some(to)) = (es::contained(src, clip), es::contained(out, picture)) else {
            notes.insert(format!(
                "caminho fora do tema recusado: `{clip}`; o elemento fica sem imagem"
            ));
            continue;
        };
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(from)
            .args(["-frames:v", "1", "-q:v", "3"])
            .arg(&to)
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !made {
            notes.insert(format!(
                "não deu para tirar a imagem parada de `{clip}` (precisa do ffmpeg no PC); o elemento fica sem imagem"
            ));
        }
    }
}

/// The original's license, as the theme.toml says it.
fn license_of(src: &Path) -> String {
    let mut text = String::new();
    if let Ok(entries) = std::fs::read_dir(src) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if ["license", "licence", "copying", "readme"]
                .iter()
                .any(|k| name.starts_with(k))
            {
                if let Some(file) = es::contained(src, &e.file_name().to_string_lossy()) {
                    text.push_str(&std::fs::read_to_string(file).unwrap_or_default());
                }
            }
        }
    }
    let lower = text.to_lowercase();
    if lower.contains("by-nc-sa") || lower.contains("noncommercial-sharealike") {
        "CC BY-NC-SA 4.0 (the original theme's; no commercial use)".into()
    } else if lower.contains("by-nc") || lower.contains("noncommercial") {
        "CC BY-NC (the original theme's; no commercial use)".into()
    } else if lower.contains("mit license") || lower.starts_with("mit") || lower.contains("\nmit") {
        "MIT (the original theme's; see original/)".into()
    } else if lower.contains("creative commons") {
        "Creative Commons (the original theme's; see original/)".into()
    } else {
        "see original/ (the original theme's license)".into()
    }
}
fn noncommercial(license: &str) -> bool {
    license.contains("NC")
}

// ---------------------------------------------------------------- check

thread_local! { static CAUGHT: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) }; }
struct Catch;
impl log::Log for Catch {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record<'_>) {
        if self.enabled(r.metadata()) {
            CAUGHT.with(|c| {
                if let Some(list) = c.borrow_mut().as_mut() {
                    list.push(r.args().to_string());
                }
            });
        }
    }
    fn flush(&self) {}
}
/// The warnings `run` logs on this thread. The first call sets the
/// process's logger; a program with its own logger gets nothing here.
pub fn warnings_of(run: impl FnOnce()) -> Vec<String> {
    static LOGGER: Catch = Catch;
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        if log::set_logger(&LOGGER).is_ok() {
            log::set_max_level(log::LevelFilter::Warn);
        }
    });
    CAUGHT.with(|c| *c.borrow_mut() = Some(Vec::new()));
    run();
    let mut caught = CAUGHT.with(|c| c.borrow_mut().take().unwrap_or_default());
    caught.sort();
    caught.dedup();
    caught
}

/// The launcher's warnings reading the theme in `dir`: every view at
/// every size, with every choice of every option.
pub fn check(dir: &Path) -> Vec<String> {
    warnings_of(|| {
        let theme = archr_ui::Theme::load(dir);
        let mut themes = vec![theme.clone()];
        for o in theme.options() {
            for c in &o.choices {
                themes.push(theme.with_options(&[(o.id.clone(), c.id.clone())]));
            }
        }
        for t in &themes {
            for (w, h) in SIZES {
                let fitted = t.fitted(w, h);
                for (id, _) in fitted.views() {
                    let _ = fitted.view(&id);
                }
            }
        }
    })
}

// ---------------------------------------------------------------- report

fn report(
    src: &Path,
    name: &str,
    license: &str,
    c: &Conversion,
    b: &Built,
    mapped: &BTreeSet<String>,
    optional: &[es::Subset],
) -> String {
    let folder = src
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let mut r = String::new();
    let _ = writeln!(r, "# Conversão: {folder} → {name}\n");
    let _ = writeln!(
        r,
        "Feito pelo `archr-es2theme` a partir do tema do EmulationStation em `{folder}`. \
         O `theme.toml` desta pasta é um tema de telas livres do archr-launcher \
         (docs/temas.md, \"Telas livres\"); revise-o à mão antes de publicar.\n"
    );
    let _ = writeln!(r, "## Licença\n");
    let _ = writeln!(r, "- Licença do original: **{license}**. Os arquivos de licença e créditos do original estão em `original/`.");
    let _ = writeln!(r, "- A arte, as fontes e os logos são do tema original e foram só copiados; o conversor não traz arte própria.");
    if noncommercial(license) {
        let _ = writeln!(
            r,
            "- **Uso não comercial.** Pode ser distribuído de graça, inclusive na Loja de temas, \
             com os créditos dos autores, o texto da licença (`LICENSE`) e a lista do que mudou \
             em relação ao original (no README)."
        );
        if license.contains("SA") {
            let _ = writeln!(
                r,
                "- **Mesma licença (SA).** O tema convertido e qualquer versão dele ficam na licença do original."
            );
        }
        let _ = writeln!(
            r,
            "- **Fora das imagens do ArcherOS.** Lojas vendem consoles com o sistema já gravado, \
             e um tema não comercial dentro da imagem iria junto numa venda."
        );
    }
    let _ = writeln!(r, "\n## Resultado\n");
    let _ = writeln!(
        r,
        "- Visualizações: {} ({}).",
        c.views.len(),
        b.views
            .iter()
            .map(|v| format!("`{}` \"{}\"", v.id, v.name.1))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(r, "- Cada visualização tem as telas de sistemas, de jogos e de detalhes (a de jogos, com os botões no lugar da lista).");
    let _ = writeln!(
        r,
        "- Arquivos copiados: {} ({:.1} MB).",
        c.files,
        c.bytes as f64 / 1_048_576.
    );
    let _ = writeln!(r, "- Variáveis: {}.", b.vars.len());
    if b.options.is_empty() {
        let _ = writeln!(r, "- Opções do tema: nenhuma.");
    } else {
        let _ = writeln!(r, "- Opções do tema (Aparência › Opções do tema):");
        for o in &b.options {
            let _ = writeln!(
                r,
                "  - `{}` \"{}\", do subset `{}`: {}.",
                o.id,
                o.name.1,
                o.subset,
                o.choices
                    .iter()
                    .map(|(id, n, _)| format!("`{id}` \"{}\"", n.1))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    let shapes: Vec<&str> = SHAPES.iter().map(|(s, _)| *s).collect();
    let _ = writeln!(
        r,
        "- Formatos de tela lidos: {} (`[aspect.<formato>.vars]` guarda o que muda).",
        shapes.join(", ")
    );
    let skipped: Vec<&str> = optional
        .iter()
        .filter(|s| !b.options.iter().any(|o| o.subset == s.name))
        .map(|s| s.name.as_str())
        .collect();
    if !skipped.is_empty() {
        let _ = writeln!(
            r,
            "- Subsets sem efeito no launcher: {}.",
            skipped
                .iter()
                .map(|s| format!("`{s}`"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let _ = writeln!(r, "\n## O que virou o quê\n");
    for m in mapped {
        let _ = writeln!(r, "- {m}");
    }
    let _ = writeln!(r, "\n## O que ficou de fora ou mudou\n");
    if b.split > 0 {
        let _ = writeln!(
            r,
            "- {} elementos mudam com o formato de tela e com uma opção ao mesmo tempo: estão escritos uma vez por formato (`when.aspect`), cada um com as suas variáveis.",
            b.split
        );
    }
    for l in &b.lost {
        let _ = writeln!(r, "- {l}");
    }
    for n in &c.notes {
        let _ = writeln!(r, "- {n}");
    }
    let _ = writeln!(r, "- Imagens com `${{system}}` no nome usam os nomes de sistema do tema original; um sistema do launcher com outro nome fica sem a imagem (os logos, copiados para `logos/`, também acham o nome que o sistema divide).");
    let _ = writeln!(
        r,
        "- Elementos que o ES desenha por padrão sem o tema citá-los não são criados."
    );
    let _ = writeln!(r, "\n## Avisos do launcher ao ler o tema\n");
    if c.warnings.is_empty() {
        let _ = writeln!(r, "Nenhum: o tema carrega sem avisos em todas as visualizações, em 640×480, 720×720, 1024×768 e 854×480, com todas as escolhas das opções.");
    } else {
        for w in &c.warnings {
            let _ = writeln!(r, "- {w}");
        }
    }
    r
}
