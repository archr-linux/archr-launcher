//! The reads of a theme (one per screen shape and choice) made one: what
//! changes between them becomes variables, `[aspect.<shape>.vars]` for the
//! shapes and `[options.<id>]` choices for the subsets.
use crate::{
    es,
    map::{self, Model, OutEl},
};
use std::collections::{BTreeMap, BTreeSet};
use toml::{Table, Value};

/// The launcher's shapes, each with the ratio a theme's Ratio subset is
/// matched to.
pub const SHAPES: [(&str, f32); 3] = [("classic", 4. / 3.), ("square", 1.), ("wide", 16. / 9.)];

/// One read of the theme.
pub struct Read {
    pub model: Model,
    pub vars: BTreeMap<String, String>,
}
/// Every read: `at[c * 3 + s]` is choice `c` (0: the defaults) on shape `s`.
pub struct Reads {
    pub choices: Vec<Option<(String, String)>>,
    pub at: Vec<Read>,
}
impl Reads {
    pub fn get(&self, s: usize, c: usize) -> &Read {
        &self.at[c * 3 + s]
    }
    pub fn base(&self) -> &Model {
        &self.at[0].model
    }
}

pub struct Built {
    pub views: Vec<BuiltView>,
    pub vars: Vec<(String, Value)>,
    pub aspect_vars: BTreeMap<&'static str, Vec<(String, Value)>>,
    /// `[system.<id>.vars]`: what a system shows its own way (`per_system`).
    pub system_vars: BTreeMap<String, Vec<(String, Value)>>,
    pub options: Vec<BuiltOption>,
    pub top: Table,
    /// Elements written once per shape: what they show changes with the
    /// shape and with a choice at once.
    pub split: usize,
    pub lost: BTreeSet<String>,
    /// Variables two or more options set, with those options' subsets:
    /// their pairs of choices are read together (`combos`).
    pub conflicts: BTreeMap<String, BTreeSet<String>>,
    /// `with` of a choice: (option, choice) → (other option, its choice,
    /// the vars when both hold).
    pub with: BTreeMap<(String, String), Vec<(String, String, Vec<(String, Value)>)>>,
}
pub struct BuiltView {
    pub id: String,
    pub name: (String, String),
    pub systems: Vec<OutEl>,
    pub games: Vec<OutEl>,
    /// The ids of the list, carousel or grid (one per shape when split)
    /// and its box on the classic screen.
    pub collection: Vec<String>,
    pub collection_rect: Option<Table>,
    pub list_ink: Table,
    pub description: Vec<String>,
}
/// A choice: its id, its names (English, Portuguese) and the vars it sets.
pub type BuiltChoice = (String, (String, String), Vec<(String, Value)>);
pub struct BuiltOption {
    pub id: String,
    pub subset: String,
    pub name: (String, String),
    pub choices: Vec<BuiltChoice>,
    /// Each choice's name in the original, in the same order.
    pub es: Vec<String>,
}
impl Built {
    /// The original's name of choice `id` of option `option`.
    pub fn es_choice(&self, option: &str, id: &str) -> Option<String> {
        let o = self.options.iter().find(|o| o.id == option)?;
        let at = o.choices.iter().position(|(c, ..)| c == id)?;
        o.es.get(at).cloned()
    }
}

fn leaves(v: &Value, at: &str, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Table(t) => {
            for (k, v) in t {
                let at = if at.is_empty() {
                    k.clone()
                } else {
                    format!("{at}.{k}")
                };
                leaves(v, &at, out);
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                leaves(v, &format!("{at}[{i}]"), out);
            }
        }
        other => out.push((at.to_owned(), other.clone())),
    }
}
fn leaf_map(t: &Table) -> BTreeMap<String, Value> {
    let mut l = Vec::new();
    leaves(&Value::Table(t.clone()), "", &mut l);
    l.into_iter().collect()
}
fn set_leaf(v: &mut Value, path: &str, value: Value) {
    let (head, rest) = match path.find(['.', '[']) {
        Some(0) => {
            // "[i]..."
            let end = path.find(']').unwrap_or(path.len());
            let i: usize = path[1..end].parse().unwrap_or(usize::MAX);
            let rest = path[end + 1..].trim_start_matches('.');
            if let Value::Array(a) = v {
                if let Some(item) = a.get_mut(i) {
                    if rest.is_empty() {
                        *item = value;
                    } else {
                        set_leaf(item, rest, value);
                    }
                }
            }
            return;
        }
        Some(at) => (&path[..at], &path[at..]),
        None => (path, ""),
    };
    if let Value::Table(t) = v {
        if let Some(item) = t.get_mut(head) {
            let rest = rest.strip_prefix('.').unwrap_or(rest);
            if rest.is_empty() {
                *item = value;
            } else {
                set_leaf(item, rest, value);
            }
        }
    }
}
fn signature(t: &Table) -> Vec<String> {
    leaf_map(t).into_keys().collect()
}
fn key_of(v: &Value) -> String {
    v.to_string()
}

/// The value a field has when an element leaves it out.
fn default_of(kind: &str, path: &str) -> Option<Value> {
    let s = |v: &str| Some(Value::String(v.into()));
    match (kind, path) {
        (_, "opacity") => Some(Value::Float(1.)),
        (_, "rotate") => Some(Value::Float(0.)),
        ("image" | "carousel" | "grid", "fit" | "item.fit") => s("contain"),
        ("carousel", "align") => s("center"),
        ("image", "align") | ("text", "align") | ("list", "align") => s("left"),
        ("image", "tint") | ("rating", "color") => s("#FFFFFFFF"),
        ("image", "radius") | ("video", "radius") => Some(Value::Float(0.)),
        ("text", "upper") | ("text", "wrap") => Some(Value::Boolean(false)),
        ("text", "valign") => s("middle"),
        (_, "anchor") => s("top-left"),
        _ => None,
    }
}

/// Tables of one element across reads made comparable: lists as long as
/// the longest (the last item again), left-out fields at their defaults.
fn normalize(tables: &mut [Option<Table>]) {
    let present: Vec<Table> = tables.iter().flatten().cloned().collect();
    let Some(first) = present.first() else { return };
    let kind = first
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    // Array lengths, by top-level and one-deep key.
    let mut longest: BTreeMap<String, usize> = BTreeMap::new();
    for t in &present {
        for (k, v) in t {
            if let Value::Array(a) = v {
                let e = longest.entry(k.clone()).or_default();
                *e = (*e).max(a.len());
            }
            if let Value::Table(inner) = v {
                for (k2, v2) in inner {
                    if let Value::Array(a) = v2 {
                        let e = longest.entry(format!("{k}.{k2}")).or_default();
                        *e = (*e).max(a.len());
                    }
                }
            }
        }
    }
    let pad = |v: &mut Value, n: usize| {
        if let Value::Array(a) = v {
            if !a.is_empty() && a.iter().all(|x| x.is_str()) {
                while a.len() < n {
                    let last = a.last().cloned().expect("not empty");
                    a.push(last);
                }
            }
        }
    };
    let keys: BTreeSet<String> = present.iter().flat_map(|t| t.keys().cloned()).collect();
    for t in tables.iter_mut().flatten() {
        for (path, n) in &longest {
            match path.split_once('.') {
                None => {
                    if let Some(v) = t.get_mut(path) {
                        if v.is_str() {
                            *v = Value::Array(vec![v.clone()]);
                        }
                        pad(v, *n);
                    }
                }
                Some((a, b)) => {
                    if let Some(Value::Table(inner)) = t.get_mut(a) {
                        if let Some(v) = inner.get_mut(b) {
                            if v.is_str() {
                                *v = Value::Array(vec![v.clone()]);
                            }
                            pad(v, *n);
                        }
                    }
                }
            }
        }
        for k in &keys {
            if !t.contains_key(k) {
                if let Some(d) = default_of(&kind, k) {
                    t.insert(k.clone(), d);
                }
            }
        }
        if let Some(Value::Table(item)) = t.get_mut("item") {
            let others: BTreeSet<String> = present
                .iter()
                .filter_map(|p| p.get("item").and_then(Value::as_table))
                .flat_map(|i| i.keys().cloned())
                .collect();
            for k in others {
                if !item.contains_key(&k) {
                    if let Some(d) = default_of(&kind, &format!("item.{k}")) {
                        item.insert(k, d);
                    }
                }
            }
        }
    }
    // A src written as a list everywhere when one read lists it.
    let _ = first;
}

fn var_name(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches(['_', '-']).to_owned();
    if out.is_empty() {
        "v".into()
    } else {
        out
    }
}

/// The variables: one per distinct set of values across the reads.
struct Vars<'r> {
    reads: &'r Reads,
    by_values: BTreeMap<String, String>,
    taken: BTreeSet<String>,
    list: Vec<(String, Vec<Value>)>,
}
impl Vars<'_> {
    fn name(&mut self, values: Vec<Value>, hint: &str) -> String {
        let key = values.iter().map(key_of).collect::<Vec<_>>().join("\u{1}");
        if let Some(name) = self.by_values.get(&key) {
            return name.clone();
        }
        let base = self
            .es_name(&values)
            .map_or_else(|| var_name(hint), |n| var_name(&n));
        let mut name = base.clone();
        let mut n = 2;
        while self.taken.contains(&name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        self.taken.insert(name.clone());
        self.by_values.insert(key, name.clone());
        self.list.push((name.clone(), values));
        name
    }
    /// The theme's own variable that has these values in every read.
    fn es_name(&self, values: &[Value]) -> Option<String> {
        let norm = |raw: &str| -> String {
            if let Some((c, _)) = map::color(raw) {
                return c;
            }
            if let Ok(n) = raw.trim().parse::<f32>() {
                return format!("{}", map::r5(n));
            }
            raw.trim().trim_start_matches("./").to_owned()
        };
        let ours = |v: &Value| -> String {
            match v {
                Value::String(s) => s.clone(),
                Value::Float(f) => format!("{f}"),
                Value::Integer(i) => format!("{i}"),
                other => other.to_string(),
            }
        };
        let distinct: BTreeSet<String> = values.iter().map(key_of).collect();
        if distinct.len() < 2 {
            return None;
        }
        let names: Vec<&String> = self.reads.at[0].vars.keys().collect();
        names
            .into_iter()
            .find(|name| {
                self.reads.at.iter().zip(values).all(|(r, v)| {
                    r.vars.get(*name).is_some_and(|raw| {
                        let (n, o) = (norm(raw), ours(v));
                        n == o || (!n.starts_with('#') && n.len() > 2 && o.ends_with(&n))
                    })
                })
            })
            .cloned()
    }
}

pub fn build(
    reads: &Reads,
    optional: &[es::Subset],
    en: Option<&es::Es>,
    pt: Option<&es::Es>,
    notes: &mut BTreeSet<String>,
) -> Built {
    let choices = reads.choices.len();
    let mut vars = Vars {
        reads,
        by_values: BTreeMap::new(),
        taken: BTreeSet::new(),
        list: Vec::new(),
    };
    let mut built = Built {
        views: Vec::new(),
        vars: Vec::new(),
        aspect_vars: BTreeMap::new(),
        system_vars: BTreeMap::new(),
        options: Vec::new(),
        top: Table::new(),
        split: 0,
        lost: BTreeSet::new(),
        conflicts: BTreeMap::new(),
        with: BTreeMap::new(),
    };
    for view in &reads.base().views {
        let systems = screen(reads, &view.id, true, &view.systems, &mut vars, &mut built);
        let games = screen(reads, &view.id, false, &view.games, &mut vars, &mut built);
        let shaped = |id: &Option<String>| -> Vec<String> {
            let Some(id) = id else { return Vec::new() };
            games
                .iter()
                .filter(|e| e.id == *id || SHAPES.iter().any(|(s, _)| e.id == format!("{id}-{s}")))
                .map(|e| e.id.clone())
                .collect()
        };
        let collection = shaped(&view.collection);
        let description = shaped(&view.description);
        let base_list = view
            .collection
            .as_ref()
            .and_then(|c| view.games.iter().find(|e| &e.id == c));
        let collection_rect = base_list.and_then(|e| on_screen(&e.t));
        let mut list_ink = Table::new();
        if let Some(l) = base_list {
            for k in ["font", "color", "size"] {
                if let Some(v) = l.t.get(k) {
                    list_ink.insert(k.into(), v.clone());
                }
            }
            if let Some(c) = l.t.get("selected").and_then(|s| s.get("fill")) {
                list_ink.insert("accent".into(), c.clone());
            }
            if let Some(c) = l.t.get("selected").and_then(|s| s.get("color")) {
                list_ink.insert("accent_text".into(), c.clone());
            }
            // A grid or carousel: its items' face and ink, the focus's
            // block or ring.
            if let Some(item) = l.t.get("item").and_then(Value::as_table) {
                for k in ["font", "color"] {
                    if let (Some(v), false) = (item.get(k), list_ink.contains_key(k)) {
                        list_ink.insert(k.into(), v.clone());
                    }
                }
            }
            let ring =
                l.t.get("selected")
                    .and_then(|s| s.get("frame"))
                    .and_then(|f| f.get("color"));
            if let (Some(c), false) = (ring, list_ink.contains_key("accent")) {
                list_ink.insert("accent".into(), c.clone());
            }
            if let (Some(c), false) = (
                l.t.get("selected").and_then(|s| s.get("tint")),
                list_ink.contains_key("accent_text"),
            ) {
                list_ink.insert("accent_text".into(), c.clone());
            }
        }
        let display = |es: Option<&es::Es>, pt: bool| -> String {
            let found = es.and_then(|es| {
                es.views
                    .iter()
                    .find(|v| {
                        map::id_of(&v.name) == view.id
                            || format!("{}-es", map::id_of(&v.name)) == view.id
                    })
                    .and_then(|v| v.display.clone())
            });
            // An ES-DE variant's view: its label in that language.
            let variant = es.and_then(|es| {
                es.subsets
                    .iter()
                    .find(|s| s.name == "variant")?
                    .choices
                    .iter()
                    .filter(|c| view.id.starts_with(&format!("{}-", map::id_of(&c.name))))
                    .max_by_key(|c| c.name.len())
                    .map(|c| c.display.clone())
                    .filter(|d| !d.is_empty())
            });
            found
                .or(variant)
                .unwrap_or_else(|| builtin_name(&view.id, pt).unwrap_or_else(|| view.name.clone()))
        };
        built.views.push(BuiltView {
            id: view.id.clone(),
            name: (display(en, false), display(pt, true)),
            systems,
            games,
            collection,
            collection_rect,
            list_ink,
            description,
        });
    }
    // The top keys (accent, text...) move with the choices too.
    let mut top = reads.base().top.clone();
    // A table of them (`[sounds]`): each of its keys moves on its own.
    for (key, value) in reads.base().top.clone() {
        let Value::Table(table) = value else { continue };
        let mut own = table.clone();
        for (sub, v) in &table {
            let values: Vec<Value> = reads
                .at
                .iter()
                .map(|r| {
                    r.model
                        .top
                        .get(&key)
                        .and_then(|t| t.get(sub))
                        .cloned()
                        .unwrap_or_else(|| v.clone())
                })
                .collect();
            if values.iter().map(key_of).collect::<BTreeSet<_>>().len() > 1 {
                let name = vars.name(values, &format!("{key}_{sub}"));
                own.insert(sub.clone(), Value::String(format!("${name}")));
            }
        }
        top.insert(key, Value::Table(own));
    }
    for (key, value) in reads.base().top.clone() {
        if value.is_table() {
            continue;
        }
        let values: Vec<Value> = reads
            .at
            .iter()
            .map(|r| {
                r.model
                    .top
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(|| value.clone())
            })
            .collect();
        if values.iter().map(key_of).collect::<BTreeSet<_>>().len() > 1 {
            let name = vars.name(values, &key);
            top.insert(key.clone(), Value::String(format!("${name}")));
        }
    }
    built.top = top;

    // The vars: their classic value, where each shape differs, what each
    // choice changes.
    for (name, values) in &vars.list {
        built.vars.push((name.clone(), values[0].clone()));
        for s in 1..3 {
            if key_of(&values[s]) != key_of(&values[0]) {
                built
                    .aspect_vars
                    .entry(SHAPES[s].0)
                    .or_default()
                    .push((name.clone(), values[s].clone()));
            }
        }
    }
    let mut c = 1;
    let mut setters: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for subset in optional {
        let label = |es: Option<&es::Es>, choice: Option<&str>| -> Option<String> {
            let sub = es?.subsets.iter().find(|x| x.name == subset.name)?;
            match choice {
                None => Some(sub.display.clone()),
                Some(ch) => sub
                    .choices
                    .iter()
                    .find(|x| x.name == ch)
                    .map(|x| x.display.clone()),
            }
        };
        let mut option = BuiltOption {
            id: map::id_of(&subset.name),
            subset: subset.name.clone(),
            name: (
                label(en, None)
                    .map_or_else(|| readable(&subset.display, false), |l| readable(&l, false)),
                label(pt, None)
                    .map_or_else(|| readable(&subset.display, true), |l| readable(&l, true)),
            ),
            choices: Vec::new(),
            es: Vec::new(),
        };
        for (n, choice) in subset.choices.iter().enumerate() {
            let mut set = Vec::new();
            if n > 0 {
                for (name, values) in &vars.list {
                    // Choice vars hold for every shape (split elements
                    // have one var per shape).
                    let v = &values[c * 3];
                    if key_of(v) != key_of(&values[0]) {
                        set.push((name.clone(), v.clone()));
                        setters
                            .entry(name.clone())
                            .or_default()
                            .insert(subset.name.clone());
                    }
                }
                c += 1;
            }
            option.es.push(choice.name.clone());
            let mut id = map::id_of(&choice.name);
            while option.choices.iter().any(|(other, ..)| *other == id) {
                id.push('x');
            }
            option.choices.push((
                id,
                (
                    readable(
                        &label(en, Some(&choice.name)).unwrap_or_else(|| choice.display.clone()),
                        false,
                    ),
                    readable(
                        &label(pt, Some(&choice.name)).unwrap_or_else(|| choice.display.clone()),
                        true,
                    ),
                ),
                set,
            ));
        }
        if option.choices.iter().skip(1).any(|(_, _, v)| !v.is_empty()) {
            built.options.push(option);
        } else {
            notes.insert(format!(
                "opção `{}` do tema não muda nada que o launcher desenha; ficou de fora",
                subset.name
            ));
        }
    }
    debug_assert_eq!(c, choices);
    for (var, subsets) in &setters {
        if subsets.len() > 1 {
            built.conflicts.insert(var.clone(), subsets.clone());
        }
    }
    for (var, subsets) in setters {
        if subsets.len() > 1 {
            let list = subsets
                .iter()
                .map(|s| format!("`{s}`"))
                .collect::<Vec<_>>()
                .join(" e ");
            notes.insert(format!(
                "{list} mudam o mesmo valor (`{var}`): com as duas escolhidas, vale a da opção que vem por último em ordem alfabética"
            ));
        }
    }
    built.lost.retain(|l| {
        l.starts_with("a coleção")
            || built
                .options
                .iter()
                .any(|o| l.contains(&format!("`{}`", o.subset)))
    });
    if built.options.len() > 12 {
        notes.insert("o launcher aceita até 12 opções: as outras ficaram de fora".into());
        built.options.truncate(12);
    }
    for o in &mut built.options {
        o.choices.truncate(64);
    }
    built
}

fn get_leaf<'v>(v: &'v Value, path: &str) -> Option<&'v Value> {
    let mut at = v;
    let mut rest = path;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('[') {
            let end = r.find(']')?;
            at = at.as_array()?.get(r[..end].parse::<usize>().ok()?)?;
            rest = r[end + 1..].trim_start_matches('.');
        } else {
            let end = rest.find(['.', '[']).unwrap_or(rest.len());
            at = at.as_table()?.get(&rest[..end])?;
            rest = rest[end..].strip_prefix('.').unwrap_or(&rest[end..]);
        }
    }
    Some(at)
}

/// What changes from system to system (an ES-DE theme's files included
/// per system, `metadata/${system.theme}.xml`): each such field of an
/// element becomes a variable, its value without a system in `[vars]` and
/// each system's own in `[system.<id>.vars]`; an element a system leaves
/// out gets opacity 0 there. `base` is the classic read with the
/// defaults; `systems` the same read for each system. A field that already
/// changes with the shape or a choice keeps that.
pub fn per_system(
    built: &mut Built,
    base: &Model,
    systems: &[(String, Model)],
    notes: &mut BTreeSet<String>,
) -> Vec<Want> {
    let mut wants = Vec::new();
    let mut taken: BTreeSet<String> = built.vars.iter().map(|(n, _)| n.clone()).collect();
    let mut by_values: BTreeMap<String, String> = BTreeMap::new();
    let mut new_vars: Vec<(String, Value)> = Vec::new();
    let mut per: BTreeMap<String, Vec<(String, Value)>> = BTreeMap::new();
    for view in &mut built.views {
        let Some(base_view) = base.views.iter().find(|v| v.id == view.id) else {
            continue;
        };
        for games in [false, true] {
            let (els, base_els) = if games {
                (&mut view.games, &base_view.games)
            } else {
                (&mut view.systems, &base_view.systems)
            };
            let screen = if games { "jogos" } else { "sistemas" };
            let screen_of = |m: &Model| -> Vec<OutEl> {
                m.views
                    .iter()
                    .find(|v| v.id == view.id)
                    .map(|v| {
                        if games {
                            v.games.clone()
                        } else {
                            v.systems.clone()
                        }
                    })
                    .unwrap_or_default()
            };
            // An element only some systems show (a text of a variable the
            // defaults leave empty): written as the first one draws it.
            let mut added: Vec<OutEl> = Vec::new();
            for (_, m) in systems {
                for o in screen_of(m) {
                    if !base_els.iter().any(|b| b.id == o.id)
                        && !els.iter().any(|e| e.id == o.id)
                        && !added.iter().any(|a| a.id == o.id)
                    {
                        added.push(o);
                    }
                }
            }
            els.extend(added.iter().cloned());
            for e in els.iter_mut() {
                let Some((b, in_base)) = base_els
                    .iter()
                    .find(|b| b.id == e.id)
                    .map(|b| (b, true))
                    .or_else(|| added.iter().find(|a| a.id == e.id).map(|a| (a, false)))
                else {
                    continue;
                };
                let kind = b.t.get("kind").and_then(Value::as_str).unwrap_or("");
                let collection = matches!(kind, "list" | "carousel" | "grid");
                let mut tables: Vec<Option<Table>> = vec![in_base.then(|| b.t.clone())];
                for (_, m) in systems {
                    let found = m
                        .views
                        .iter()
                        .find(|v| v.id == view.id)
                        .and_then(|v| {
                            let list = if games { &v.games } else { &v.systems };
                            list.iter().find(|o| o.id == e.id)
                        })
                        .map(|o| o.t.clone());
                    tables.push(found);
                }
                let gone: Vec<bool> = tables.iter().map(Option::is_none).collect();
                if tables
                    .iter()
                    .flatten()
                    .any(|t| t.get("kind") != b.t.get("kind"))
                {
                    notes.insert(format!(
                        "o elemento `{}` (tela de {screen}) muda de tipo conforme o sistema; vale o padrão",
                        e.id
                    ));
                    continue;
                }
                normalize(&mut tables);
                let base_leaves = leaf_map(&b.t);
                let mut paths: Vec<String> = base_leaves.keys().cloned().collect();
                if gone.iter().any(|g| *g) && !paths.iter().any(|p| p == "opacity") {
                    paths.push("opacity".into());
                }
                for path in paths {
                    let default = if !in_base && path == "opacity" {
                        Value::Float(0.)
                    } else {
                        base_leaves.get(&path).cloned().unwrap_or(Value::Float(1.))
                    };
                    let values: Vec<Value> = tables
                        .iter()
                        .zip(&gone)
                        .map(|(t, gone)| {
                            if *gone && path == "opacity" {
                                return Value::Float(0.);
                            }
                            t.as_ref()
                                .and_then(|t| leaf_map(t).get(&path).cloned())
                                .unwrap_or_else(|| {
                                    if path == "opacity" {
                                        Value::Float(1.)
                                    } else {
                                        default.clone()
                                    }
                                })
                        })
                        .collect();
                    if values.iter().all(|v| key_of(v) == key_of(&default)) {
                        continue;
                    }
                    if collection {
                        // The games screen shows one system: its list or
                        // carousel may be its own (`family_vars`). The
                        // systems screen shows them all with one.
                        if games && in_base {
                            wants.push(Want {
                                view: view.id.clone(),
                                id: e.id.clone(),
                                path: path.clone(),
                                systems: systems
                                    .iter()
                                    .zip(&values[1..])
                                    .filter(|(_, v)| key_of(v) != key_of(&default))
                                    .map(|((system, _), v)| (system.clone(), v.clone()))
                                    .collect(),
                            });
                        } else {
                            notes.insert(format!(
                                "a coleção `{}` (tela de {screen}) muda conforme o sistema; vale a do padrão em todos",
                                e.id
                            ));
                        }
                        continue;
                    }
                    let here = get_leaf(&Value::Table(e.t.clone()), &path).cloned();
                    match &here {
                        Some(Value::String(v)) if v.starts_with('$') => {
                            notes.insert(format!(
                                "`{}` do elemento `{}` (tela de {screen}) muda conforme o sistema e também com o formato ou uma opção; vale o do formato ou da opção",
                                path, e.id
                            ));
                            continue;
                        }
                        None if path != "opacity" => continue,
                        _ => {}
                    }
                    let key = values.iter().map(key_of).collect::<Vec<_>>().join("\u{1}");
                    let name = match by_values.get(&key) {
                        Some(name) => name.clone(),
                        None => {
                            let hint = var_name(&format!(
                                "{}_{}",
                                e.id,
                                path.replace(['.', '['], "_").replace(']', "")
                            ));
                            let mut name = hint.clone();
                            let mut n = 2;
                            while taken.contains(&name) {
                                name = format!("{hint}_{n}");
                                n += 1;
                            }
                            taken.insert(name.clone());
                            by_values.insert(key, name.clone());
                            new_vars.push((name.clone(), default.clone()));
                            for ((system, _), v) in systems.iter().zip(&values[1..]) {
                                if key_of(v) != key_of(&default) {
                                    per.entry(system.clone())
                                        .or_default()
                                        .push((name.clone(), v.clone()));
                                }
                            }
                            name
                        }
                    };
                    let var = Value::String(format!("${name}"));
                    if here.is_none() {
                        e.t.insert(path.clone(), var);
                    } else {
                        let mut t = Value::Table(std::mem::take(&mut e.t));
                        set_leaf(&mut t, &path, var);
                        let Value::Table(t) = t else { unreachable!() };
                        e.t = t;
                    }
                }
            }
        }
    }
    built.vars.extend(new_vars);
    for (system, vars) in per {
        built.system_vars.entry(system).or_default().extend(vars);
    }
    wants
}

/// A field of a games screen's collection that some systems draw their
/// own way (ES-DE's per-system cover sizes), and those systems' values
/// on the classic screen with the defaults.
pub struct Want {
    pub view: String,
    pub id: String,
    pub path: String,
    pub systems: Vec<(String, Value)>,
}

/// The systems of `wants` in families (the same values everywhere), each
/// read again with the choices and shapes that move those fields: a
/// family's values become variables of their own (classic, per shape, per
/// choice), and its systems point the collection's variables at them
/// (`[system.<id>.vars]` naming a variable). `read` reads a system on
/// choice `c` and shape `s`.
pub fn family_vars(
    built: &mut Built,
    reads: &Reads,
    wants: &[Want],
    mut read: impl FnMut(&str, usize, usize) -> Option<Model>,
    notes: &mut BTreeSet<String>,
) {
    if wants.is_empty() {
        return;
    }
    let choices = reads.choices.len();
    // Choice `c` as option and choice indexes in `built.options`.
    let at: Vec<Option<(usize, usize)>> = reads
        .choices
        .iter()
        .map(|c| {
            let (subset, choice) = c.as_ref()?;
            let oi = built.options.iter().position(|o| o.subset == *subset)?;
            let id = map::id_of(choice);
            let ci = built.options[oi]
                .choices
                .iter()
                .position(|(i, ..)| *i == id)?;
            Some((oi, ci))
        })
        .collect();
    // Each want's field as written: a variable, or a value made one.
    let mut taken: BTreeSet<String> = built.vars.iter().map(|(n, _)| n.clone()).collect();
    let mut fields: Vec<Option<String>> = Vec::new();
    for w in wants {
        let Some(e) = built
            .views
            .iter_mut()
            .find(|v| v.id == w.view)
            .and_then(|v| v.games.iter_mut().find(|e| e.id == w.id))
        else {
            notes.insert(format!(
                "a coleção `{}` (tela de jogos) muda conforme o sistema e com o formato ao mesmo tempo; vale a do padrão em todos",
                w.id
            ));
            fields.push(None);
            continue;
        };
        let here = get_leaf(&Value::Table(e.t.clone()), &w.path).cloned();
        let name = match here {
            Some(Value::String(v)) if v.starts_with('$') => v[1..].to_owned(),
            Some(value) => {
                let hint = var_name(&format!(
                    "{}_{}",
                    w.id,
                    w.path.replace(['.', '['], "_").replace(']', "")
                ));
                let mut name = hint.clone();
                let mut n = 2;
                while taken.contains(&name) {
                    name = format!("{hint}_{n}");
                    n += 1;
                }
                taken.insert(name.clone());
                built.vars.push((name.clone(), value));
                let mut t = Value::Table(std::mem::take(&mut e.t));
                set_leaf(&mut t, &w.path, Value::String(format!("${name}")));
                let Value::Table(t) = t else { unreachable!() };
                e.t = t;
                name
            }
            None => {
                fields.push(None);
                continue;
            }
        };
        fields.push(Some(name));
    }
    // The choices that move any of these variables (the others leave a
    // family as on the defaults).
    let mut moving: BTreeSet<usize> = BTreeSet::new();
    for (c, place) in at.iter().enumerate() {
        if let Some((oi, ci)) = place {
            let set = &built.options[*oi].choices[*ci].2;
            if set
                .iter()
                .any(|(n, _)| fields.iter().flatten().any(|f| f == n))
            {
                moving.insert(c);
            }
        }
    }
    // Families: the systems with the same values in every want.
    let mut families: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut every: BTreeSet<&str> = BTreeSet::new();
    for w in wants {
        every.extend(w.systems.iter().map(|(s, _)| s.as_str()));
    }
    for system in every {
        let key = wants
            .iter()
            .map(|w| {
                w.systems
                    .iter()
                    .find(|(s, _)| s == system)
                    .map_or_else(String::new, |(_, v)| key_of(v))
            })
            .collect::<Vec<_>>()
            .join("\u{1}");
        families.entry(key).or_default().push(system.to_owned());
    }
    let value_in = |m: &Model, w: &Want| -> Option<Value> {
        let v = m.views.iter().find(|v| v.id == w.view)?;
        let e = v.games.iter().find(|e| e.id == w.id)?;
        leaf_map(&e.t).get(&w.path).cloned()
    };
    // One variable per field variable and family, however many views use it.
    let mut made: BTreeSet<(String, String)> = BTreeSet::new();
    for members in families.values() {
        let first = &members[0];
        // Its reads: the defaults on every shape, and each moving choice.
        let mut got: BTreeMap<(usize, usize), Model> = BTreeMap::new();
        for c in std::iter::once(0).chain(moving.iter().copied()) {
            for s in 0..3 {
                if let Some(m) = read(first, c, s) {
                    got.insert((c, s), m);
                }
            }
        }
        for (w, field) in wants.iter().zip(&fields) {
            let Some(field) = field else { continue };
            let Some(own) = w.systems.iter().find(|(s, _)| s == first) else {
                continue;
            };
            if !made.insert((field.clone(), first.clone())) {
                continue;
            }
            let mut values = Vec::with_capacity(3 * choices);
            for c in 0..choices {
                for s in 0..3 {
                    let c = if moving.contains(&c) { c } else { 0 };
                    let v = got
                        .get(&(c, s))
                        .and_then(|m| value_in(m, w))
                        .or_else(|| got.get(&(0, s)).and_then(|m| value_in(m, w)))
                        .unwrap_or_else(|| own.1.clone());
                    values.push(v);
                }
            }
            let hint = var_name(&format!("{field}_{first}"));
            let mut name = hint.clone();
            let mut n = 2;
            while taken.contains(&name) {
                name = format!("{hint}_{n}");
                n += 1;
            }
            taken.insert(name.clone());
            built.vars.push((name.clone(), values[0].clone()));
            for s in 1..3 {
                if key_of(&values[s]) != key_of(&values[0]) {
                    built
                        .aspect_vars
                        .entry(SHAPES[s].0)
                        .or_default()
                        .push((name.clone(), values[s].clone()));
                }
            }
            for (c, place) in at.iter().enumerate().skip(1) {
                if let Some((oi, ci)) = place {
                    if key_of(&values[c * 3]) != key_of(&values[0]) {
                        built.options[*oi].choices[*ci]
                            .2
                            .push((name.clone(), values[c * 3].clone()));
                    }
                }
            }
            for system in members {
                let own = built.system_vars.entry(system.clone()).or_default();
                if !own.iter().any(|(n, _)| n == field) {
                    own.push((field.clone(), Value::String(format!("${name}"))));
                }
            }
        }
    }
}

/// The part of an element's box on the screen, its anchor applied: where
/// the details put the game's facts in place of the list. None when too
/// little of it shows (a carousel reaching past the screen's edges).
fn on_screen(t: &Table) -> Option<Table> {
    let r = t.get("rect")?.as_table()?;
    let get = |k: &str, d: f64| r.get(k).and_then(Value::as_float).unwrap_or(d);
    let (x, y, w, h) = (get("x", 0.), get("y", 0.15), get("w", 0.45), get("h", 0.75));
    let (ax, ay) = match t.get("anchor") {
        Some(Value::String(a)) => match a.as_str() {
            "top" => (0.5, 0.),
            "top-right" => (1., 0.),
            "left" => (0., 0.5),
            "center" => (0.5, 0.5),
            "right" => (1., 0.5),
            "bottom-left" => (0., 1.),
            "bottom" => (0.5, 1.),
            "bottom-right" => (1., 1.),
            _ => (0., 0.),
        },
        Some(Value::Array(a)) => (
            a.first().and_then(Value::as_float).unwrap_or(0.),
            a.get(1).and_then(Value::as_float).unwrap_or(0.),
        ),
        _ => (0., 0.),
    };
    let (x0, y0) = ((x - ax * w).max(0.), (y - ay * h).max(0.));
    // Above the button hints' row, which the screen keeps at the bottom.
    let (x1, y1) = ((x - ax * w + w).min(1.), (y - ay * h + h).min(0.92));
    let mut out = Table::new();
    let (w, h) = (x1 - x0, y1 - y0);
    let (x0, y0, w, h) = if w < 0.25 || h < 0.35 {
        (0.04, 0.15, 0.45, 0.75)
    } else {
        (x0, y0, w, h)
    };
    for (k, v) in [("x", x0), ("y", y0), ("w", w), ("h", h)] {
        out.insert(k.into(), Value::Float(map::r5(v as f32)));
    }
    Some(out)
}

/// A system variable's text where the classic read with the defaults does
/// not show it (an element of another shape or choice): a `text` that is
/// exactly what a theme variable the systems change writes with the
/// defaults becomes that variable. `base` is the theme's variables with
/// the defaults, `systems` each system's.
pub fn per_system_text(
    built: &mut Built,
    base: &BTreeMap<String, String>,
    systems: &[(String, BTreeMap<String, String>)],
) {
    let mut taken: BTreeSet<String> = built.vars.iter().map(|(n, _)| n.clone()).collect();
    for (name, raw) in base {
        let default = map::data(raw, false);
        // Short values ("1992", "Console") could be any text.
        if default.chars().count() < 12 || default.starts_with('$') {
            continue;
        }
        let own: Vec<(&String, String)> = systems
            .iter()
            .filter_map(|(system, vars)| {
                let v = map::data(vars.get(name)?, false);
                (v != default).then_some((system, v))
            })
            .collect();
        if own.is_empty() {
            continue;
        }
        let mut var = None;
        for view in &mut built.views {
            for e in view.systems.iter_mut().chain(view.games.iter_mut()) {
                if e.t.get("text").and_then(Value::as_str) != Some(default.as_str()) {
                    continue;
                }
                let var = var.get_or_insert_with(|| {
                    let hint = var_name(name);
                    let mut v = hint.clone();
                    let mut n = 2;
                    while taken.contains(&v) {
                        v = format!("{hint}_{n}");
                        n += 1;
                    }
                    taken.insert(v.clone());
                    v
                });
                e.t.insert("text".into(), Value::String(format!("${var}")));
            }
        }
        if let Some(var) = var {
            built
                .vars
                .push((var.clone(), Value::String(default.clone())));
            for (system, v) in own {
                built
                    .system_vars
                    .entry(system.clone())
                    .or_default()
                    .push((var.clone(), Value::String(v)));
            }
        }
    }
}

/// A name as Appearance shows it: the ES names a theme leaves without a
/// label in words (`colorScheme` → "Color scheme" / "Esquema de cores",
/// `medium` → "Medium" / "Médio"), anything else with its first letter
/// up and its dashes as spaces. A label the theme wrote stays as it is.
pub fn readable(name: &str, pt: bool) -> String {
    let key: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    let known = match key.as_str() {
        "colorscheme" | "colorset" => Some(("Color scheme", "Esquema de cores")),
        "fontsize" => Some(("Font size", "Tamanho da fonte")),
        "variant" => Some(("Layout", "Visualização")),
        "iconset" | "systemlogos" => Some(("Icons", "Ícones")),
        "xsmall" | "extrasmall" => Some(("Extra small", "Muito pequeno")),
        "small" => Some(("Small", "Pequeno")),
        "medium" => Some(("Medium", "Médio")),
        "large" => Some(("Large", "Grande")),
        "xlarge" | "extralarge" => Some(("Extra large", "Muito grande")),
        "light" => Some(("Light", "Claro")),
        "dark" => Some(("Dark", "Escuro")),
        _ => None,
    };
    if let Some((en, pt_name)) = known {
        return if pt { pt_name } else { en }.into();
    }
    // camelCase and dashes as words, unless the theme already spaced it.
    if name.contains(' ') || name.chars().any(|c| !c.is_ascii()) {
        return name.to_owned();
    }
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c == '-' || c == '_' {
            out.push(' ');
        } else if c.is_uppercase() && i > 0 && !out.ends_with(' ') {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    title(&out)
}

/// "colorset" → "Colorset": a subset without a displayName.
fn title(name: &str) -> String {
    let mut c = name.chars();
    c.next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(c).collect())
}

fn builtin_name(id: &str, pt: bool) -> Option<String> {
    let (en, pt_name) = match id {
        "basic" => ("Basic", "Básica"),
        "detailed" => ("Detailed", "Detalhada"),
        "video" => ("Video", "Com vídeo"),
        "grid" => ("Grid", "Grade"),
        "gamelist" => ("Game list", "Lista de jogos"),
        _ => return None,
    };
    Some(if pt { pt_name } else { en }.into())
}

/// One screen of a view across every read.
fn screen(
    reads: &Reads,
    view: &str,
    systems: bool,
    base: &[OutEl],
    vars: &mut Vars<'_>,
    built: &mut Built,
) -> Vec<OutEl> {
    let choices = reads.choices.len();
    let list_of = |r: &Read| -> Option<Vec<OutEl>> {
        let v = r.model.views.iter().find(|v| v.id == view)?;
        Some(if systems {
            v.systems.clone()
        } else {
            v.games.clone()
        })
    };
    let lists: Vec<Option<Vec<OutEl>>> = reads.at.iter().map(list_of).collect();
    let mut ids: Vec<String> = base.iter().map(|e| e.id.clone()).collect();
    for list in lists.iter().flatten() {
        for e in list {
            if !ids.contains(&e.id) {
                ids.push(e.id.clone());
            }
        }
    }
    let name = if systems { "sistemas" } else { "jogos" };
    let mut out = Vec::new();
    for id in ids {
        let mut tables: Vec<Option<Table>> = lists
            .iter()
            .map(|l| l.as_ref()?.iter().find(|e| e.id == id).map(|e| e.t.clone()))
            .collect();
        normalize(&mut tables);
        // Per shape, the reference: the defaults' table, else the first
        // choice that has it.
        let reference =
            |s: usize| -> Option<&Table> { (0..choices).find_map(|c| tables[c * 3 + s].as_ref()) };
        let mut groups: Vec<(Vec<String>, Vec<usize>)> = Vec::new();
        for s in 0..3 {
            if let Some(t) = reference(s) {
                let sig = signature(t);
                match groups.iter_mut().find(|(g, _)| *g == sig) {
                    Some((_, shapes)) => shapes.push(s),
                    None => groups.push((sig, vec![s])),
                }
            }
        }
        // A screen has one list, carousel or grid, whatever the shape: it
        // is never written twice.
        let collection = (0..3).filter_map(reference).any(|t| {
            matches!(
                t.get("kind").and_then(Value::as_str),
                Some("list" | "grid" | "carousel")
            )
        });
        if collection && groups.len() > 1 {
            let shapes: Vec<usize> = groups.iter().flat_map(|(_, s)| s.clone()).collect();
            let sig = groups[0].0.clone();
            built.lost.insert(format!(
                "a coleção `{id}` (tela de {name}) muda de forma com o formato da tela; vale a do formato {}",
                SHAPES[groups[0].1[0]].0
            ));
            groups = vec![(sig, shapes)];
        }
        for (sig, shapes) in &groups {
            let made = element(
                reads, &id, &tables, shapes, sig, vars, built, name, collection,
            );
            out.extend(made);
        }
    }
    out
}

/// An element on the shapes `shapes`, where its fields are `sig`: one
/// table with variables, or one per shape when it must be.
#[allow(clippy::too_many_arguments)]
fn element(
    reads: &Reads,
    id: &str,
    tables: &[Option<Table>],
    shapes: &[usize],
    sig: &[String],
    vars: &mut Vars<'_>,
    built: &mut Built,
    screen: &str,
    alone: bool,
) -> Vec<OutEl> {
    let choices = reads.choices.len();
    let s0 = shapes[0];
    let rep = (0..choices)
        .find_map(|c| tables[c * 3 + s0].as_ref().filter(|t| signature(t) == sig))
        .cloned()
        .expect("a shape of the group has the element");
    let rep_leaves = leaf_map(&rep);
    // The value of every field in every read: the element's own where it
    // has these fields, its shape's defaults' where a choice drops it.
    let cell = |s: usize, c: usize| -> Option<BTreeMap<String, Value>> {
        tables[c * 3 + s]
            .as_ref()
            .filter(|t| signature(t) == sig)
            .map(leaf_map)
    };
    let mut present = vec![false; 3 * choices];
    for c in 0..choices {
        for s in 0..3 {
            present[c * 3 + s] = tables[c * 3 + s].is_some();
            if shapes.contains(&s) {
                if let Some(t) = &tables[c * 3 + s] {
                    let own = signature(t);
                    if own != sig {
                        if let Some(Some((subset, choice))) = reads.choices.get(c) {
                            // The fields one has and the other lacks.
                            let odd: Vec<&str> = own
                                .iter()
                                .filter(|k| !sig.contains(k))
                                .chain(sig.iter().filter(|k| !own.contains(k)))
                                .map(String::as_str)
                                .collect();
                            built.lost.insert(format!(
                                "`{subset}` = `{choice}` muda a forma do elemento `{id}` (tela de {screen}; campos {}); fica a forma do padrão",
                                odd.join(", ")
                            ));
                        }
                    }
                }
            }
        }
    }
    let mut matrix: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (path, rep_value) in &rep_leaves {
        let mut values = Vec::with_capacity(3 * choices);
        for c in 0..choices {
            for s in 0..3 {
                // Shapes outside the group take the group's first.
                let s = if shapes.contains(&s) { s } else { s0 };
                let v = cell(s, c)
                    .and_then(|m| m.get(path).cloned())
                    .or_else(|| cell(s, 0).and_then(|m| m.get(path).cloned()))
                    .unwrap_or_else(|| rep_value.clone());
                values.push(v);
            }
        }
        matrix.insert(path.clone(), values);
    }
    // Shown only with some choices: opacity 0 with the others.
    let shown = |c: usize, s: usize| present[c * 3 + if shapes.contains(&s) { s } else { s0 }];
    if (0..choices).any(|c| shapes.iter().any(|&s| shown(c, s) != shown(0, s)))
        || shapes.iter().any(|&s| !shown(0, s))
    {
        let opacity = matrix
            .entry("opacity".into())
            .or_insert_with(|| vec![Value::Float(1.); 3 * choices]);
        for c in 0..choices {
            for s in 0..3 {
                if !shown(c, s) {
                    opacity[c * 3 + s] = Value::Float(0.);
                }
            }
        }
    }
    // Does a field change with the shape and with a choice at once?
    let crossed = matrix.values().any(|v| {
        let by_shape = shapes
            .iter()
            .any(|&s| (0..choices).any(|c| key_of(&v[c * 3 + s]) != key_of(&v[c * 3 + s0])));
        let by_choice = (1..choices).any(|c| {
            shapes
                .iter()
                .any(|&s| key_of(&v[c * 3 + s]) != key_of(&v[s]))
        });
        by_shape
            && by_choice
            && shapes
                .iter()
                .any(|&s| (1..choices).any(|c| key_of(&v[c * 3 + s]) != key_of(&v[s])))
    });
    if crossed && alone && shapes.len() > 1 {
        built.lost.insert(format!(
            "a coleção `{id}` (tela de {screen}) muda com o formato e com uma opção ao mesmo tempo: com a opção escolhida, vale a medida do formato 4:3"
        ));
    }
    if crossed && shapes.len() > 1 && !alone {
        built.split += 1;
        let mut out = Vec::new();
        for &s in shapes {
            let mut one = element(reads, id, tables, &[s], sig, vars, built, screen, true);
            for e in &mut one {
                e.id = format!("{id}-{}", SHAPES[s].0);
            }
            out.extend(one);
        }
        // The first keeps the plain id, for `base` and the details.
        if let Some(first) = out.first_mut() {
            first.id = id.to_owned();
        }
        return out;
    }
    let mut t = Value::Table(rep.clone());
    if let Value::Table(table) = &mut t {
        if matrix.contains_key("opacity") && !table.contains_key("opacity") {
            table.insert("opacity".into(), Value::Float(1.));
        }
    }
    for (path, values) in &matrix {
        let distinct: BTreeSet<String> = values.iter().map(key_of).collect();
        if distinct.len() <= 1 {
            set_leaf(&mut t, path, values[0].clone());
            continue;
        }
        let hint = format!("{id}_{}", path.replace(['.', '['], "_").replace(']', ""));
        let name = vars.name(values.clone(), &hint);
        set_leaf(&mut t, path, Value::String(format!("${name}")));
    }
    let Value::Table(mut t) = t else {
        unreachable!()
    };
    if shapes.len() < 3 {
        let mut when = t
            .get("when")
            .and_then(Value::as_table)
            .cloned()
            .unwrap_or_default();
        when.insert(
            "aspect".into(),
            Value::Array(
                shapes
                    .iter()
                    .map(|s| Value::String(SHAPES[*s].0.into()))
                    .collect(),
            ),
        );
        t.insert("when".into(), Value::Table(when));
    }
    let id = if shapes.len() < 3 && shapes[0] != 0 && !alone {
        format!("{id}-{}", SHAPES[shapes[0]].0)
    } else {
        id.to_owned()
    };
    vec![OutEl { id, t }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_names_read_as_words() {
        assert_eq!(readable("colorScheme", false), "Color scheme");
        assert_eq!(readable("fontSize", true), "Tamanho da fonte");
        assert_eq!(readable("x-large", true), "Muito grande");
        assert_eq!(readable("medium", false), "Medium");
        assert_eq!(readable("[Capsule] Dark", false), "[Capsule] Dark");
        assert_eq!(readable("dark-original", false), "Dark original");
    }

    #[test]
    fn leaves_are_set_by_path() {
        let mut t: Value = toml::from_str::<Table>("a = { b = [1, { c = 2 }] }")
            .unwrap()
            .into();
        set_leaf(&mut t, "a.b[1].c", Value::Integer(5));
        set_leaf(&mut t, "a.b[0]", Value::Integer(4));
        assert_eq!(t.to_string().replace(" ", ""), "{a={b=[4,{c=5}]}}");
    }

    #[test]
    fn lists_pad_and_defaults_fill_in() {
        let a: Table =
            toml::from_str("kind = \"image\"\nsrc = [\"x\", \"y\"]\nfit = \"cover\"").unwrap();
        let b: Table = toml::from_str("kind = \"image\"\nsrc = \"x\"").unwrap();
        let mut t = vec![Some(a), Some(b)];
        normalize(&mut t);
        assert_eq!(
            signature(t[0].as_ref().unwrap()),
            signature(t[1].as_ref().unwrap())
        );
        assert_eq!(t[1].as_ref().unwrap()["fit"].as_str(), Some("contain"));
    }
}

/// Where a variable is written first: a view, its games (else systems)
/// screen, an element and its field.
pub fn var_place(built: &Built, var: &str) -> Option<(String, bool, String, String)> {
    let want = format!("${var}");
    for v in &built.views {
        for (games, els) in [(true, &v.games), (false, &v.systems)] {
            for e in els {
                if let Some((path, _)) = leaf_map(&e.t)
                    .into_iter()
                    .find(|(_, x)| x.as_str() == Some(want.as_str()))
                {
                    return Some((v.id.clone(), games, e.id.clone(), path));
                }
            }
        }
    }
    None
}

/// The value of an element's field in a read.
pub fn value_at(
    m: &Model,
    (view, games, id, path): &(String, bool, String, String),
) -> Option<Value> {
    let v = m.views.iter().find(|v| v.id == *view)?;
    let els = if *games { &v.games } else { &v.systems };
    let e = els.iter().find(|e| e.id == *id)?;
    leaf_map(&e.t).get(path).cloned()
}

/// Pairs of choices of two options that set the same variables, read
/// together (`read` with both picked, on the classic screen): each pair's
/// values go to the first option's choice as `with` the other's. The
/// choices that set those variables alike are read once.
pub fn combos(
    built: &mut Built,
    mut read: impl FnMut(&[(String, String)]) -> Option<Model>,
    notes: &mut BTreeSet<String>,
) {
    let conflicts = built.conflicts.clone();
    if conflicts.is_empty() {
        return;
    }
    let places: BTreeMap<String, (String, bool, String, String)> = conflicts
        .keys()
        .filter_map(|v| var_place(built, v).map(|p| (v.clone(), p)))
        .collect();
    let options: Vec<(String, String, Vec<(String, Vec<(String, Value)>)>)> = built
        .options
        .iter()
        .map(|o| {
            (
                o.id.clone(),
                o.subset.clone(),
                o.choices
                    .iter()
                    .map(|(id, _, set)| (id.clone(), set.clone()))
                    .collect(),
            )
        })
        .collect();
    // An option's choices (but its default) grouped by what they set of `vars`.
    let groups = |choices: &[(String, Vec<(String, Value)>)], vars: &[String]| {
        let mut g: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, set) in choices.iter().skip(1) {
            let key = vars
                .iter()
                .map(|v| {
                    set.iter()
                        .find(|(n, _)| n == v)
                        .map_or_else(String::new, |(_, x)| key_of(x))
                })
                .collect::<Vec<_>>()
                .join("\u{1}");
            g.entry(key).or_default().push(id.clone());
        }
        g.into_values().collect::<Vec<_>>()
    };
    let mut made = 0;
    for (i, (a_id, a_sub, a_choices)) in options.iter().enumerate() {
        for (b_id, b_sub, b_choices) in options.iter().skip(i + 1) {
            let vars: Vec<String> = conflicts
                .iter()
                .filter(|(v, subs)| {
                    subs.contains(a_sub) && subs.contains(b_sub) && places.contains_key(*v)
                })
                .map(|(v, _)| v.clone())
                .collect();
            if vars.is_empty() {
                continue;
            }
            for ga in groups(a_choices, &vars) {
                for gb in groups(b_choices, &vars) {
                    let (ra, rb) = (&ga[0], &gb[0]);
                    let (Some(ea), Some(eb)) =
                        (built.es_choice(a_id, ra), built.es_choice(b_id, rb))
                    else {
                        continue;
                    };
                    let Some(m) = read(&[(a_sub.clone(), ea), (b_sub.clone(), eb)]) else {
                        continue;
                    };
                    let set: Vec<(String, Value)> = vars
                        .iter()
                        .filter_map(|v| Some((v.clone(), value_at(&m, places.get(v)?)?)))
                        .collect();
                    if set.is_empty() {
                        continue;
                    }
                    for a in &ga {
                        for b in &gb {
                            built
                                .with
                                .entry((a_id.clone(), a.clone()))
                                .or_default()
                                .push((b_id.clone(), b.clone(), set.clone()));
                            made += 1;
                        }
                    }
                }
            }
        }
    }
    if made > 0 {
        notes.insert(format!(
            "{made} pares de escolhas de opções diferentes que mudam os mesmos valores: lidos juntos (`with`)"
        ));
    }
}
