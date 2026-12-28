//! The mock-ups are the contract (docs/launcher-minimal/maquetes): the
//! Clássico's renderer draws their screens pixel for pixel, at the four
//! screen sizes, from the same sample data the mock-ups use.
use archr_mini::{
    grid::Grid,
    palette::VERDE,
    ui::{Row, Rows, StatusLine, Words},
    views::{self, ListScreen},
};
use std::path::Path;

const SIZES: [(u32, u32); 4] = [(640, 480), (720, 720), (1024, 768), (480, 320)];

/// The mock-ups' systems (screens.js `SYSTEMS`).
fn systems() -> Vec<(Row, Vec<&'static str>)> {
    let row = |t: &str, r: &str| Row::new(t).right(r);
    vec![
        (
            row("Continuar: Tobu Tobu Girl Deluxe", "GBC"),
            vec![
                "Continuar de onde parou",
                "Game Boy Color · salvo há 2 h",
                "Slot automático",
            ],
        ),
        (Row::section("Coleções"), vec![]),
        (row("Favoritos", "12"), vec![]),
        (row("Recentes", "8"), vec![]),
        (Row::section("Sistemas"), vec![]),
        (row("Game Boy", "54"), vec![]),
        (
            row("Game Boy Color", "31"),
            vec![
                "Nintendo · 1998",
                "31 jogos · 4 favoritos",
                "Último: Tobu Tobu Girl Deluxe",
                "Jogado há 2 dias",
            ],
        ),
        (row("Game Boy Advance", "120"), vec![]),
        (row("NES", "88"), vec![]),
        (row("Super Nintendo", "140"), vec![]),
        (row("Mega Drive", "77"), vec![]),
        (row("PlayStation", "23"), vec![]),
        (row("Nintendo 64", "15"), vec![]),
        (row("PSP", "9"), vec![]),
        (row("Ports", "40"), vec![]),
        (row("Ferramentas", "6"), vec![]),
        (Row::section("Apps"), vec![]),
        (row("Arquivos", "app"), vec![]),
        (row("Archer Player", "app"), vec![]),
        (row("Moonlight", "app"), vec![]),
        (row("Itch.io", "app"), vec![]),
        (row("Módulos", "2"), vec![]),
    ]
}

fn draw(id: &str, (w, h): (u32, u32)) -> Grid {
    let mut g = Grid::new(w, h, false);
    let status = StatusLine {
        clock: "14:32".into(),
        battery: Some((78, false)),
        wifi: Some(3),
        bluetooth: false,
    };
    match id {
        "m00-inicio" => views::first_frame(
            &mut g,
            "ArcherOS",
            "launcher mínimo",
            "lendo a biblioteca…",
            40,
        ),
        _ => {
            let selected = if id == "m01b-continuar" { 0 } else { 6 };
            let all = systems();
            let (row, info) = &all[selected];
            let mut panel = vec![row.text.to_uppercase()];
            if info.is_empty() {
                panel.push(format!("{} jogos", row.right.clone().unwrap_or_default()));
            } else {
                panel.extend(info.iter().map(|s| s.to_string()));
            }
            let rows: Vec<Row> = all.into_iter().map(|(r, _)| r).collect();
            let row = |i: usize| rows[i].clone();
            views::list_screen(
                &mut g,
                &ListScreen {
                    title: "ArcherOS",
                    status: &status,
                    rows: Rows::of(rows.len(), &row),
                    selected,
                    panel: &panel,
                    hints: &[("A", "Abrir"), ("Y", "Menu"), ("START", "Opções")],
                    words: Words {
                        on: "Ligado",
                        off: "Desligado",
                    },
                },
            );
        }
    }
    g
}

/// The mock-up's PNG as tones on the logical grid; the canvas is centred,
/// so a screen one pixel wider than the grid may shift it by one.
fn mockup(id: &str, (w, h): (u32, u32), g: &Grid, shift: u32) -> Vec<u8> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/launcher-minimal/maquetes/png");
    let png = image::open(dir.join(format!("{id}-{w}x{h}.png")))
        .unwrap()
        .to_rgb8();
    let s = g.scale;
    let ox = (w - g.w as u32 * s) / 2 + shift;
    let oy = (h - g.h as u32 * s) / 2;
    let tones = VERDE.0;
    let mut out = Vec::with_capacity(g.px.len());
    for y in 0..g.h as u32 {
        for x in 0..g.w as u32 {
            let p = png.get_pixel(ox + x * s, oy + y * s).0;
            out.push(tones.iter().position(|t| *t == p).map_or(9, |i| i as u8));
        }
    }
    out
}

#[test]
fn the_first_screens_match_the_mockups_at_every_size() {
    let mut failures = Vec::new();
    for id in ["m00-inicio", "m01-sistemas", "m01b-continuar"] {
        for size in SIZES {
            let g = draw(id, size);
            let slack = size.0 - g.w as u32 * g.scale;
            let differ = |want: &Vec<u8>| g.px.iter().zip(want).filter(|(a, b)| a != b).count();
            let want = (0..=slack)
                .map(|shift| mockup(id, size, &g, shift))
                .min_by_key(|want| differ(want))
                .unwrap();
            let wrong = differ(&want);
            if wrong > 0 {
                let first = g.px.iter().zip(&want).position(|(a, b)| a != b).unwrap();
                failures.push(format!(
                    "{id} {}x{}: {wrong} pixels differ, first at ({}, {})",
                    size.0,
                    size.1,
                    first as i32 % g.w,
                    first as i32 / g.w
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
