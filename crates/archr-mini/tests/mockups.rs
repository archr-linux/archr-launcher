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
        "m13-descanso" => views::idle(
            &mut g,
            Some("14:32"),
            Some("sábado, 27 de dezembro"),
            &["Bateria 78% · Wi-Fi Casa-5G".into()],
        ),
        "m23-carrossel-sistemas" => views::carousel(
            &mut g,
            &views::Carousel {
                title: "ArcherOS",
                status: &status,
                section: Some("Sistemas"),
                name: "Game Boy Color",
                lines: &[
                    "31 jogos · 4 favoritos".into(),
                    "Nintendo · 1998".into(),
                    "Último: Tobu Tobu Girl Deluxe · há 2 dias".into(),
                ],
                prev: Some("Game Boy"),
                next: Some("Game Boy Advance"),
                position: "6 de 21",
                hints: &[
                    ("◀▶", "Mudar"),
                    ("A", "Abrir"),
                    ("Y", "Menu"),
                    ("START", "Opções"),
                ],
            },
        ),
        "m23b-carrossel-jogos" => views::carousel(
            &mut g,
            &views::Carousel {
                title: "Game Boy Color",
                status: &status,
                section: None,
                name: "Tobu Tobu Girl Deluxe ★",
                lines: &[
                    "Plataforma · 2020 · 1 jogador".into(),
                    "Jogado há 2 dias · 3 h 20 min".into(),
                    "Salvo há 2 h (slot automático)".into(),
                ],
                prev: Some("The Legend of Zelda: Link's Awakening DX"),
                next: Some("Wario Land 3"),
                position: "24 de 31",
                hints: &[
                    ("◀▶", "Mudar"),
                    ("A", "Jogar"),
                    ("X", "Favorito"),
                    ("Y", "Menu"),
                ],
            },
        ),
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
        "m14-sobre" => {
            let card = |t: &str, m: &str, s: &str, p: Option<i32>| views::Card {
                title: t.into(),
                main: m.into(),
                second: Some(s.into()),
                percent: p,
            };
            let items = [
                card(
                    "Processador",
                    "RK3326 · 4 núcleos",
                    "1,3 GHz · 52 °C",
                    Some(18),
                ),
                card("Gráficos", "Mali-G31", "libmali · 600 MHz", Some(5)),
                card("Memória", "412 MB livres", "de 1 GB", Some(59)),
                card("Armazenamento", "46 GB livres", "de 58 GB", Some(21)),
                card("Tela", "640×480", "R36S Clone", None),
                card("Sistema", "ArcherOS 3.3.1", "Launcher 0.21.8", None),
            ];
            views::cards(
                &mut g,
                "Sistema / Sobre o console",
                &status,
                &items,
                2,
                &[("A", "Detalhes"), ("L/R", "Coluna"), ("B", "Voltar")],
            );
        }
        "m14b-sobre-detalhe" => {
            let mut y = views::headed(
                &mut g,
                "Sobre o console / Memória",
                &status,
                "Memória",
                "412 MB livres de 1 GB",
            );
            let facts: Vec<(String, String)> = [
                ("Total", "1 GB"),
                ("Livre", "412 MB"),
                ("zram", "256 MB · 12% em uso"),
                ("Launcher", "16 MB"),
            ]
            .map(|(k, v)| (k.into(), v.into()))
            .to_vec();
            let w = g.w;
            y = archr_mini::ui::facts(&mut g, 6, y, w - 12, &facts);
            g.hl(6, y + 1, w - 12, 1);
            y += 6;
            for (k, p) in [("RAM", 59), ("zram", 12)] {
                if y + 26 > g.h - 17 {
                    break;
                }
                g.text(6, y, k, archr_mini::grid::Text::tone(2));
                g.text(
                    w - 6,
                    y,
                    &format!("{p}%"),
                    archr_mini::grid::Text::default().right(),
                );
                y += 14;
                archr_mini::grid::icon::bar(&mut g, 6, y, w - 12, p);
                y += 12;
            }
            archr_mini::ui::footer(
                &mut g,
                &[("L/R", "Anterior/próximo"), ("B", "Voltar")],
                None,
            );
        }
        "m15-loja-modulos" => {
            archr_mini::ui::status(&mut g, "Módulos / Loja", &status);
            views::tabs(
                &mut g,
                &["Revisados", "Todos", "Instalados"].map(String::from),
                0,
            );
            let rows = vec![
                Row::new("Desempenho").right("0.3.0 · instalado"),
                Row::new("Itch.io").right("0.3.1"),
                Row::new("Clima").right("0.2.0"),
                Row::new("Bateria detalhada").right("0.1.4"),
                Row::new("Moonlight extra").right("0.1.0"),
            ];
            let row = |i: usize| rows[i].clone();
            let panel = [
                "ITCH.IO",
                "por archr-linux · ★ 12",
                "Jogos grátis do itch.io: busca, instala e abre.",
                "Revisado",
            ]
            .map(String::from);
            views::tabbed(&mut g, &Rows::of(rows.len(), &row), 1, &panel, &words());
            archr_mini::ui::footer(
                &mut g,
                &[
                    ("L/R", "Abas"),
                    ("A", "Ver"),
                    ("Y", "Atualizar"),
                    ("B", "Voltar"),
                ],
                None,
            );
        }
        "m15b-oferta" => {
            let mut y = views::headed(
                &mut g,
                "Loja / Itch.io",
                &status,
                "Itch.io",
                "Versão 0.3.1 · archr-linux · GPL-3.0 · 1,2 MB",
            );
            let w = g.w;
            for line in g.wrap(
                "Jogos grátis do itch.io: busca, instala e abre, com login pelo celular.",
                w - 12,
                archr_mini::font::Size::Text,
            ) {
                g.text(6, y, &line, archr_mini::grid::Text::default());
                y += 13;
            }
            y += 3;
            g.text(6, y, "PEDE", archr_mini::grid::Text::tone(2));
            y += 14;
            for (warn, t) in [
                (true, "Internet"),
                (false, "Instalar jogos em Ports"),
                (false, "Uma tela própria (app)"),
            ] {
                if y + 13 > g.h - 17 - 19 {
                    break;
                }
                g.text(
                    6,
                    y,
                    if warn { "!" } else { "·" },
                    archr_mini::grid::Text::default(),
                );
                g.text(
                    16,
                    y,
                    t,
                    archr_mini::grid::Text::tone(if warn { 3 } else { 2 }).max(w - 22),
                );
                y += 13;
            }
            let h = g.h;
            archr_mini::ui::buttons(&mut g, 6, h - 17 - 17, &[("A", "Instalar")], Some(0));
            archr_mini::ui::footer(&mut g, &[("A", "Instalar"), ("B", "Voltar")], None);
        }
        "m16-mangohud-itens" => {
            archr_mini::ui::status(&mut g, "MangoHud / Itens", &status);
            let names = [
                "FPS",
                "Tempo de quadro",
                "Uso da CPU",
                "Temperatura da CPU",
                "Frequência da CPU",
                "Uso da GPU",
                "Temperatura da GPU",
                "Frequência da GPU",
                "Memória",
                "Bateria",
                "Hora",
                "Nome do jogo",
            ];
            let on = [0, 2, 3, 8, 9];
            let items: Vec<(String, bool)> = names
                .iter()
                .enumerate()
                .map(|(i, n)| (n.to_string(), on.contains(&i)))
                .collect();
            views::checks(&mut g, &items, 0);
            archr_mini::ui::footer(
                &mut g,
                &[("A", "Marcar"), ("L/R", "Coluna"), ("B", "Voltar")],
                None,
            );
        }
        "m17-testar-controle" => {
            use views::Lit;
            archr_mini::ui::status(&mut g, "Controles / Testar", &status);
            let w = g.w;
            g.text(
                6,
                19,
                "r36s_Gamepad · calibração do sistema",
                archr_mini::grid::Text::tone(2).max(w - 12),
            );
            let names = [
                "A", "B", "X", "Y", "L1", "R1", "L2", "R2", "SEL", "STA", "L3", "R3", "FN", "↑",
                "↓", "←", "→",
            ];
            let down = ["A", "→"];
            let seen = ["A", "B", "X", "L1", "↑", "→", "STA"];
            let lits: Vec<(&str, Lit)> = names
                .iter()
                .map(|n| {
                    (
                        *n,
                        if down.contains(n) {
                            Lit::Down
                        } else if seen.contains(n) {
                            Lit::Seen
                        } else {
                            Lit::Never
                        },
                    )
                })
                .collect();
            let y = views::pads(&mut g, &lits, 34) + 4;
            let s = 48.min(g.h - 17 - y - 18);
            if s >= 20 {
                views::stick(
                    &mut g,
                    w / 4 - s / 2,
                    y,
                    s,
                    (12000, -4000),
                    "x 12000 · y -4000",
                );
                views::stick(&mut g, w * 3 / 4 - s / 2, y, s, (0, 0), "x 0 · y 0");
            }
            archr_mini::ui::footer(
                &mut g,
                &[("START+SELECT", "Sair (segure)"), ("Y", "Calibrar")],
                None,
            );
        }
        "m17b-calibrar" => {
            archr_mini::ui::status(&mut g, "Testar / Calibrar", &status);
            let w = g.w;
            g.text(
                6,
                19,
                "Passo 1 de 4: o centro",
                archr_mini::grid::Text::default().title().max(w - 12),
            );
            let mut y = 36;
            for line in g.wrap(
                "Solte os dois analógicos e espere. A barra enche enquanto nada se mexe.",
                w - 12,
                archr_mini::font::Size::Text,
            ) {
                g.text(6, y, &line, archr_mini::grid::Text::tone(2));
                y += 13;
            }
            y += 4;
            archr_mini::grid::icon::bar(&mut g, 6, y, w - 12, 60);
            y += 12;
            let facts: Vec<(String, String)> = [
                ("Esquerdo", "x 2048 · y 2051"),
                ("Direito", "x 2040 · y 2063"),
                ("Zona morta", "4% · 4%"),
            ]
            .map(|(k, v)| (k.into(), v.into()))
            .to_vec();
            archr_mini::ui::facts(&mut g, 6, y, w - 12, &facts);
            archr_mini::ui::footer(&mut g, &[("B", "Cancelar")], None);
        }
        "m18-pacotes" => {
            archr_mini::ui::status(&mut g, "Atualizações / Pacotes", &status);
            let rows = vec![
                Row::new("archr-launcher").right("0.21.7 → 0.21.8"),
                Row::new("archr").right("163 → 165"),
                Row::new("linux").right("38 → 39"),
                Row::new("mesa").right("25.3.2 → 25.3.3"),
                Row::new("retroarch").right("1.21.0 → 1.21.1"),
                Row::new("ppsspp-sa").right("novo"),
            ];
            let row = |i: usize| rows[i].clone();
            let (gw, gh) = (g.w, g.h);
            let at = archr_mini::ui::Place {
                x0: 0,
                x1: gw,
                top: 18,
                bottom: gh - 17 - 15,
                selected: usize::MAX,
            };
            archr_mini::ui::list(&mut g, &Rows::of(rows.len(), &row), at, &words());
            g.dots(0, gh - 17 - 15, gw, 2);
            g.text(
                4,
                gh - 17 - 14,
                "6 pacotes · 48,2 MB · reinicia no fim",
                archr_mini::grid::Text::tone(2).max(gw - 8),
            );
            archr_mini::ui::footer(&mut g, &[("B", "Voltar")], None);
        }
        "m19-bluetooth" => {
            let rows = vec![
                Row {
                    toggle: Some(true),
                    ..Row::new("Bluetooth")
                },
                Row::section("Pareados"),
                Row::new("8BitDo Lite 2").right("conectado"),
                Row::new("Fone JBL").right("pareado"),
                Row::section("Por perto"),
                Row::new("Xbox Wireless Controller"),
                Row {
                    dim: true,
                    ..Row::new("Procurando…")
                },
            ];
            let row = |i: usize| rows[i].clone();
            let bt = StatusLine {
                bluetooth: true,
                ..status.clone()
            };
            views::full_list(
                &mut g,
                "Rede / Bluetooth",
                &bt,
                &Rows::of(rows.len(), &row),
                2,
                &[("A", "Desconectar"), ("Y", "Procurar"), ("B", "Voltar")],
                &words(),
            );
        }
        "m21-primeiro-boot" => views::first_boot(
            &mut g,
            "Como você quer o launcher?",
            [
                ("Padrão", "Temas, artes, vídeos e animações."),
                (
                    "Clássico",
                    "Só texto e linhas, em 4 tons. Quase sem memória.",
                ),
            ],
            true,
            "Dá para trocar depois em Sistema.",
            "A Escolher · ↑↓ Mudar",
        ),
        "m09c-falhou" => {
            g = draw("m01-sistemas", (w, h));
            archr_mini::ui::dialog(
                &mut g,
                Some("O launcher padrão não abriu"),
                Some("Ele falhou 3 vezes seguidas, então o Clássico voltou. Um relatório de erro foi salvo."),
                &["OK".to_owned()],
                Some(0),
                Some(280),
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
                    value: Some("Clássico".into()),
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
                "Clássico: só texto e linhas, quase sem memória. Padrão: temas, artes e vídeos.",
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
        "m13-descanso",
        "m23-carrossel-sistemas",
        "m23b-carrossel-jogos",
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
        "m14-sobre",
        "m14b-sobre-detalhe",
        "m15-loja-modulos",
        "m15b-oferta",
        "m16-mangohud-itens",
        "m17-testar-controle",
        "m17b-calibrar",
        "m18-pacotes",
        "m19-bluetooth",
        "m21-primeiro-boot",
        "m09c-falhou",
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
