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

/// The mock-ups' games (screens.js `GAMES`), Tobu selected.
fn games() -> Vec<Row> {
    let mut rows = vec![Row {
        folder: true,
        ..Row::new("Hacks").right("3")
    }];
    for (t, star) in [
        ("Black Castle", false),
        ("Cavern", false),
        ("Dangan GB", false),
        ("Deadeus", true),
        ("Gelatinous: Humanity Lost", false),
        ("Into the Blue", false),
        ("Libbet and the Magic Floor", true),
        ("µCity", false),
        ("Petris", false),
        ("Quartet", false),
        ("Sheep It Up!", false),
        ("Shock Lobster", false),
        ("Super JetPak DX", false),
        ("Tobu Tobu Girl Deluxe", true),
        ("Tuff", false),
    ] {
        rows.push(Row {
            star,
            ..Row::new(t)
        });
    }
    rows
}
const TOBU: usize = 14;

fn words() -> Words<'static> {
    Words {
        on: "Ligado",
        off: "Desligado",
    }
}

fn games_screen(g: &mut Grid, status: &StatusLine) {
    let rows = games();
    let row = |i: usize| rows[i].clone();
    let panel: Vec<String> = [
        "Tobu Tobu Girl Deluxe",
        "Plataforma · 1 jogador",
        "2020 · Tangram Games",
        "14 de 15",
        "Jogado há 2 dias",
        "Saves: 3 · Conquistas 12/30",
    ]
    .map(String::from)
    .to_vec();
    views::list_screen(
        g,
        &ListScreen {
            title: "Game Boy Color",
            status,
            rows: Rows::of(rows.len(), &row),
            selected: TOBU,
            panel: &panel,
            hints: &[
                ("A", "Jogar"),
                ("B", "Voltar"),
                ("X", "Favorito"),
                ("Y", "Menu"),
            ],
            words: words(),
            ratio: 0.6,
        },
    );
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
        "m00-inicio" => {
            views::first_frame(&mut g, "ArcherOS", "Clássico", "lendo a biblioteca…", 40)
        }
        "m02-jogos" => games_screen(&mut g, &status),
        "m02b-prateleira" => {
            let rows = games();
            let row = |i: usize| rows[i].clone();
            views::shelf(
                &mut g,
                "Game Boy Color",
                &status,
                &Rows::of(rows.len(), &row),
                TOBU,
                "14 de 15 · Plataforma · 2020",
                &[
                    ("A", "Jogar"),
                    ("B", "Voltar"),
                    ("X", "Favorito"),
                    ("Y", "Menu"),
                ],
            );
        }
        "m03-menu-y" => {
            games_screen(&mut g, &status);
            let mut rows = Vec::new();
            let plain = |t: &str| Row::new(t);
            rows.push(plain("Jogar"));
            rows.push(Row {
                toggle: Some(true),
                ..plain("Favorito")
            });
            rows.push(plain("Detalhes"));
            rows.push(plain("Saves").right("3 · há 2 d"));
            rows.push(plain("Screenshots").right("5"));
            rows.push(plain("Conquistas").right("12/30"));
            rows.push(Row {
                value: Some("Gambatte".into()),
                ..plain("Núcleo")
            });
            rows.push(plain("Netplay"));
            rows.push(Row {
                value: Some("Como no sistema".into()),
                ..plain("MangoHud")
            });
            rows.push(plain("Restaurar ajustes deste jogo"));
            rows.push(Row::section("Lista"));
            rows.push(plain("Buscar na lista"));
            rows.push(Row {
                toggle: Some(false),
                ..plain("Mostrar pastas")
            });
            rows.push(Row {
                toggle: Some(true),
                ..plain("Favoritos primeiro")
            });
            rows.push(plain("Apagar jogo"));
            rows.push(Row::section("Console"));
            rows.push(plain("Suspender"));
            rows.push(plain("Reiniciar"));
            rows.push(plain("Desligar"));
            let row = |i: usize| rows[i].clone();
            views::menu(
                &mut g,
                "Tobu Tobu Girl Deluxe",
                &Rows::of(rows.len(), &row),
                6,
                &words(),
            );
        }
        "m04-detalhes" => {
            let facts: Vec<(String, String)> = [
                ("Gênero", "Plataforma"),
                ("Jogadores", "1"),
                ("Lançamento", "2020"),
                ("Desenvolvedora", "Tangram Games"),
                ("Nota", "9,1"),
            ]
            .map(|(k, v)| (k.into(), v.into()))
            .to_vec();
            let progress = [
                "Saves: 3 · último há 2 h",
                "Conquistas: 12 de 30",
                "Screenshots: 5",
            ]
            .map(String::from);
            views::details(
                &mut g,
                &views::Details {
                    status_title: "Detalhes",
                    status: &status,
                    name: "Tobu Tobu Girl Deluxe",
                    line: "Game Boy Color · jogado há 2 dias · 3 h 12 min",
                    facts: &facts,
                    description: "Tobu Tobu Girl é um jogo de plataforma vertical: ajude Tobu a subir pelos céus, pulando em inimigos e evitando cair, até encontrar o gato fujão no topo. A versão Deluxe traz cores, novos modos e músicas.",
                    scroll: 0,
                    progress: &progress,
                    buttons: &[("A", "Jogar"), ("X", "Favorito"), ("R", "Coletar")],
                    focus: Some(0),
                    hints: &[("B", "Voltar"), ("↑↓", "Rolar texto")],
                },
            );
        }
        "m05-busca" => {
            let results = [Row {
                star: true,
                ..Row::new("Tobu Tobu Girl Deluxe")
            }];
            let row = |i: usize| results[i].clone();
            let key = |label: &str, weight: f32| views::KeyCap {
                label: label.into(),
                weight,
            };
            let mut rows: Vec<Vec<views::KeyCap>> =
                ["1234567890", "QWERTYUIOP", "ASDFGHJKL-", "ZXCVBNM.,!"]
                    .iter()
                    .map(|r| r.chars().map(|c| key(&c.to_string(), 1.)).collect())
                    .collect();
            rows.push(vec![key("Espaço", 4.), key("Apagar", 3.), key("OK", 3.)]);
            views::search(
                &mut g,
                "Game Boy Color / Buscar",
                &status,
                "TOBU",
                "1 de 31",
                &Rows::of(1, &row),
                None,
                &rows,
                Some((1, 4)),
                &[("A", "Digitar"), ("B", "Apagar"), ("START", "Ir à lista")],
                &words(),
            );
        }
        "m06-configuracoes" => {
            let rows: Vec<Row> = [
                "Rede",
                "Som e tela",
                "Controles",
                "Jogos",
                "Biblioteca",
                "Conquistas",
                "Bateria e energia",
                "Desempenho",
                "Armazenamento",
                "Região e idioma",
                "Sistema",
            ]
            .map(Row::new)
            .to_vec();
            let panel = [
                "REDE",
                "Wi-Fi, Bluetooth, acesso pelo computador e cabo USB.",
                "Wi-Fi: Casa-5G",
                "Bluetooth: desligado",
            ]
            .map(String::from);
            let row = |i: usize| rows[i].clone();
            views::list_screen(
                &mut g,
                &ListScreen {
                    title: "Configurações",
                    status: &status,
                    rows: Rows::of(rows.len(), &row),
                    selected: 0,
                    panel: &panel,
                    hints: &[("A", "Abrir"), ("B", "Voltar")],
                    words: words(),
                    ratio: 0.5,
                },
            );
        }
        "m07-wifi" => {
            let net = |t: &str, bars: i32, lock: bool| Row {
                bars: Some(bars),
                lock,
                ..Row::new(t)
            };
            let rows = vec![
                Row {
                    toggle: Some(true),
                    ..Row::new("Wi-Fi")
                },
                Row::section("Conectada"),
                Row {
                    right: Some("192.168.3.22".into()),
                    ..net("Casa-5G", 4, true)
                },
                Row::section("Redes por perto"),
                net("Vizinho_2G", 3, true),
                net("Café da esquina", 2, false),
                net("NET_VIRTUA_88", 2, true),
                net("Escritório", 1, true),
                Row::new("Rede oculta…"),
                Row::new("Procurar de novo"),
            ];
            let row = |i: usize| rows[i].clone();
            views::full_list(
                &mut g,
                "Rede / Wi-Fi",
                &status,
                &Rows::of(rows.len(), &row),
                4,
                &[("A", "Conectar"), ("B", "Voltar"), ("Y", "Esquecer")],
                &words(),
            );
        }
        "m07b-senha" => {
            let key = |label: &str, weight: f32| views::KeyCap {
                label: label.into(),
                weight,
            };
            let mut rows: Vec<Vec<views::KeyCap>> =
                ["1234567890", "qwertyuiop", "asdfghjkl@", "zxcvbnm.-_"]
                    .iter()
                    .map(|r| r.chars().map(|c| key(&c.to_string(), 1.)).collect())
                    .collect();
            rows.push(vec![
                key("⇧", 2.),
                key("Espaço", 4.),
                key("Apagar", 2.),
                key("OK", 2.),
            ]);
            views::entry(
                &mut g,
                "Wi-Fi / Vizinho_2G",
                &status,
                "Senha",
                "••••••••",
                &rows,
                Some((2, 3)),
                &[
                    ("A", "Digitar"),
                    ("B", "Apagar"),
                    ("X", "Mostrar"),
                    ("START", "OK"),
                ],
            );
        }
        "m09b-confirmar" => {
            g = draw("m09-sistema", (w, h));
            archr_mini::ui::dialog(
                &mut g,
                Some("Usar o launcher padrão?"),
                Some("O launcher fecha e o padrão abre em seguida, com o seu tema e as suas artes. Jogos, saves e ajustes continuam os mesmos."),
                &["Cancelar".to_owned(), "Trocar".to_owned()],
                Some(0),
                Some(280),
            );
        }
        "m09-sistema" => {
            let rows = vec![
                Row::new("Sobre o console"),
                Row::new("Atualizações").right("1 pacote"),
                Row::new("Módulos").right("3"),
                Row::new("Diagnóstico"),
                Row::new("Relatórios de erro"),
                Row::new("Suporte remoto"),
                Row::section("Launcher"),
                Row {
                    value: Some("Mínimo".into()),
                    ..Row::new("Tipo de launcher")
                },
                Row::new("Reiniciar o launcher"),
                Row::new("Registro do launcher"),
                Row::new("Versão do launcher").right("0.22.0"),
                Row::new("Restaurar ajustes do launcher"),
                Row::new("Restaurar padrões de fábrica"),
            ];
            let panel = [
                "TIPO DE LAUNCHER",
                "Mínimo: só texto e linhas, quase sem memória. Padrão: temas, artes e vídeos.",
                "Os dois leem a mesma biblioteca e os mesmos ajustes.",
            ]
            .map(String::from);
            let row = |i: usize| rows[i].clone();
            views::list_screen(
                &mut g,
                &ListScreen {
                    title: "Sistema",
                    status: &status,
                    rows: Rows::of(rows.len(), &row),
                    selected: 7,
                    panel: &panel,
                    hints: &[("◀▶", "Escolher"), ("B", "Voltar")],
                    words: words(),
                    ratio: 0.58,
                },
            );
        }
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
                    words: words(),
                    ratio: 0.6,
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
    for id in [
        "m00-inicio",
        "m01-sistemas",
        "m01b-continuar",
        "m02-jogos",
        "m02b-prateleira",
        "m03-menu-y",
        "m04-detalhes",
        "m05-busca",
        "m06-configuracoes",
        "m07-wifi",
        "m07b-senha",
        "m09-sistema",
        "m09b-confirmar",
    ] {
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
