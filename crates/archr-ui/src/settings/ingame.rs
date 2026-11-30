//! Performance › During a game (Config-durante-jogo): what stops while a
//! game runs (archr-game-services reads it when a game starts). And
//! Performance (Config-desempenho): the GPU driver, MangoHud, the CPU, and
//! the memory a heavy game gets (archr-memory-manager reads it at boot,
//! archr-memory-guard at each game).
use super::{described, Id, Kind, Row};
use crate::i18n::I18n;

pub const IN_GAME: &[Row] = &[
    described(Id::GameWifi, "in_game.wifi", "in_game.wifi_detail").under("in_game.on_launch"),
    described(
        Id::GameBluetooth,
        "in_game.bluetooth",
        "in_game.bluetooth_detail",
    ),
    described(Id::GameSharing, "in_game.sharing", "in_game.sharing_detail"),
    described(Id::GameSsh, "in_game.ssh", "in_game.ssh_detail"),
];

pub const PERFORMANCE: &[Row] = &[
    described(Id::Gpu, "settings.gpu", "settings.reboot_required").under("perf.graphics"),
    described(
        Id::MangohudLink,
        "settings.mangohud_link",
        "settings.mangohud_link_detail",
    )
    .kind(Kind::Action),
    described(Id::Governor, "settings.governor", "perf.governor_detail").under("perf.cpu"),
    described(Id::Turbo, "settings.turbo", "perf.turbo_detail").kind(Kind::Toggle),
    described(Id::MemoryZram, "perf.zram", "perf.zram_detail").under("perf.memory"),
    described(Id::MemoryRamPlus, "perf.ramplus", "perf.ramplus_detail"),
    described(Id::MemoryGuard, "perf.guard", "perf.guard_detail").kind(Kind::Toggle),
    described(
        Id::InGameLink,
        "settings.in_game",
        "settings.in_game_detail",
    )
    .kind(Kind::Action)
    .under("perf.game_launch"),
];

/// The shown value of a During a game or Performance row: sizes in MB below 1 GB, in GB
/// (with the language's decimal comma or point) from it.
pub(super) fn value(catalog: &I18n, id: Id, value: &str) -> String {
    match (id, value) {
        (Id::GameWifi | Id::GameBluetooth | Id::GameSsh, "off") => catalog.text("in_game.off"),
        (Id::GameSharing, "pause") => catalog.text("in_game.pause"),
        (Id::GameWifi | Id::GameBluetooth | Id::GameSharing | Id::GameSsh, _) => {
            catalog.text("in_game.keep")
        }
        (Id::MemoryRamPlus, "0") => catalog.text("settings.off"),
        (Id::MemoryZram | Id::MemoryRamPlus, mb) => size(catalog, mb),
        _ => value.to_owned(),
    }
}

fn size(catalog: &I18n, mb: &str) -> String {
    let Ok(mb) = mb.parse::<u32>() else {
        return mb.to_owned();
    };
    if mb < 1024 {
        return catalog.format("perf.mb", &[("count", &mb.to_string())]);
    }
    let whole = mb / 1024;
    let tenths = (mb % 1024) * 10 / 1024;
    let count = if tenths == 0 {
        whole.to_string()
    } else {
        format!("{whole}{}{tenths}", catalog.text("perf.decimal"))
    };
    catalog.format("perf.gb", &[("count", &count)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Page, Settings};

    #[test]
    fn performance_is_a_root_page_with_the_gpu_and_during_a_game() {
        assert_eq!(Page::InGame.rows().len(), 4);
        assert_eq!(Page::Performance.rows().len(), 8);
        assert_eq!(Page::InGame.parent(), &["settings.performance"]);
        assert!(Page::Performance.parent().is_empty());
        let performance = Page::Performance.rows();
        for id in [
            Id::Gpu,
            Id::MangohudLink,
            Id::Governor,
            Id::Turbo,
            Id::InGameLink,
        ] {
            assert!(performance.iter().any(|r| r.id == id), "{id:?}");
            assert!(!Page::System.rows().iter().any(|r| r.id == id), "{id:?}");
        }
    }

    #[test]
    fn defaults_are_valid_choices() {
        for row in IN_GAME
            .iter()
            .chain(PERFORMANCE)
            .filter(|r| r.kind != super::Kind::Action)
        {
            assert!(
                row.id.choices().contains(&row.id.default_value()),
                "{:?}",
                row.id
            );
        }
        // Nothing changes for a player who never opens the page, but the
        // sharing pauses and the memory guard watches.
        assert_eq!(Id::GameWifi.default_value(), "keep");
        assert_eq!(Id::GameBluetooth.default_value(), "keep");
        assert_eq!(Id::GameSharing.default_value(), "pause");
        assert_eq!(Id::MemoryZram.default_value(), "1024");
        assert_eq!(Id::MemoryRamPlus.default_value(), "0");
        assert_eq!(Id::MemoryGuard.default_value(), "1");
    }

    #[test]
    fn values_read_as_in_the_mockup() {
        let locales = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales"));
        let settings = Settings::default();
        let shown = |catalog: &I18n, id, v: &str| {
            let mut s = settings.clone();
            s.values.insert(id, v.into());
            s.display_value(id, catalog)
        };
        let pt = I18n::load(locales, Some("pt_BR"), None);
        assert_eq!(shown(&pt, Id::GameWifi, "keep"), "Manter");
        assert_eq!(shown(&pt, Id::GameWifi, "off"), "Desligar");
        assert_eq!(shown(&pt, Id::GameSharing, "pause"), "Pausar");
        assert_eq!(shown(&pt, Id::MemoryZram, "512"), "512 MB");
        assert_eq!(shown(&pt, Id::MemoryZram, "1024"), "1 GB");
        assert_eq!(shown(&pt, Id::MemoryZram, "1536"), "1,5 GB");
        assert_eq!(shown(&pt, Id::MemoryZram, "2048"), "2 GB");
        assert_eq!(shown(&pt, Id::MemoryRamPlus, "0"), "Desligado");
        let en = I18n::load(locales, Some("en_US"), None);
        assert_eq!(shown(&en, Id::MemoryZram, "1536"), "1.5 GB");
    }
}
