//! A converted theme made ready for the theme store (`--store`): only the
//! files its TOML names, every picture no larger than a 1024x768 screen
//! draws it (the launcher decodes at most one and a half times the screen),
//! recompressed, and its clips re-encoded small or, past the clip budget,
//! left out for the stills the screens already have. A theme that keeps a
//! clip asks for the launcher whose store installs clips (0.6.1).
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use toml::Value;

/// The largest screen the launcher draws (1024x768): no picture needs to
/// be larger than to cover it.
pub const SCREEN: (f32, f32) = (1024., 768.);
/// Room over the box a picture is drawn in: a focused item grows, a
/// picture may be cut to cover.
const MARGIN: f32 = 1.25;
/// The theme's clips together, re-encoded; past it they are left out.
pub const CLIP_BUDGET: u64 = 10 << 20;
/// One clip, as the store keeps it (the launcher's `CLIP_LIMIT`).
pub const CLIP_LIMIT: u64 = 8 << 20;
/// Files every theme keeps, named or not.
const KEPT: &[&str] = &["theme.toml", "CONVERSAO.md", "preview.png"];
/// Folders the launcher reads by itself (`system.logo`, `system.image`...).
const READ_BY_NAME: &[&str] = &[
    "logos/",
    "systems/",
    "videos/",
    "backgrounds/",
    "sounds/",
    "original/",
    "parts/",
    "screenshots/",
    // ES-DE's help and status pictures and font, named by folder.
    "_esde/",
];

/// Every row of `systems` gets a picture in each per-system folder the
/// theme draws (`arts/${system}.jpg`): the theme's own by its id; else a
/// copy of the theme's under another name it goes by; else one made in
/// the theme's style: the folder's default picture (or its average color,
/// or nothing for logos), the row's name over it in the theme's font.
/// The pictures copied and made.
fn fill(
    out: &Path,
    written: &[(String, String)],
    drawn: &[(String, Option<(f32, f32)>)],
    systems: &Systems,
) -> (usize, usize) {
    // Per-system folders: (dir, prefix, suffix without extension) and
    // the extensions the theme names there.
    let mut groups: std::collections::BTreeMap<(String, String, String), Vec<String>> =
        Default::default();
    for (pattern, _) in drawn {
        let Some(start) = pattern.find("${system}") else {
            continue;
        };
        let (before, after) = (&pattern[..start], &pattern[start + 9..]);
        let Some((stem_after, ext)) = after.rsplit_once('.') else {
            continue;
        };
        if before.contains("${") || after.contains("${") || ext.contains('/') {
            continue;
        }
        let (dir, prefix) = before.rsplit_once('/').unwrap_or(("", before));
        let exts = groups
            .entry((dir.to_owned(), prefix.to_owned(), stem_after.to_owned()))
            .or_default();
        if !exts.contains(&ext.to_lowercase()) {
            exts.push(ext.to_lowercase());
        }
    }
    let font = theme_font(out, written);
    // ES-DE's picture for a system without a logo, when the theme names a
    // fixed one after the logo (Adroit's "EMULATORS" in Akrobat): the
    // extras get their names the same way, in capitals.
    let text_sample: Option<PathBuf> = written.iter().find_map(|(_, t)| {
        let at = t.find("\"system.logo\", \"")? + "\"system.logo\", \"".len();
        let path = &t[at..at + t[at..].find('"')?];
        (!path.contains("${"))
            .then(|| out.join(path))
            .filter(|p| p.is_file())
    });
    let colors = own_colors(out, systems);
    let (mut copied, mut made) = (0, 0);
    // The folders, to find a folder's siblings: one per color scheme
    // (Canvas's `logo/dark`, `logo/light`...).
    let dirs: Vec<String> = groups.keys().map(|(d, ..)| d.clone()).collect();
    let parent = |d: &str| d.rsplit_once('/').map_or("", |(p, _)| p).to_owned();
    // A theme whose options pick its folders (Canvas's schemes): its marks
    // go on one neutral card in every folder, never another picture.
    let schemes = dirs.iter().any(|d| {
        written
            .iter()
            .any(|(f, t)| f.ends_with("options.toml") && t.contains(&format!("\"{d}/")))
    });
    for ((dir, prefix, suffix), exts) in groups {
        let per_scheme = dirs
            .iter()
            .any(|d| *d != dir && parent(d) == parent(&dir) && !parent(&dir).is_empty());
        // A folder an option picks (a color scheme's own pictures): a row
        // it lacks never takes another scheme's; Douglas's marks where he
        // gave one, else the theme's text (as ES-DE writes the name).
        let optioned = written
            .iter()
            .any(|(f, t)| f.ends_with("options.toml") && t.contains(&format!("\"{dir}/")));
        let folder = out.join(&dir);
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        // The stems present, by extension.
        let mut have: std::collections::BTreeMap<String, PathBuf> = Default::default();
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some((stem, ext)) = name.rsplit_once('.') else {
                continue;
            };
            if !exts.contains(&ext.to_lowercase()) {
                continue;
            }
            if let Some(id) = stem
                .strip_prefix(prefix.as_str())
                .and_then(|s| s.strip_suffix(suffix.as_str()))
            {
                have.insert(id.to_lowercase(), e.path());
            }
        }
        if have.is_empty() {
            continue;
        }
        let base = ["_default", "default", "_fallback", "fallback"]
            .iter()
            .find_map(|d| have.get(*d).cloned());
        let samples: Vec<&Path> = have
            .iter()
            .filter(|(id, _)| !id.starts_with('_') && !id.contains("default"))
            .map(|(_, p)| p.as_path())
            .take(6)
            .collect();
        let look = Look::of(base.as_deref(), &samples);
        // Drawings of the devices (a controllers folder, or the logos
        // copied from one), not of their names.
        let drawings = controllers(&dir)
            || samples.first().is_some_and(|p| {
                std::fs::read(p).is_ok_and(|bytes| {
                    files(out).iter().any(|(rel, q)| {
                        controllers(rel.rsplit_once('/').map_or("", |(d, _)| d))
                            && q.metadata().is_ok_and(|m| m.len() == bytes.len() as u64)
                            && std::fs::read(q).is_ok_and(|b| b == bytes)
                    })
                })
            });
        for row in &systems.rows {
            if have.contains_key(&row.id) {
                continue;
            }
            let ext_of = |p: &Path| {
                p.extension()
                    .map_or("png".into(), |e| e.to_string_lossy().to_lowercase())
            };
            if let Some(from) = row.aliases.iter().find_map(|a| have.get(a)) {
                let to = folder.join(format!("{prefix}{}{suffix}.{}", row.id, ext_of(from)));
                if std::fs::copy(from, &to).is_ok() {
                    copied += 1;
                }
                continue;
            }
            let ext = exts[0].clone();
            let to = folder.join(format!("{prefix}{}{suffix}.{ext}", row.id));
            let rel = to
                .strip_prefix(out)
                .map(|r| r.to_string_lossy().into_owned())
                .unwrap_or_default();
            let size = cap(drawn, &rel);
            let icon = match row.id.as_str() {
                "itchio" => Some(ITCHIO),
                "music" | "mplayer" => Some(MUSIC),
                "tools" => Some(TOOLS),
                // The Modules row, and a module's app without a mark of
                // its own.
                "modules" | "desempenho" => Some(MODULES),
                "moonlight" => Some(MOONLIGHT),
                _ => None,
            };
            // On transparency over the row's own color (given below): the
            // ink that reads on it.
            let mut look = look.clone();
            if let (true, Some(c)) = (look.clear, colors.get(&row.id)) {
                look.light = luminance(c) > 0.6;
                look.ink = None;
            }
            // A drawing of the device (a controller): where the original
            // has none, ES-DE shows nothing, and so does the theme. Arch R's
            // own rows (itch.io, Modules, a module's app) get Douglas's mark
            // alone, white on nothing, drawn as the theme draws its
            // drawings (its tint); the systems ES-DE also has keep the
            // theme's fallback.
            // The same drawings with each system's name under them (Atelier's
            // Names variants).
            let named_drawings = {
                let d = dir.to_lowercase();
                d.contains("controller") && d.contains("name")
            };
            if drawings || named_drawings {
                let ours = matches!(row.id.as_str(), "itchio" | "modules" | "desempenho");
                if let (true, true, Some([_, white]), Some(font)) =
                    (ours, ext == "svg", icon, font.as_deref())
                {
                    let (sw, sh) = look.shape;
                    let k = 2. * (size.0 as f32 / sw).min(size.1 as f32 / sh);
                    let (w, h) = (
                        (sw * k).round().max(16.) as u32,
                        (sh * k).round().max(16.) as u32,
                    );
                    // As the theme's drawings: a line of their width (about
                    // 1/400 of the picture), as large as they are; with the
                    // name under it where they have theirs.
                    let (label, fit, lines) = if named_drawings {
                        (name_of(row), (0.9, 0.92, 0.5), 13.)
                    } else {
                        ("", (0.9, 0.9, 0.5), 2.6)
                    };
                    if let Some(svg) = crate::vector::card_sized(
                        label,
                        Some(white),
                        font,
                        (w, h),
                        fit,
                        "#FFFFFF",
                        None,
                        (Some(0.0025), lines),
                    ) {
                        if std::fs::write(&to, &svg).is_ok() {
                            made += 1;
                        }
                        // `logos/` copied from this folder (the carousel's
                        // `system.logo`): the same there.
                        let logos = out.join("logos");
                        let mirror = dir != "logos"
                            && samples.first().is_some_and(|p| {
                                p.file_name().is_some_and(|n| {
                                    let twin = logos.join(n);
                                    twin.metadata().ok().map(|m| m.len())
                                        == p.metadata().ok().map(|m| m.len())
                                })
                            });
                        let twin = logos.join(format!("{}.svg", row.id));
                        if mirror && !twin.exists() && std::fs::write(&twin, &svg).is_ok() {
                            made += 1;
                        }
                    }
                }
                continue;
            }
            // Logos on transparency in many colors, or one folder of them
            // per color scheme (no ink of their own): no color of ours
            // reads on every scheme's ground; the launcher
            // writes the name in the theme's text color, as ES-DE does
            // for a system without a logo.
            if optioned && (icon.is_none() || row.id == "moonlight") {
                continue;
            }
            if !optioned
                && look.clear
                && look.ink.is_none()
                && (look.colorful || per_scheme)
                && !colors.contains_key(&row.id)
            {
                continue;
            }
            // Douglas's marks in a theme of schemes: on the same neutral card
            // in every folder (the folder's shape and corners, no picture of
            // another system under it, no tint of its own), white.
            // (Logos on transparency keep theirs: the mark and name alone,
            // as the theme's fallback text; Adroit's.)
            // The default scheme's folder becomes `logos/` (the launcher's
            // own), not named by an option: the same cards there.
            if schemes && (optioned || (dir == "logos" && text_sample.is_none())) {
                // Its cards' outline (rounded corners and margin) stays; a
                // card with a caption takes its frame instead (`frame`).
                let mask = look
                    .mask
                    .take()
                    .filter(|_| look.frame.is_none() && !look.clear);
                look.clear = false;
                look.base = None;
                look.mask = mask;
                look.color = "3A3A3A".into();
                look.light = false;
                look.ink = None;
            }
            // An ES-DE theme of loose logos whose systems show their name
            // when the logo is missing (Artflix's MUSIC PLAYER, TOOLS): no
            // made picture; the launcher writes the name in the theme's
            // style, as ES-DE does.
            let esde = written.iter().any(|(_, t)| t.contains("\"_esde/"));
            if esde && !schemes && text_sample.is_none() && dir == "logos" && look.clear {
                continue;
            }
            if let (Some(sample), true) = (&text_sample, dir == "logos") {
                let name = if row.id == "moonlight" {
                    "Moonlight"
                } else {
                    row.name.as_str()
                };
                let to = folder.join(format!("{prefix}{}{suffix}.png", row.id));
                if text_logo(&to, name, sample) {
                    made += 1;
                }
                continue;
            }
            // Moonlight by its short name, as its mark says it.
            let name = if row.id == "moonlight" {
                "Moonlight"
            } else {
                row.name.as_str()
            };
            if made_in_style(&to, (name, icon), &look, size, font.as_deref()) {
                made += 1;
            }
        }
    }
    (copied, made)
}

/// The name a made picture writes for `row`.
fn name_of(row: &Row) -> &str {
    if row.id == "moonlight" {
        "Moonlight"
    } else {
        row.name.as_str()
    }
}

/// A folder of drawings of the devices (not of their names).
fn controllers(dir: &str) -> bool {
    let dir = dir.to_lowercase();
    dir.contains("controller") && !dir.contains("name")
}

/// Where a made picture's piece goes: the share of each side it may
/// fill, and the height its middle sits at.
fn place(wide: bool, mark: bool, big: bool) -> (f32, f32, f32) {
    match (wide, mark, big) {
        (_, _, true) => (0.5, 0.32, 0.3),
        (true, _, _) => (0.85, 0.70, 0.5),
        (false, true, _) => (0.80, 0.75, 0.5),
        // A name alone on a card: one line, not a poster.
        (false, false, _) => (0.80, 0.30, 0.5),
    }
}

/// Luminance (0 to 1) of a `#RRGGBB[AA]` color.
fn luminance(color: &str) -> f32 {
    let hex = color.trim_start_matches('#');
    let c = |k: usize| {
        hex.get(k..k + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .map_or(0.2, |v| f32::from(v) / 255.)
    };
    0.2126 * c(0) + 0.7152 * c(2) + 0.0722 * c(4)
}

/// A theme with its own variables per system (`[system.<id>.vars]`)
/// with a color most systems set, like Colorful's panel) gives one to the
/// rows it has none for: the one of a name the row shares, else one of
/// its own colors, picked by the row's id. Written to
/// `parts/systems-archr.toml`, included by theme.toml. The row's color
/// (the first such variable), by id.
fn own_colors(out: &Path, systems: &Systems) -> std::collections::BTreeMap<String, String> {
    use std::collections::BTreeMap;
    let mut found: BTreeMap<String, toml::Table> = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(out.join("theme.toml")) else {
        return BTreeMap::new();
    };
    let Ok(root) = toml::from_str::<toml::Table>(&text) else {
        return BTreeMap::new();
    };
    let mut tables = vec![root.clone()];
    for inc in root
        .get("include")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
    {
        if let Some(t) = crate::es::contained(out, inc)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        {
            tables.push(t);
        }
    }
    for t in &tables {
        for (id, sys) in t
            .get("system")
            .and_then(|v| v.as_table())
            .into_iter()
            .flatten()
        {
            if let Some(vars) = sys.get("vars").and_then(|v| v.as_table()) {
                found.entry(id.clone()).or_default().extend(vars.clone());
            }
        }
    }
    let is_color = |v: &toml::Value| {
        v.as_str().is_some_and(|s| {
            let h = s.trim_start_matches('#');
            s.starts_with('#')
                && matches!(h.len(), 6 | 8)
                && h.chars().all(|c| c.is_ascii_hexdigit())
        })
    };
    // A row the theme knows under a name it shares (`pico8` for
    // `pico-8`) takes all its variables, as ES-DE reads them; one it does
    // not know keeps the theme's defaults, as in ES-DE.
    let mut given = BTreeMap::new();
    let mut part = String::from(
        "# The rows of ArcherOS the theme knows under another name: its variables of that name.\n",
    );
    for row in &systems.rows {
        if found.contains_key(&row.id) {
            continue;
        }
        let Some(shared) = row.aliases.iter().find_map(|a| found.get(a)) else {
            continue;
        };
        if let Some(c) = shared
            .values()
            .find(|v| is_color(v))
            .and_then(|v| v.as_str())
        {
            given.insert(row.id.clone(), c.to_owned());
        }
        let lines: Vec<String> = shared
            .iter()
            .map(|(k, v)| format!("{} = {v}", toml::Value::String(k.clone())))
            .collect();
        part.push_str(&format!(
            "\n[system.{}.vars]\n{}\n",
            toml::Value::String(row.id.clone()),
            lines.join("\n")
        ));
    }
    if given.is_empty() {
        return given;
    }
    let name = "parts/systems-archr.toml";
    let Some(at) = text.find("include = [") else {
        return BTreeMap::new();
    };
    let Some(end) = text[at..].find(']').map(|e| at + e) else {
        return BTreeMap::new();
    };
    let text = format!("{}, \"{name}\"{}", &text[..end], &text[end..]);
    if std::fs::write(out.join(name), part).is_err()
        || std::fs::write(out.join("theme.toml"), text).is_err()
    {
        return BTreeMap::new();
    }
    given
}

/// itch.io's official mark (static.itch.io, "textless"), black and white:
/// the itch.io app's picture in a theme that has none. itch.io logo
/// © itch corp.
const ITCHIO: [&str; 2] = [
    include_str!("../assets/itchio-black.svg"),
    include_str!("../assets/itchio-white.svg"),
];

/// The Music Player's mark (play-circle icon: SVG Repo), black and
/// white.
const MUSIC: [&str; 2] = [
    include_str!("../assets/music-black.svg"),
    include_str!("../assets/music-white.svg"),
];

/// The Tools row's mark (tools icon: SVG Repo), black and white.
const TOOLS: [&str; 2] = [
    include_str!("../assets/tools-black.svg"),
    include_str!("../assets/tools-white.svg"),
];

/// Moonlight's mark: a crescent moon (drawn for Arch R), black and white.
const MOONLIGHT: [&str; 2] = [
    include_str!("../assets/moonlight-black.svg"),
    include_str!("../assets/moonlight-white.svg"),
];

/// The Modules row's mark (modules icon: SVG Repo), black and white.
const MODULES: [&str; 2] = [
    include_str!("../assets/modules-black.svg"),
    include_str!("../assets/modules-white.svg"),
];

/// The theme's font: `font` in theme.toml, else the first one it carries.
fn theme_font(out: &Path, written: &[(String, String)]) -> Option<PathBuf> {
    let named = written
        .iter()
        .find(|(f, _)| f == "theme.toml")
        .and_then(|(_, t)| {
            let t: toml::Table = toml::from_str(t).ok()?;
            Some(t.get("font")?.as_str()?.to_owned())
        });
    if let Some(p) = named
        .and_then(|f| crate::es::contained(out, &f))
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    files(out).into_iter().map(|(_, p)| p).find(|p| {
        let l = p.to_string_lossy().to_lowercase();
        l.ends_with(".ttf") || l.ends_with(".otf")
    })
}

/// What the pictures of a per-system folder look like, from a few of
/// them (never its default): on transparency (logos, console cut-outs) and
/// light or dark; else the ground a made picture takes, the folder's
/// default or its average color; and their shape.
#[derive(Clone)]
struct Look {
    clear: bool,
    base: Option<PathBuf>,
    color: String,
    /// The ground (or, on transparency, the pictures) is light: the ink is
    /// dark.
    light: bool,
    shape: (f32, f32),
    /// A picture of the folder whose outline (rounded corners, margin) the
    /// made ones take.
    mask: Option<PathBuf>,
    /// The logos' own color, when they all share one (Cathode's red):
    /// the ink on transparency.
    ink: Option<String>,
    /// Logos on transparency in many colors (Canvas's): no ink of ours
    /// reads on every ground they are drawn on.
    colorful: bool,
    /// Cards with a caption under them (Canvas's art): a sample and where
    /// its framed part ends (a fraction of its height).
    frame: Option<(PathBuf, f32)>,
}
impl Look {
    fn of(base: Option<&Path>, samples: &[&Path]) -> Self {
        let probe = |path: &Path, ops: &[&str]| -> Option<String> {
            let o = Command::new("magick")
                .args(["-background", "none"])
                .arg(path)
                .args(ops)
                .stderr(Stdio::null())
                .output()
                .ok()?;
            o.status
                .success()
                .then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        };
        let num = |path: &Path, ops: &[&str]| probe(path, ops).and_then(|v| v.parse::<f32>().ok());
        let mean = |vals: Vec<f32>| vals.iter().sum::<f32>() / vals.len().max(1) as f32;
        let edges: Vec<f32> = samples
            .iter()
            .filter_map(|p| {
                num(
                    p,
                    &[
                        "-resize",
                        "64x64!",
                        // A picture with no alpha channel reads 0.
                        "-alpha",
                        "set",
                        "-format",
                        // How much of it is opaque: a card (rounded, or
                        // with a margin) mostly, a logo little.
                        "%[fx:mean.a]",
                        "info:",
                    ],
                )
            })
            .collect();
        // Cards share one size; logos (opaque as they may be when cut
        // close) each have their own.
        let sizes: Vec<(f32, f32)> = samples
            .iter()
            .filter_map(|p| probe(p, &["-format", "%w %h", "info:"]))
            .filter_map(|t| {
                let mut it = t.split_whitespace().map(|n| n.parse::<f32>().ok());
                Some((it.next()??, it.next()??))
            })
            .collect();
        let same = sizes
            .windows(2)
            .all(|w| (w[0].0 / w[0].1 - w[1].0 / w[1].1).abs() < 0.03 * (w[0].0 / w[0].1));
        let clear = !edges.is_empty() && (mean(edges) < 0.6 || !same);
        // Brightness of the pictures' own pixels: over black and over
        // white, their clear part tells itself apart.
        let bright: Vec<f32> = samples
            .iter()
            .filter_map(|p| {
                let over = |g: &str| {
                    num(
                        p,
                        &[
                            "-background",
                            g,
                            "-flatten",
                            "-colorspace",
                            "Gray",
                            "-resize",
                            "1x1!",
                            "-format",
                            "%[fx:p{0,0}.r]",
                            "info:",
                        ],
                    )
                };
                let (b, w) = (over("black")?, over("white")?);
                let shown = (1. - (w - b)).max(0.05);
                Some((b / shown).clamp(0., 1.))
            })
            .collect();
        let shape = samples
            .first()
            .copied()
            .or(base)
            .and_then(|p| probe(p, &["-format", "%w %h", "info:"]))
            .and_then(|t| {
                let mut it = t.split_whitespace().map(|n| n.parse::<f32>().ok());
                Some((it.next()??, it.next()??))
            })
            .unwrap_or((4., 3.));
        // Each picture's color where it is drawn (its pixels over black,
        // over its coverage).
        let hues: Vec<[f32; 3]> = samples
            .iter()
            .filter_map(|p| {
                let a = num(
                    p,
                    &[
                        "-alpha",
                        "set",
                        "-resize",
                        "64x64!",
                        "-format",
                        "%[fx:mean.a]",
                        "info:",
                    ],
                )?;
                let t = probe(
                    p,
                    &[
                        "-resize",
                        "64x64!",
                        "-background",
                        "black",
                        "-flatten",
                        "-format",
                        "%[fx:mean.r] %[fx:mean.g] %[fx:mean.b]",
                        "info:",
                    ],
                )?;
                let v: Vec<f32> = t
                    .split_whitespace()
                    .filter_map(|n| n.parse().ok())
                    .collect();
                let [r, g, b] = v[..] else { return None };
                (a > 0.01).then(|| [r, g, b].map(|c| (c / a).min(1.)))
            })
            .collect();
        let colorful = hues.len() >= 2 && {
            let n = hues.len() as f32;
            let avg = [0, 1, 2].map(|k| hues.iter().map(|h| h[k]).sum::<f32>() / n);
            hues.iter()
                .map(|h| (0..3).map(|k| (h[k] - avg[k]).abs()).fold(0., f32::max))
                .fold(0., f32::max)
                >= 0.35
        };
        if clear {
            // One color they all share, strong enough to read: the ink.
            let ink = (hues.len() >= 2)
                .then(|| {
                    let n = hues.len() as f32;
                    let avg = [0, 1, 2].map(|k| hues.iter().map(|h| h[k]).sum::<f32>() / n);
                    let apart = hues
                        .iter()
                        .map(|h| (0..3).map(|k| (h[k] - avg[k]).abs()).fold(0., f32::max))
                        .fold(0., f32::max);
                    let (hi, lo) = (
                        avg.iter().copied().fold(0., f32::max),
                        avg.iter().copied().fold(1., f32::min),
                    );
                    (apart < 0.2 && hi - lo > 0.3 && hi > 0.4).then(|| {
                        format!(
                            "#{:02X}{:02X}{:02X}",
                            (avg[0] * 255.) as u8,
                            (avg[1] * 255.) as u8,
                            (avg[2] * 255.) as u8
                        )
                    })
                })
                .flatten();
            // Logos keep their own tone: light ink, unless the logos are dark
            // (drawn for a light ground); colored ones sit on dark grounds.
            return Self {
                clear,
                base: None,
                color: String::new(),
                light: mean(bright) <= 0.3,
                shape,
                mask: None,
                ink,
                colorful,
                frame: None,
            };
        }
        // The default picture is the ground when it is a picture of its
        // own (opaque at the edges); a clear one (an icon) is not.
        let edge = |p: &Path| {
            num(
                p,
                &[
                    "-resize",
                    "64x64!",
                    "-alpha",
                    "set",
                    "-format",
                    "%[fx:mean.a]",
                    "info:",
                ],
            )
        };
        let base = base.filter(|b| edge(b).is_some_and(|a| a >= 0.6));
        // Otherwise the average color of the first opaque picture.
        let color = samples
            .iter()
            .filter(|p| edge(p).is_some_and(|a| a >= 0.6))
            .find_map(|p| {
                probe(
                    p,
                    &[
                        "-background",
                        "black",
                        "-flatten",
                        "-resize",
                        "1x1!",
                        "-format",
                        "%[hex:p{0,0}]",
                        "info:",
                    ],
                )
            })
            .unwrap_or_else(|| "303030".into());
        let color: String = color.chars().take(6).collect();
        let ground = match base {
            Some(b) => num(
                b,
                &[
                    "-background",
                    "black",
                    "-flatten",
                    "-colorspace",
                    "Gray",
                    "-resize",
                    "1x1!",
                    "-format",
                    "%[fx:p{0,0}.r]",
                    "info:",
                ],
            )
            .unwrap_or(0.),
            None => {
                let c = |k: usize| {
                    u8::from_str_radix(color.get(k..k + 2).unwrap_or("30"), 16).unwrap_or(48) as f32
                        / 255.
                };
                0.2126 * c(0) + 0.7152 * c(2) + 0.0722 * c(4)
            }
        };
        Self {
            clear,
            base: base.map(Path::to_path_buf),
            color,
            light: ground > 0.6,
            shape,
            mask: samples
                .iter()
                .find(|p| edge(p).is_some_and(|a| a >= 0.6))
                .map(|p| p.to_path_buf()),
            ink: None,
            colorful: false,
            frame: samples
                .first()
                .and_then(|p| frame_end(p).map(|f| (p.to_path_buf(), f))),
        }
    }
}

/// `name` in capitals as the theme's fallback picture `sample` writes its
/// own (ES-DE's Akrobat, bold, white), its letters as tall in the picture.
fn text_logo(to: &Path, name: &str, sample: &Path) -> bool {
    let probe = |args: &[&str]| -> Option<(f32, f32)> {
        let o = Command::new("magick")
            .args(["-background", "none"])
            .arg(sample)
            .args(args)
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let t = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        let (w, h) = t.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    };
    let Some((sw, sh)) = probe(&["-format", "%wx%h", "info:"]) else {
        return false;
    };
    let Some((_, ih)) = probe(&["-trim", "-format", "%wx%h", "info:"]) else {
        return false;
    };
    let ratio = (ih / sh.max(1.)).clamp(0.2, 1.);
    let font = to.with_extension("akrobat.ttf");
    if std::fs::write(&font, include_bytes!("../assets/esde/Akrobat-Bold.ttf")).is_err() {
        return false;
    }
    // The capitals' band (an "H" in the same font and size) sets the
    // height: accents never make a name's letters smaller.
    let cap = Command::new("magick")
        .args([
            "-density",
            "72",
            "-background",
            "none",
            "-fill",
            "white",
            "-font",
        ])
        .arg(&font)
        // The sample's own word (its file's name), else an "H": its ink's
        // band matches the sample's exactly, overshoots and all.
        .args(["-pointsize", "200"])
        .arg(format!(
            "label:{}",
            sample
                .file_stem()
                .map(|w| w.to_string_lossy().to_uppercase())
                .filter(|w| w.chars().all(|c| c.is_ascii_alphanumeric()))
                .unwrap_or_else(|| "H".into())
        ))
        .args(["-trim", "-format", "%h %Y", "info:"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .and_then(|o| {
            let t = String::from_utf8_lossy(&o.stdout).to_string();
            let mut it = t
                .split_whitespace()
                .map(|n| n.trim_start_matches('+').parse::<f32>().ok());
            Some((it.next()??, it.next()??))
        });
    let Some((cap_h, cap_y)) = cap else {
        let _ = std::fs::remove_file(&font);
        return false;
    };
    // The sample's own word (its file's name, "emulators") in this font:
    // how much wider the sample sets its letters.
    let word = sample
        .file_stem()
        .map(|w| w.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    let ours = Command::new("magick")
        .args([
            "-density",
            "72",
            "-background",
            "none",
            "-fill",
            "white",
            "-font",
        ])
        .arg(&font)
        .args(["-pointsize", "200", &format!("label:{word}"), "-trim"])
        .args(["-format", "%wx%h", "info:"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .and_then(|o| {
            let t = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            let (w, h) = t.split_once('x')?;
            Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
        });
    let inked = probe(&["-trim", "-format", "%wx%h", "info:"]);
    let xscale = match (ours, inked) {
        (Some((ow, oh)), Some((iw, ih))) if ow > 0. && ih > 0. => {
            let k = (iw / ih) / (ow / oh);
            if (0.7..=1.6).contains(&k) {
                k
            } else {
                1.
            }
        }
        _ => 1.,
    };
    let tall = (cap_h / ratio).round();
    let top = (cap_y - (tall - cap_h) / 2.).round().max(0.);
    let wide_min = (tall * sw / sh.max(1.)).round();
    let ok = Command::new("magick")
        .args([
            "-density",
            "72",
            "-background",
            "none",
            "-fill",
            "white",
            "-font",
        ])
        .arg(&font)
        .args(["-pointsize", "200"])
        .arg(format!("label:{}", name.to_uppercase()))
        // As wide as the sample sets its letters (Adroit stretched them).
        .args(["-resize", &format!("{:.2}%x100%!", xscale * 100.)])
        // The letters' line cut to the capitals' band, sides trimmed.
        .args(["-crop", &format!("0x{tall}+0+{top}"), "+repage"])
        .args(["-define", "trim:edges=east,west", "-trim", "+repage"])
        .args(["-gravity", "center", "-background", "none"])
        // At least as wide as the sample at this height: a short name is
        // never fitted larger than the sample's letters.
        .args(["-extent", &format!("%[fx:max(w,{wide_min})]x{tall}")])
        .arg(to)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let _ = std::fs::remove_file(&font);
    ok
}

/// Where a card's frame ends when a caption sits under it, apart: the
/// first clear row (under 2 % covered) in the lower half followed by ink
/// again. None for a card without one.
fn frame_end(path: &Path) -> Option<f32> {
    let o = Command::new("magick")
        .arg(path)
        .args(["-alpha", "extract", "-resize", "1x100!", "txt:-"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let rows: Vec<f32> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| {
            let (_, rest) = l.split_once(": (")?;
            rest.split(|c| c == ',' || c == ')')
                .next()?
                .trim()
                .parse::<f32>()
                .ok()
        })
        .map(|v| if v > 1. { v / 255. } else { v })
        .collect();
    if rows.len() < 100 {
        return None;
    }
    let gap = (50..95).find(|&y| rows[y] < 0.02)?;
    if !rows[gap..].iter().any(|v| *v > 0.1) {
        return None;
    }
    // The frame's edge: where its cover falls under half, above the gap.
    let edge = (50..gap).find(|&y| rows[y] < 0.5).unwrap_or(gap);
    Some(edge as f32 / 100.)
}

/// A picture at `to` for a row the theme has none for, as the folder
/// looks (`Look`): on transparency, or on its default or average color;
/// the row's mark (`icon`: black and white) and `name` in `font`, dark on
/// light and light on dark. Within `cap`; an SVG folder gets the picture
/// inside an SVG. Needs ImageMagick.
fn made_in_style(
    to: &Path,
    (name, icon): (&str, Option<[&str; 2]>),
    look: &Look,
    cap: (u32, u32),
    font: Option<&Path>,
) -> bool {
    let (sw, sh) = look.shape;
    // Twice the box, for a sharp picture on the largest screen.
    let k = 2. * (cap.0 as f32 / sw).min(cap.1 as f32 / sh);
    let (w, h) = (
        (sw * k).round().max(16.) as u32,
        (sh * k).round().max(16.) as u32,
    );
    let ink = look
        .ink
        .as_deref()
        .unwrap_or(if look.light { "#2A2A2A" } else { "#F2F2F2" });
    let wide = w > 3 * h;
    // The theme's pictures are a screen's backdrop (a hero, a fanart:
    // wide, 960 across and up), with their own ground: the theme draws over its lower part (a fade, the
    // carousel), so the piece sits smaller, in its upper part.
    let big = !look.clear && look.shape.0 >= 960. && look.shape.0 >= 1.5 * look.shape.1;
    // A screen's backdrop: the theme draws its carousel and text over it,
    // so a made one is the theme's own ground alone (its default
    // picture), or none, and the screen shows the theme's background.
    if big {
        return match &look.base {
            Some(b) if b.extension() == to.extension() => std::fs::copy(b, to).is_ok(),
            Some(b) => Command::new("magick")
                .arg(b)
                .arg(to)
                .status()
                .is_ok_and(|s| s.success()),
            None => false,
        };
    }
    // An SVG folder: a true SVG (the launcher draws no picture inside
    // one), the letters as outlines of the theme's font.
    let is_svg = to
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if let (true, Some(font)) = (is_svg, font) {
        let fit = place(wide, icon.is_some(), big);
        let ground = (!look.clear).then(|| format!("#{}", look.color));
        let mark = icon.map(|[black, white]| if look.light { black } else { white });
        if let Some(svg) =
            crate::vector::card(name, mark, font, (w, h), fit, ink, ground.as_deref())
        {
            return std::fs::write(to, svg).is_ok();
        }
    }
    let ground: Vec<String> = match (&look.base, look.clear) {
        (_, true) => vec!["-size".into(), format!("{w}x{h}"), "xc:none".into()],
        (Some(b), false) => vec![
            b.to_string_lossy().into_owned(),
            "-resize".into(),
            format!("{w}x{h}^"),
            "-gravity".into(),
            "center".into(),
            "-extent".into(),
            format!("{w}x{h}"),
        ],
        (None, false) => vec![
            "-size".into(),
            format!("{w}x{h}"),
            format!("xc:#{}", look.color),
        ],
    };
    let light = look.light;
    let tmp = to.with_extension("made.png");
    // A card with a caption under it: the frame's outline (its caption cut
    // away), the mark in it, the name in the caption's place.
    if let (Some((sample, edge)), false) = (&look.frame, look.clear) {
        let fh = ((h as f32) * edge).round() as u32;
        let mark = icon.map(|[_, white]| {
            let file = to.with_extension("mark.svg");
            let _ = std::fs::write(&file, white);
            file
        });
        let mut cmd = Command::new("magick");
        cmd.args(["-size", &format!("{w}x{h}"), "xc:none"]);
        // The frame: the sample's outline above its edge, in the card's color.
        cmd.args(["(", "-background", "none"])
            .arg(sample)
            .args(["-resize", &format!("{w}x{h}!"), "-alpha", "extract"])
            .args([
                "-fill",
                "black",
                "-draw",
                &format!("rectangle 0,{fh} {w},{h}"),
            ])
            .args([
                "(",
                "-size",
                &format!("{w}x{h}"),
                &format!("xc:#{}", look.color),
                ")",
            ])
            .args([
                "+swap",
                "-alpha",
                "off",
                "-compose",
                "CopyOpacity",
                "-composite",
                ")",
            ])
            .args(["-compose", "Over", "-composite"]);
        if let Some(m) = &mark {
            let side = (fh as f32 * 0.5) as u32;
            cmd.args(["(", "-background", "none", "-density", "300"])
                .arg(m)
                .args(["-resize", &format!("{side}x{side}"), ")"])
                .args([
                    "-gravity",
                    "north",
                    "-geometry",
                    &format!("+0+{}", (fh - side) / 2),
                ])
                .args(["-composite"]);
        }
        // The name where the theme writes its captions.
        let caption = ((h as f32) * (1. - edge) * 0.45).round().max(8.) as u32;
        cmd.args([
            "(",
            "-density",
            "72",
            "-background",
            "none",
            "-fill",
            "white",
        ]);
        if let Some(f) = font {
            cmd.arg("-font").arg(f);
        }
        cmd.args([
            "-size",
            &format!("{}x{caption}", w * 9 / 10),
            "-gravity",
            "center",
            &format!("label:{}", name.to_uppercase()),
            ")",
        ])
        .args([
            "-gravity",
            "north",
            "-geometry",
            &format!("+0+{}", fh + (h - fh - caption) / 3),
        ])
        .args(["-composite", "-strip"])
        .arg(&tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        let ok = cmd.status().is_ok_and(|s| s.success());
        if let Some(m) = &mark {
            let _ = std::fs::remove_file(m);
        }
        if !ok {
            return false;
        }
        let ext = to
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let done = Command::new("magick")
            .arg(&tmp)
            .arg(to)
            .status()
            .is_ok_and(|s| s.success());
        let _ = std::fs::remove_file(&tmp);
        let _ = ext;
        return done;
    }
    let mut cmd = Command::new("magick");
    cmd.args(&ground);
    // The outline of the folder's cards.
    if let Some(mask) = look.mask.as_ref().filter(|_| !look.clear) {
        cmd.args(["(", "-background", "none"])
            .arg(mask)
            .args(["-resize", &format!("{w}x{h}!"), "-alpha", "extract", ")"])
            .args(["-alpha", "off", "-compose", "CopyOpacity", "-composite"])
            .args(["-compose", "Over"]);
    }
    // An app's own mark (itch.io's: black on light, white on dark) above
    // its name.
    let mark = icon.map(|[black, white]| {
        let file = to.with_extension("mark.svg");
        let _ = std::fs::write(&file, if light { black } else { white });
        file
    });
    // The piece: the name set large in the theme's font (trimmed to its
    // ink) and the mark, beside it on a wide, low picture (a logo strip),
    // above it otherwise; then fitted to the picture and centered.
    let line = 200;
    // `+size`: the ground's size would crop the name.
    cmd.args([
        "(",
        "+size",
        "-density",
        "72",
        "-background",
        "none",
        "-fill",
        ink,
    ]);
    if let Some(f) = font {
        cmd.arg("-font").arg(f);
    }
    // No name: the mark alone (a drawing of the device, not its name).
    let bare = name.is_empty() && mark.is_some();
    if bare {
        if let Some(mark) = &mark {
            cmd.args(["-density", "300"]).arg(mark).args([
                "-fill",
                ink,
                "-colorize",
                "100",
                "-resize",
                &format!("{}x{}", line * 2, line * 2),
                "-trim",
                "+repage",
            ]);
        }
    } else {
        // As wide as the longest extra's name ("Music Player"): every made
        // card's letters and mark at one size.
        let measure = |text: &str| -> Option<u32> {
            let mut m = Command::new("magick");
            m.args(["-density", "72", "-background", "none"]);
            if let Some(f) = font {
                m.arg("-font").arg(f);
            }
            let o = m
                .args(["-pointsize", &line.to_string(), &format!("label:{text}")])
                .args(["-trim", "-format", "%w", "info:"])
                .stderr(Stdio::null())
                .output()
                .ok()?;
            String::from_utf8_lossy(&o.stdout).trim().parse().ok()
        };
        let wide_to = measure(name)
            .unwrap_or(0)
            .max(measure("Music Player").unwrap_or(0));
        cmd.args([
            "-pointsize",
            &line.to_string(),
            &format!("label:{name}"),
            "-trim",
            "+repage",
            "-gravity",
            "center",
            "-extent",
            &format!("{wide_to}x"),
        ]);
    }
    if let Some(mark) = mark.as_ref().filter(|_| !bare) {
        let side = if wide { line * 9 / 10 } else { line * 2 };
        cmd.args(["(", "-background", "none", "-density", "300"])
            .arg(mark)
            .args(["-fill", ink, "-colorize", "100"])
            .args([
                "-resize",
                &format!("{side}x{side}"),
                "-trim",
                "+repage",
                ")",
            ]);
        // Mark first, a gap, the name.
        let gap = format!("{}x{}", line / 3, line / 3);
        cmd.args(["(", "-size", &gap, "xc:none", ")"]);
        cmd.args(["-swap", "0,2", "-swap", "0,1", "-gravity", "center"]);
        cmd.arg(if wide { "+append" } else { "-append" });
    }
    let (fit_w, fit_h, cy) = place(wide, mark.is_some(), big);
    let (fit_w, fit_h) = ((w as f32 * fit_w) as u32, (h as f32 * fit_h) as u32);
    let dy = ((cy - 0.5) * h as f32).round() as i32;
    cmd.args([
        "-resize",
        &format!("{}x{}", fit_w.max(8), fit_h.max(8)),
        ")",
    ])
    .args(["-gravity", "center", "-geometry", &format!("+0{dy:+}")])
    .args(["-composite", "-strip"])
    .arg(&tmp)
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    let ok = cmd.status().is_ok_and(|s| s.success());
    if let Some(mark) = &mark {
        let _ = std::fs::remove_file(mark);
    }
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    let ext = to
        .extension()
        .map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    let done = match ext.as_str() {
        "svg" => {
            use std::io::Write as _;
            let Ok(png) = std::fs::read(&tmp) else {
                return false;
            };
            let data = base64(&png);
            std::fs::File::create(to)
                .and_then(|mut f| write!(f, "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><image width=\"{w}\" height=\"{h}\" xlink:href=\"data:image/png;base64,{data}\"/></svg>"))
                .is_ok()
        }
        "png" => std::fs::rename(&tmp, to).is_ok(),
        _ => Command::new("magick")
            .arg(&tmp)
            .args(["-quality", "82"])
            .arg(to)
            .status()
            .is_ok_and(|s| s.success()),
    };
    let _ = std::fs::remove_file(&tmp);
    done
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The system names an `es_systems.cfg` lists (`<name>snes</name>`), or a
/// plain list, one per line.
pub fn system_names(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    if text.contains("<name>") {
        for part in text.split("<name>").skip(1) {
            if let Some((name, _)) = part.split_once("</name>") {
                found.insert(name.trim().to_lowercase());
            }
        }
    } else {
        found.extend(
            text.lines()
                .map(|l| l.trim().to_lowercase())
                .filter(|l| !l.is_empty()),
        );
    }
    found
}

/// A row the console shows: its art name (`${system}`), the name to
/// write on a picture made for it, and other names its art may go by in
/// an ES theme (ES-DE's `<theme>`, the name the launcher shares).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
}
/// The rows of a console: its systems (an `es_systems.cfg` /
/// `systems.cfg`), then the launcher's own rows (collections, Modules,
/// Moonlight, the official apps).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Systems {
    pub rows: Vec<Row>,
    /// Every name the rows go by, aliases too.
    pub names: BTreeSet<String>,
}
impl Systems {
    /// From an `es_systems.cfg` (`<system>` blocks with `<name>`,
    /// `<fullname>`, `<theme>`) or a plain list, one name per line; `lang`
    /// names the launcher's rows (`pt`: "Recentes").
    pub fn read(text: &str, lang: &str) -> Self {
        let tag = |block: &str, t: &str| -> Option<String> {
            let open = format!("<{t}>");
            let start = block.find(&open)? + open.len();
            let end = block[start..].find(&format!("</{t}>"))? + start;
            Some(block[start..end].trim().to_owned())
        };
        let mut rows = Vec::new();
        if text.contains("<system>") {
            for block in text.split("<system>").skip(1) {
                let Some(id) = tag(block, "name").map(|n| n.to_lowercase()) else {
                    continue;
                };
                let name = tag(block, "fullname").unwrap_or_else(|| id.clone());
                let mut aliases: Vec<String> = tag(block, "theme")
                    .map(|t| t.to_lowercase())
                    .into_iter()
                    .collect();
                aliases.extend(archr_ui::render::shared_system(&id).map(str::to_owned));
                aliases.push(id.replace(['-', '_'], ""));
                aliases.retain(|a| *a != id);
                aliases.dedup();
                rows.push(Row { id, name, aliases });
            }
        } else {
            for id in text
                .lines()
                .map(|l| l.trim().to_lowercase())
                .filter(|l| !l.is_empty())
            {
                rows.push(Row {
                    name: id.clone(),
                    aliases: archr_ui::render::shared_system(&id)
                        .map(str::to_owned)
                        .into_iter()
                        .collect(),
                    id,
                });
            }
        }
        let pt = lang.starts_with("pt");
        let own: [(&str, &str, &str, &[&str]); 6] = [
            ("favorites", "Favorites", "Favoritos", &["auto-favorites"]),
            (
                "recent",
                "Recent",
                "Recentes",
                &["auto-lastplayed", "lastplayed"],
            ),
            ("modules", "Modules", "Módulos", &[]),
            ("moonlight", "Moonlight", "Moonlight", &[]),
            ("itchio", "itch.io", "itch.io", &[]),
            ("desempenho", "Performance", "Desempenho", &[]),
        ];
        for (id, en, pt_name, aliases) in own {
            if rows.iter().any(|r| r.id == id) {
                continue;
            }
            rows.push(Row {
                id: id.into(),
                name: if pt { pt_name } else { en }.into(),
                aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
            });
        }
        let mut names = BTreeSet::new();
        for r in &rows {
            names.insert(r.id.clone());
            names.extend(r.aliases.iter().cloned());
        }
        Self { rows, names }
    }
}

/// Prepares `out` for the store; the files left and their bytes.
pub fn prepare(
    out: &Path,
    written: &[(String, String)],
    systems: Option<&Systems>,
    notes: &mut BTreeSet<String>,
) -> Result<(usize, u64), String> {
    let drawn = drawn(written);
    let mut patterns = named(written);
    patterns.extend(drawn.iter().map(|(p, _)| p.clone()));
    let mut gone = 0;
    let mut other = 0;
    for (rel, path) in files(out) {
        let mut keep = KEPT.contains(&rel.as_str())
            || READ_BY_NAME.iter().any(|d| rel.starts_with(d))
            || patterns.iter().any(|p| matches(p, &rel));
        // A picture of a system the console does not run (the theme's own
        // list is ES-DE's) is left out.
        let media = [".png", ".jpg", ".jpeg", ".webp", ".svg", ".mp4"]
            .iter()
            .any(|e| rel.to_lowercase().ends_with(e));
        if let (true, true, Some(systems)) = (keep, media, systems.map(|s| &s.names)) {
            let names = names_of(&patterns, &rel);
            if !names.is_empty() && !names.iter().any(|n| wanted(systems, n)) {
                keep = false;
                other += 1;
            }
        }
        if !keep {
            let _ = std::fs::remove_file(&path);
            gone += 1;
        }
    }
    if other > 0 {
        notes.insert(format!(
            "Loja: {other} imagens de sistemas que o ArcherOS não tem ficaram de fora"
        ));
    }
    if gone > 0 {
        notes.insert(format!(
            "Loja: {gone} arquivos que o tema não usa ficaram de fora (escolhas além das 64 de uma opção, variantes não convertidas)"
        ));
    }
    if let Some(systems) = systems {
        let (copied, made) = fill(out, written, &drawn, systems);
        if copied > 0 {
            notes.insert(format!(
                "Loja: {copied} imagens de sistemas copiadas do nome que o tema usa (o do ES-DE ou o que o sistema divide)"
            ));
        }
        if made > 0 {
            notes.insert(format!(
                "Loja: {made} imagens feitas no estilo do tema (o nome na fonte do tema) para sistemas, coleções e apps que o original não tem"
            ));
        }
    }
    let mut smaller = 0;
    for (rel, path) in files(out) {
        let lower = rel.to_lowercase();
        if [".png", ".jpg", ".jpeg", ".webp"]
            .iter()
            .any(|e| lower.ends_with(e))
            && !rel.starts_with("original/")
            && shrink(&path, cap(&drawn, &rel))
        {
            smaller += 1;
        }
    }
    if smaller > 0 {
        notes.insert(format!(
            "Loja: {smaller} imagens reduzidas ao que uma tela de 1024x768 mostra e recomprimidas"
        ));
    }
    let clips: Vec<(String, PathBuf)> = files(out)
        .into_iter()
        .filter(|(rel, _)| rel.to_lowercase().ends_with(".mp4"))
        .collect();
    for (_, path) in &clips {
        reencode(path);
    }
    let total: u64 = clips.iter().map(|(_, p)| size(p)).sum();
    let too_big = clips.iter().any(|(_, p)| size(p) > CLIP_LIMIT);
    if !clips.is_empty() && (total > CLIP_BUDGET || too_big) {
        for (_, path) in &clips {
            let _ = std::fs::remove_file(path);
        }
        notes.insert(format!(
            "Loja: os {} vídeos do tema ({:.1} MB) passam do orçamento de {} MB e ficaram de fora; as telas mostram a imagem parada de cada um",
            clips.len(),
            total as f64 / 1_048_576.,
            CLIP_BUDGET >> 20
        ));
    } else if !clips.is_empty() {
        min_launcher(out, "0.6.1")?;
        notes.insert(format!(
            "Loja: {} vídeo(s) re-codificado(s) para 854x480 ({:.1} MB); o tema pede o launcher 0.6.1, cuja Loja instala vídeos",
            clips.len(),
            total as f64 / 1_048_576.
        ));
    }
    flat_svgs(out, &drawn, notes)?;
    sounds(out, notes)?;
    let left = files(out);
    let bytes = left.iter().map(|(_, p)| size(p)).sum();
    Ok((left.len(), bytes))
}

/// An SVG the launcher would draw wrong (it reads paths and fills; a clip
/// path, mask, filter or pattern is lost and its shapes come out black)
/// becomes a PNG of the size it is drawn at, its name changed in the
/// TOML files that name it.
fn flat_svgs(
    out: &Path,
    drawn: &[(String, Option<(f32, f32)>)],
    notes: &mut BTreeSet<String>,
) -> Result<(), String> {
    let tomls: Vec<(String, PathBuf)> = files(out)
        .into_iter()
        .filter(|(rel, _)| rel.ends_with(".toml"))
        .collect();
    let texts: Vec<String> = tomls
        .iter()
        .map(|(_, p)| std::fs::read_to_string(p).unwrap_or_default())
        .collect();
    let mut renamed: Vec<(String, String)> = Vec::new();
    for (rel, path) in files(out) {
        if !rel.to_lowercase().ends_with(".svg") || rel.starts_with("_esde/") {
            continue;
        }
        let quoted = format!("\"{rel}\"");
        if !texts.iter().any(|t| t.contains(&quoted)) {
            continue;
        }
        let Ok(svg) = std::fs::read_to_string(&path) else {
            continue;
        };
        // Stars too: nanosvg draws Gravit's outlined stars as a sliver.
        let star = rel.to_lowercase().contains("star");
        if !star
            && !["clipPath", "clip-path", "<mask", "<filter", "<pattern"]
                .iter()
                .any(|k| svg.contains(k))
        {
            continue;
        }
        // A star is drawn small: a picture near its size keeps its thin
        // outline (a large one shrunk loses it).
        let (w, _) = if star { (64, 64) } else { cap(drawn, &rel) };
        let png = path.with_extension("png");
        if png.exists() {
            continue;
        }
        let ok = Command::new("rsvg-convert")
            .args(["-w", &w.clamp(16, 2048).to_string(), "-o"])
            .arg(&png)
            .arg(&path)
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            let _ = std::fs::remove_file(&path);
            renamed.push((rel.clone(), format!("{}png", &rel[..rel.len() - 3])));
        }
    }
    for ((_, path), text) in tomls.iter().zip(texts) {
        let mut next = text.clone();
        for (from, to) in &renamed {
            next = next.replace(&format!("\"{from}\""), &format!("\"{to}\""));
        }
        if next != text {
            std::fs::write(path, next).map_err(|e| e.to_string())?;
        }
    }
    if !renamed.is_empty() {
        notes.insert(format!(
            "Loja: {} imagens SVG com recorte, máscara ou filtro (que o launcher desenharia errado) viraram PNG",
            renamed.len()
        ));
    }
    Ok(())
}

/// The theme's sounds: a WAV that is smaller as OGG Vorbis becomes one
/// (its name changed in the TOML files); one over the launcher's 1 MiB
/// goes. The music (`music/`) over 8 MiB goes.
fn sounds(out: &Path, notes: &mut BTreeSet<String>) -> Result<(), String> {
    let (mut smaller, mut gone) = (0, 0);
    let mut renamed: Vec<(String, String)> = Vec::new();
    for (rel, path) in files(out) {
        let lower = rel.to_lowercase();
        if lower.ends_with(".wav") {
            let ogg = path.with_extension("ogg");
            let made = !ogg.exists()
                && Command::new("ffmpeg")
                    .args(["-v", "error", "-y", "-i"])
                    .arg(&path)
                    .args(["-c:a", "libvorbis", "-q:a", "4"])
                    .arg(&ogg)
                    .status()
                    .is_ok_and(|s| s.success());
            if made && size(&ogg) < size(&path) {
                let _ = std::fs::remove_file(&path);
                renamed.push((rel.clone(), format!("{}ogg", &rel[..rel.len() - 3])));
                smaller += 1;
                continue;
            }
            if made {
                let _ = std::fs::remove_file(&ogg);
            }
        }
        let limit = if lower.starts_with("music/") {
            8 << 20
        } else {
            1 << 20
        };
        if (lower.ends_with(".wav") || lower.ends_with(".ogg")) && size(&path) > limit {
            let _ = std::fs::remove_file(&path);
            gone += 1;
        }
    }
    if !renamed.is_empty() {
        for (rel, path) in files(out) {
            if !rel.ends_with(".toml") {
                continue;
            }
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let mut next = text.clone();
            for (from, to) in &renamed {
                next = next.replace(&format!("\"{from}\""), &format!("\"{to}\""));
            }
            if next != text {
                std::fs::write(&path, next).map_err(|e| e.to_string())?;
            }
        }
    }
    if smaller > 0 {
        notes.insert(format!("Loja: {smaller} sons em WAV viraram OGG (menores)"));
    }
    if gone > 0 {
        notes.insert(format!(
            "Loja: {gone} sons acima do limite (1 MB, a música 8 MB) ficaram de fora"
        ));
    }
    Ok(())
}

fn size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// Every file under `dir`, as a path from it and on disk.
pub fn files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                pending.push(path);
            } else if let Ok(rel) = path.strip_prefix(dir) {
                found.push((rel.to_string_lossy().replace('\\', "/"), path));
            }
        }
    }
    found.sort();
    found
}

/// The paths the TOML files name: every text value with a file's shape,
/// data (`${system}`) standing for any name.
fn named(written: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (_, text) in written {
        let Ok(table) = toml::from_str::<toml::Table>(text) else {
            continue;
        };
        walk(&Value::Table(table), &mut out);
    }
    out.sort();
    out.dedup();
    out
}
fn walk(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            let s = s.trim_start_matches("./");
            if s.contains('.') && !s.contains(' ') && !s.starts_with('#') {
                out.push(s.to_owned());
            }
        }
        Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
        Value::Table(t) => t.values().for_each(|v| walk(v, out)),
        _ => {}
    }
}
/// The system names a per-system file stands for: what `${...}` takes in
/// the patterns that name it, or the file's name in `logos/` and
/// `systems/`. Empty for a file of the theme's own.
fn names_of(patterns: &[String], rel: &str) -> Vec<String> {
    if patterns.iter().any(|p| !p.contains("${") && p == rel) {
        return Vec::new();
    }
    let mut names: Vec<String> = patterns
        .iter()
        // A file pattern: `${...}` inside a path with an extension after it.
        .filter(|p| p.contains("${") && p.rsplit_once('}').is_some_and(|(_, e)| e.starts_with('.')))
        .filter_map(|p| capture(p, rel))
        .collect();
    for dir in ["logos/", "systems/"] {
        if let Some(name) = rel.strip_prefix(dir).filter(|n| !n.contains('/')) {
            names.push(name.rsplit_once('.').map_or(name, |(s, _)| s).to_owned());
        }
    }
    names
}
/// What one `${...}` of `pattern` takes in `rel`, when it matches.
fn capture(pattern: &str, rel: &str) -> Option<String> {
    let start = pattern.find("${")?;
    let end = start + pattern[start..].find('}')? + 1;
    let (before, after) = (&pattern[..start], &pattern[end..]);
    if after.contains("${") || !matches(pattern, rel) {
        return None;
    }
    let middle = rel.strip_prefix(before)?.strip_suffix(after)?;
    Some(middle.to_owned())
}
/// A system the console runs, or a name one of them shares its pictures
/// with, or a collection's or the theme's fallback.
fn wanted(systems: &BTreeSet<String>, name: &str) -> bool {
    let lower = name.to_lowercase();
    systems.contains(&lower)
        || systems
            .iter()
            .any(|s| archr_ui::render::shared_system(s) == Some(lower.as_str()))
        || lower.starts_with('_')
        || lower.starts_with("auto-")
        || [
            "default",
            "fallback",
            "collection",
            "favorites",
            "recent",
            "lastplayed",
            "all",
            "allgames",
            "itchio",
            "modules",
            "emulators",
        ]
        .iter()
        .any(|k| lower.contains(k))
}

/// `rel` is a file `pattern` names (`${...}` stands for one name).
fn matches(pattern: &str, rel: &str) -> bool {
    let mut pieces = Vec::new();
    let mut rest = pattern;
    while let Some(start) = rest.find("${") {
        pieces.push(&rest[..start]);
        rest = rest[start..]
            .find('}')
            .map_or("", |e| &rest[start + e + 1..]);
    }
    pieces.push(rest);
    if pieces.len() == 1 {
        return pattern == rel;
    }
    let mut at = 0;
    for (n, piece) in pieces.iter().enumerate() {
        if n == 0 {
            if !rel.starts_with(piece) {
                return false;
            }
            at = piece.len();
        } else if n == pieces.len() - 1 {
            return rel.len() >= at + piece.len()
                && rel.ends_with(piece)
                && !rel[at..rel.len() - piece.len()].contains('/');
        } else {
            let Some(found) = rel[at..].find(piece) else {
                return false;
            };
            if rel[at..at + found].contains('/') {
                return false;
            }
            at += found + piece.len();
        }
    }
    true
}

/// The size a file must keep: enough to cover the largest box the theme
/// draws it in on a 1024x768 screen (with `MARGIN`), never more than to
/// cover the screen; the screen when a box is not known.
fn cap(drawn: &[(String, Option<(f32, f32)>)], rel: &str) -> (u32, u32) {
    let mut best: Option<(f32, f32)> = None;
    for (pattern, size) in drawn {
        if !matches(pattern, rel) {
            continue;
        }
        match size {
            None => return (SCREEN.0 as u32, SCREEN.1 as u32),
            Some((w, h)) => {
                let (bw, bh) = best.unwrap_or((0., 0.));
                best = Some((bw.max(*w), bh.max(*h)));
            }
        }
    }
    let Some((w, h)) = best else {
        return (SCREEN.0 as u32, SCREEN.1 as u32);
    };
    (
        (w * MARGIN).clamp(16., SCREEN.0).ceil() as u32,
        (h * MARGIN).clamp(16., SCREEN.1).ceil() as u32,
    )
}

/// The pictures the screens' elements draw, as patterns, with the largest
/// box each is drawn in on a 1024x768 screen (None: not known, or a frame,
/// which keeps the screen's size). A variable counts with every value it
/// takes (shapes, choices, systems).
fn drawn(written: &[(String, String)]) -> Vec<(String, Option<(f32, f32)>)> {
    let mut all = toml::Table::new();
    for (_, text) in written {
        if let Ok(t) = toml::from_str::<toml::Table>(text) {
            merge(&mut all, t);
        }
    }
    let mut vars: std::collections::BTreeMap<String, Vec<Value>> = Default::default();
    let mut add = |t: Option<&Value>| {
        if let Some(Value::Table(t)) = t {
            for (k, v) in t {
                vars.entry(k.clone()).or_default().push(v.clone());
            }
        }
    };
    add(all.get("vars"));
    for key in ["aspect", "system"] {
        if let Some(Value::Table(t)) = all.get(key) {
            for one in t.values() {
                add(one.get("vars"));
            }
        }
    }
    if let Some(Value::Table(options)) = all.get("options") {
        for o in options.values() {
            if let Some(Value::Table(choices)) = o.get("choices") {
                for c in choices.values() {
                    add(c.get("vars"));
                }
            }
        }
    }
    let values = |v: Option<&Value>| -> Vec<Value> {
        match v {
            Some(Value::String(s)) if s.starts_with('$') && !s.starts_with("${") => {
                vars.get(&s[1..]).cloned().unwrap_or_default()
            }
            Some(Value::Array(a)) => a.clone(),
            Some(v) => vec![v.clone()],
            None => Vec::new(),
        }
    };
    let number = |v: Option<&Value>| -> Option<f32> {
        let vs = values(v);
        if vs.is_empty() {
            return None;
        }
        vs.iter()
            .map(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
            .collect::<Option<Vec<f64>>>()
            .map(|n| n.into_iter().fold(0., f64::max) as f32)
    };
    let sources = |v: Option<&Value>| -> Vec<String> {
        let mut out = Vec::new();
        for one in values(v) {
            for s in values(Some(&one)) {
                if let Some(s) = s.as_str() {
                    out.extend(data_files(s));
                }
            }
        }
        out
    };
    let mut out = Vec::new();
    let Some(Value::Table(views)) = all.get("view") else {
        return out;
    };
    for view in views.values() {
        for screen in ["systems", "games", "details"] {
            let Some(Value::Array(els)) = view.get(screen).and_then(|s| s.get("el")) else {
                continue;
            };
            for e in els {
                let Some(t) = e.as_table() else { continue };
                let rect = t.get("rect");
                let rw = number(rect.and_then(|r| r.get("w")));
                let rh = number(rect.and_then(|r| r.get("h")));
                let boxed = rw.zip(rh).map(|(w, h)| (w * SCREEN.0, h * SCREEN.1));
                let scale = number(t.get("selected").and_then(|s| s.get("scale")))
                    .unwrap_or(1.)
                    .max(1.);
                let kind = t.get("kind").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "image" | "video" => {
                        let all = sources(t.get("src"))
                            .into_iter()
                            .chain(sources(t.get("fallback")));
                        for s in all {
                            out.push((s, boxed));
                        }
                    }
                    "carousel" | "grid" => {
                        let item = t.get("item");
                        let iw = number(item.and_then(|i| i.get("w")));
                        let ih = number(item.and_then(|i| i.get("h")));
                        let cell = match (iw, ih) {
                            (Some(w), Some(h)) => Some((w * SCREEN.0, h * SCREEN.1)),
                            _ if kind == "grid" => {
                                let cols = number(t.get("columns")).unwrap_or(1.).max(1.);
                                let rows = number(t.get("rows")).unwrap_or(1.).max(1.);
                                boxed.map(|(w, h)| (w / cols, h / rows))
                            }
                            _ => boxed,
                        };
                        let cell = cell.map(|(w, h)| (w * scale, h * scale));
                        for key in ["image", "logo"] {
                            for s in sources(item.and_then(|i| i.get(key))) {
                                out.push((s, cell));
                            }
                        }
                    }
                    "frame" => {
                        for s in sources(t.get("image")) {
                            out.push((s, None));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}
fn merge(base: &mut toml::Table, over: toml::Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(o)) => merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}
/// A source's files: a theme path, or the folders the launcher's data
/// reads (`system.logo` is `logos/<system>.*`).
fn data_files(s: &str) -> Vec<String> {
    let folder = match s {
        "system.logo" => "logos",
        "system.image" => "systems",
        s if s.starts_with("game.") || s.starts_with("system.") => return Vec::new(),
        s => return vec![s.trim_start_matches("./").to_owned()],
    };
    ["png", "svg", "webp", "jpg"]
        .iter()
        .map(|e| format!("{folder}/${{system}}.{e}"))
        .collect()
}

/// A picture made no larger than needed to cover `cap` (its shape kept)
/// and recompressed; kept as it was when that is not smaller. True when it
/// changed. Needs ImageMagick on the PC.
fn shrink(path: &Path, cap: (u32, u32)) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    let before = size(path);
    if before < 24 << 10 {
        return false;
    }
    let tmp = path.with_extension(format!(
        "store.{}",
        path.extension()
            .map_or("png".into(), |e| e.to_string_lossy().into_owned())
    ));
    let (w, h) = cap;
    let mut cmd = Command::new("magick");
    cmd.arg(path)
        .args(["-resize", &format!("{w}x{h}^>"), "-strip"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if lower.ends_with(".png") {
        cmd.args(["-define", "png:compression-level=9"]);
    } else {
        cmd.args(["-quality", "78"]);
    }
    let made = cmd.arg(&tmp).status().is_ok_and(|s| s.success());
    if made && size(&tmp) > 0 && size(&tmp) < before {
        std::fs::rename(&tmp, path).is_ok()
    } else {
        let _ = std::fs::remove_file(&tmp);
        false
    }
}

/// A clip re-encoded at most 854x480, no sound (the launcher plays clips
/// mute, at most 640x480), when that is smaller. Needs ffmpeg on the PC.
fn reencode(path: &Path) {
    let before = size(path);
    let tmp = path.with_extension("store.mp4");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(path)
        .args([
            "-an",
            "-vf",
            "scale='min(854,iw)':'min(480,ih)':force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v",
            "libx264",
            "-preset",
            "slow",
            "-crf",
            "26",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(&tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if made && size(&tmp) > 0 && size(&tmp) < before {
        let _ = std::fs::rename(&tmp, path);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// `min_launcher` in theme.toml raised to `version`.
fn min_launcher(out: &Path, version: &str) -> Result<(), String> {
    let path = out.join("theme.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let text: String = text
        .lines()
        .map(|l| {
            if let Some(now) = l.strip_prefix("min_launcher = ") {
                // Only up: a theme that already needs a newer one keeps it.
                let now = now.trim_matches('"');
                let parse =
                    |v: &str| -> Vec<u32> { v.split('.').filter_map(|n| n.parse().ok()).collect() };
                let high = if parse(now) >= parse(version) {
                    now
                } else {
                    version
                };
                format!("min_launcher = \"{high}\"")
            } else {
                l.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(&path, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_one_name_per_data() {
        assert!(matches("arts/${system}.jpg", "arts/snes.jpg"));
        assert!(!matches("arts/${system}.jpg", "arts/a/snes.jpg"));
        assert!(matches("a/${x}/b-${y}.png", "a/c/b-d.png"));
        assert!(matches("fonts/A.ttf", "fonts/A.ttf"));
        assert!(!matches("fonts/A.ttf", "fonts/B.ttf"));
    }

    #[test]
    fn pictures_of_systems_the_console_lacks_go() {
        let systems: BTreeSet<String> = ["snes", "megadrive"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let patterns = vec!["art/${system}.jpg".to_owned(), "art/frame.png".to_owned()];
        let keep = |rel: &str| {
            let names = names_of(&patterns, rel);
            names.is_empty() || names.iter().any(|n| wanted(&systems, n))
        };
        assert!(keep("art/snes.jpg"));
        // The Mega Drive shares the Genesis's pictures.
        assert!(keep("art/genesis.jpg"));
        assert!(keep("art/_default.jpg"));
        assert!(keep("art/frame.png"));
        assert!(!keep("art/xbox360.jpg"));
        assert!(!keep("logos/xbox360.svg"));
        // A text with data is no file pattern.
        assert!(names_of(&["${game.name}".to_owned()], "theme.toml").is_empty());
        assert_eq!(
            system_names("<system><name>snes</name></system>"),
            ["snes".to_owned()].into()
        );
    }

    #[test]
    fn a_picture_keeps_what_its_largest_box_needs() {
        let drawn = vec![
            ("cards/${system}.webp".to_owned(), Some((200., 150.))),
            ("cards/${system}.webp".to_owned(), Some((100., 300.))),
            ("bg/${system}.jpg".to_owned(), None),
        ];
        assert_eq!(cap(&drawn, "cards/snes.webp"), (250, 375));
        assert_eq!(cap(&drawn, "bg/snes.jpg"), (1024, 768));
        assert_eq!(cap(&drawn, "other.png"), (1024, 768));
    }
}
