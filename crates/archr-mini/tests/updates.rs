//! Sistema › Atualizações in the Clássico says what archr-update does: the
//! check from the press on, then the run's phase and percent, its steps,
//! and how it ended; and the screen moves while it runs, with no press.
#[path = "../../archr-ui/tests/common/mod.rs"]
mod common;

use archr_mini::{
    grid::Grid,
    model::{self, Focus, Look},
    palette::VERDE,
};
use archr_ui::{
    i18n::I18n,
    settings::{
        updates::{Package, Progress, Reboot, Report, Run, Stage},
        Settings,
    },
    shell::Shell,
    state::{App, DataSource},
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn page() -> Settings {
    let mut state = Settings::default();
    state.loading = false;
    state.minimal = true;
    state.open_updates();
    state
}

fn report() -> Report {
    let package = |name: &str, size| Package {
        name: name.into(),
        old: "1-1".into(),
        new: "2-1".into(),
        size,
    };
    Report {
        version: "20261228.3".into(),
        packages: vec![package("linux", 2 << 20), package("libnew", 1 << 20)],
        download: 3 << 20,
        reboot: Some(Reboot::Kernel),
        ..Default::default()
    }
}

/// What one frame of `state` says, at 640x480 and at 480x320.
fn said(state: &Settings) -> [Vec<String>; 2] {
    let shell = Shell {
        catalog: I18n::load(Path::new("/nonexistent"), Some("pt_BR"), None),
        ..Shell::default()
    };
    let data = common::FakeData::default();
    let look = Look {
        palette: VERDE,
        shelf: false,
        games_carousel: false,
        systems_carousel: false,
    };
    [(640, 480), (480, 320)].map(|(w, h)| {
        let mut g = Grid::new(w, h, false);
        g.said = Some(Vec::new());
        model::draw(
            &mut g,
            &look,
            &App::new(10),
            &data as &dyn DataSource,
            &shell,
            Some(state),
            Focus::default(),
            1_766_900_000,
        );
        g.said.take().unwrap_or_default()
    })
}

fn has(lines: &[String], text: &str) -> bool {
    lines.iter().any(|l| l.contains(text))
}

#[test]
fn the_check_says_it_is_checking_then_what_it_found() {
    let mut state = page();
    state.updates.checking = true;
    let [wide, narrow] = said(&state);
    assert!(has(&wide, "Verificando…"), "{wide:?}");
    assert!(has(&wide, "Verificando atualizações"), "{wide:?}");
    assert!(has(&narrow, "Verificando atualizações"), "{narrow:?}");
    state.updates.checking = false;
    state.updates.report = Some(report());
    let [wide, _] = said(&state);
    assert!(!has(&wide, "Verificando"), "{wide:?}");
    // The panel wraps its lines.
    assert!(has(&wide, "2 atualizações"), "{wide:?}");
    assert!(has(&wide, "3,0 MB para baixar"), "{wide:?}");
    state.updates.report = Some(Report::default());
    assert!(has(&said(&state)[0], "O sistema está em dia"));
    state.updates.report = None;
    state.updates.failed = Some("network".into());
    let [wide, _] = said(&state);
    assert!(
        has(&wide, "Não foi possível") && has(&wide, "Sem conexão"),
        "{wide:?}"
    );
}

#[test]
fn the_run_shows_its_phase_percent_and_steps() {
    let mut state = page();
    state.updates.report = Some(report());
    state.updates.run = Some(Run::Working(Progress {
        stage: Stage::Download,
        package: "linux-2-1-aarch64.pkg.tar.zst.part".into(),
        bytes: 1 << 20,
        total: 3 << 20,
        speed: 512 << 10,
        percent: 33,
        ..Default::default()
    }));
    let [wide, narrow] = said(&state);
    for lines in [&wide, &narrow] {
        assert!(has(lines, "Atualizando o ArcherOS"), "{lines:?}");
        assert!(has(lines, "Baixando linux"), "{lines:?}");
        assert!(has(lines, "33%"), "{lines:?}");
        assert!(has(lines, "Cancelar download"), "{lines:?}");
    }
    assert!(has(&wide, "1,0 MB de 3,0 MB · 512,0 KB/s"), "{wide:?}");
    state.updates.run = Some(Run::Working(Progress {
        stage: Stage::Install,
        package: "libnew".into(),
        current: 2,
        count: 2,
        percent: 100,
        ..Default::default()
    }));
    let [wide, _] = said(&state);
    assert!(has(&wide, "Instalando libnew") && has(&wide, "2 de 2 · libnew"));
    assert!(
        !has(&wide, "Cancelar download"),
        "the install does not stop"
    );
    state.updates.run = Some(Run::Working(Progress {
        stage: Stage::Hooks,
        ..Default::default()
    }));
    let [wide, _] = said(&state);
    assert!(has(&wide, "Concluindo") && has(&wide, "100%"), "{wide:?}");
}

#[test]
fn the_end_asks_to_restart_or_retry_by_button() {
    let mut state = page();
    state.updates.report = Some(report());
    state.updates.run = Some(Run::Done {
        reboot: Some(Reboot::Kernel),
        from: "20261228.3".into(),
        to: "20261229".into(),
        count: 2,
    });
    for lines in said(&state) {
        assert!(has(&lines, "Atualização concluída"), "{lines:?}");
        assert!(has(&lines, "A Reiniciar agora") && has(&lines, "B Depois"));
    }
    state.updates.run = Some(Run::Failed {
        reason: "install".into(),
        line: "error: failed to commit transaction".into(),
        changed: true,
    });
    for lines in said(&state) {
        assert!(has(&lines, "A instalação falhou"), "{lines:?}");
        assert!(has(&lines, "A Tentar de novo") && has(&lines, "B Voltar"));
    }
}

/// A fake archr-update: the check answers after 3 s; the update downloads
/// a quarter and waits for the cancel file (B), as the real one stops.
const FAKE: &str = r#"#!/bin/sh
R="$ARCHR_LAUNCHER_ROOT"
if [ "$1" = check ]; then
  /bin/sleep 3
  echo '{"os_version":"1","channel":"stable","total":1,"download_size":3145728,"reboot_required":false,"packages":[{"name":"linux","old":"1-1","new":"2-1","size":3145728}]}'
  exit 0
fi
[ "$1" = offline ] && { echo '{"found":false}'; exit 0; }
exec 9>>"$R/run/archr-update.lock"
/usr/bin/flock -n 9 || exit 1
: >"$R/run/archr-update.progress"
say() { echo "$1" >>"$R/run/archr-update.progress"; }
say '{"phase":"sync"}'
/bin/sleep 0.3
say '{"phase":"download","package":"linux","bytes":786432,"total":3145728,"percent":25,"speed":524288}'
n=0
while [ ! -e "$R/run/archr-update.cancel" ] && [ $n -lt 300 ]; do /bin/sleep 0.05; n=$((n+1)); done
say '{"phase":"error","reason":"cancelled","message":"","line":"","changed":false}'
"#;
const SYSTEMD_RUN: &str = r#"#!/bin/sh
while [ "${1#-}" != "$1" ]; do shift; done
/usr/bin/setsid "$@" </dev/null >/dev/null 2>&1 &
"#;

/// Pixels in a rectangle of `png` other than its background (the corner's).
fn ink(png: &Path, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> usize {
    let image = image::open(png).unwrap().to_rgb8();
    let background = *image.get_pixel(0, image.height() / 2);
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| *image.get_pixel(x, y) != background)
        .count()
}

#[test]
fn a_scripted_run_shows_the_check_and_the_download_moving_on_its_own() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    let bin = r.join("usr/bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, script) in [("archr-update", FAKE), ("systemd-run", SYSTEMD_RUN)] {
        fs::write(bin.join(name), script).unwrap();
        fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::create_dir_all(r.join("run/archr-launcher")).unwrap();
    fs::create_dir_all(r.join("storage/.config/archr")).unwrap();
    // START › Atualização: the page checks as it opens (shot 1), the
    // answer comes (shot 2); A installs and, with no press, the download's
    // quarter shows (shot 3); B cancels.
    let waits = |n: usize| vec!["WAIT"; n].join(",");
    let script = format!(
        "START,DOWN,DOWN,A,SNAPSHOT,{},SNAPSHOT,A,{},SNAPSHOT,B,{},QUIT",
        waits(28),
        waits(8),
        waits(8)
    );
    let output = Command::new(env!("CARGO_BIN_EXE_archr-launcher-mini"))
        .env("ARCHR_LAUNCHER_ROOT", r)
        .env("ARCHR_LAUNCHER_SCREENSHOT", r.join("shot-%n.png"))
        .env("LANG", "pt_BR.UTF-8")
        .args(["--headless", "640x480", "--windowed", "--script", &script])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let shot = |n: usize| r.join(format!("shot-{n}.png"));
    // "Verificando…" on the right of the Verificar agora row, then nothing.
    let check_value = (230, 64, 368, 92);
    assert!(ink(&shot(1), check_value) > 50, "checking is shown");
    assert_eq!(ink(&shot(2), check_value), 0, "the answer replaced it");
    // The bar's middle line, a quarter filled (x 16..624 inside the box).
    let filled = ink(&shot(3), (16, 110, 624, 111));
    assert!((100..=220).contains(&filled), "bar at 25%: {filled} px");
}
