use super::*;
use crate::{appearance::Appearance, settings::network::Network, state::Button};

/// Screen size of the manual captures: `ARCHR_CAPTURE_SIZE=720x720`, else 640x480.
fn capture_size() -> (u32, u32) {
    std::env::var("ARCHR_CAPTURE_SIZE")
        .ok()
        .and_then(|size| {
            let (w, h) = size.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((640, 480))
}

fn network(ssid: &str, security: &str, signal: u8, connected: bool) -> Network {
    Network {
        ssid: ssid.into(),
        security: security.into(),
        signal,
        connected,
        known: connected,
    }
}
fn ready() -> Settings {
    let mut state = Settings::default();
    state.loading = false;
    state.access_ip = "192.168.3.10".into();
    state.values.insert(Id::WifiSwitch, "1".into());
    state
}
/// Every page this branch draws, in the shipped theme fonts.
/// System information as an R36S shows it.
fn sample_info() -> crate::settings::Information {
    let card = |main: &str, second: &str, percent: Option<u8>| crate::settings::InfoCard {
        lines: vec![main.into(), second.into()],
        percent,
        detail: crate::settings::InfoDetail {
            rows: vec![
                ("settings.design_capacity", "@3200 mAh".into()),
                ("settings.min_max", "@408 · @1512 MHz".into()),
            ],
            ..Default::default()
        },
    };
    crate::settings::Information {
        device: "Game Console R36S".into(),
        kernel: "6.12.114".into(),
        version: "v3.1.0 · 20261119.1".into(),
        cards: vec![
            card(
                "Rockchip RK3326 · 4 núcleos",
                "1,01 GHz · ondemand · 57,3 °C",
                None,
            ),
            card("Mali-G31 · Panfrost", "Mesa 26.2.7", None),
            card("264 MB de 983 MB", "26% em uso", Some(26)),
            card("4,5 GB de 17,0 GB", "sistema 19 MB de 255 MB", Some(26)),
            card("Wi-Fi conectado", "192.168.3.10 · archr-f01b", None),
            card("100% · Na bateria", "ligado há 59 min", Some(100)),
        ],
    }
}
/// Save sync's pages, apart from `pages` so its frame stays small.
fn savesync_pages() -> Vec<(&'static str, Settings)> {
    // Save sync (Saves-sync, Saves-destino, Saves-conflito), as in the
    // mockups: a PC share, a sync an hour ago, a test that found 3 consoles.
    let synced = |page: Page| {
        let mut state = ready();
        state.open(Page::SaveSync);
        if page != Page::SaveSync {
            state.open(page);
        }
        state.values.insert(Id::SaveSync, "1".into());
        state.values.insert(
            Id::SaveSyncAddress,
            "\\\\192.168.3.14\\games-roms\\SaveSync".into(),
        );
        state.values.insert(Id::SaveSyncUser, "ana".into());
        state.savesync_done(
            &crate::settings::savesync::Action::Status,
            Ok(r#"{"enabled": true, "password": true,
                "last": {"ok": true, "at": 1700000000, "up": 2, "systems": ["gba"]},
                "conflicts": [{"key": "saves/gba/Pokemon Emerald.srm",
                    "local": {"at": 1700000000, "size": 131072},
                    "remote": {"at": 1699990000, "size": 131072, "by": "Game Console R36S Soysauce"}}]}"#
                .into()),
        );
        state
    };
    let saves = synced(Page::SaveSync);
    let mut saves_target = synced(Page::SaveSyncTarget);
    saves_target.savesync_done(
        &crate::settings::savesync::Action::Test,
        Ok(r#"{"ok": true, "consoles": 3}"#.into()),
    );
    let saves_conflict = synced(Page::SaveSyncConflict);
    vec![
        ("saves", saves),
        ("saves-destino", saves_target),
        ("saves-conflito", saves_conflict),
    ]
}
/// Every sample state. Built on a thread of its own: some seventy states
/// of several KB each, in a debug build, overflow a test thread's stack.
fn pages() -> Vec<(&'static str, Settings)> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(sample_pages)
        .expect("sample thread")
        .join()
        .expect("sample states")
}
fn sample_pages() -> Vec<(&'static str, Settings)> {
    let now = Instant::now();
    let mut wifi = ready();
    wifi.open(Page::Wifi);
    wifi.networks = vec![
        network("Casa_5G", "psk", 92, true),
        network("Casa", "psk", 70, false),
        network("Vizinho", "psk", 40, false),
        network("Café", "open", 12, false),
    ];
    wifi.scanned = now.checked_sub(Duration::from_secs(5));
    wifi.cursor = 1;
    let mut wifi_searching = wifi.clone();
    wifi_searching.scanning = true;
    let mut wifi_empty = wifi_searching.clone();
    wifi_empty.networks.truncate(1);
    wifi_empty.cursor = 0;
    let mut password = wifi.clone();
    password.networks[0].connected = false;
    password.handle(Button::A);
    for button in [Button::A; 8] {
        password.handle(button);
    }
    for button in [Button::Down, Button::R, Button::R, Button::R, Button::R] {
        password.handle(button);
    }
    let mut forget = wifi.clone();
    forget.confirm_forget = Some("Casa_5G".into());
    let mut connecting = wifi.clone();
    connecting.connecting = Some("Casa".into());
    let mut rejoining = connecting.clone();
    rejoining.rejoining = true;
    let mut joined = wifi.clone();
    joined.note(crate::settings::network::about(
        "settings.wifi_joined",
        "Casa",
    ));
    let mut rejoin_failed = wifi.clone();
    rejoin_failed.fail(
        None,
        crate::settings::network::about("settings.wifi_rejoin_failed", "Casa"),
    );
    let mut bluetooth = ready();
    bluetooth.values.insert(Id::BtSwitch, "1".into());
    bluetooth.bt = crate::settings::bluetooth::parse_devices(
        "<device id=\"00:1A:2B:3C:4D:5E\" name=\"JBL Go 3\" type=\"\" connected=\"no\" />\n\
         <device id=\"11:22:33:44:55:66\" name=\"8BitDo SN30 Pro\" type=\"joystick\" connected=\"yes\" />",
        "<device id=\"AA:BB:CC:DD:EE:01\" name=\"Xbox Wireless Controller\" status=\"added\" type=\"joystick\" />",
    );
    bluetooth.open(Page::Wifi);
    bluetooth.open(Page::Bluetooth);
    bluetooth.bt_scanned = now.checked_sub(Duration::from_secs(5));
    bluetooth.cursor = 1;
    let mut bt_searching = bluetooth.clone();
    bt_searching.bt_scanning = true;
    let mut bt_forget = bluetooth.clone();
    bt_forget.cursor = 2;
    bt_forget.confirm_forget = Some("00:1A:2B:3C:4D:5E".into());
    let mut bt_pairing = bluetooth.clone();
    bt_pairing.connecting = Some("Xbox Wireless Controller".into());
    let mut bt_off = ready();
    bt_off.open(Page::Wifi);
    bt_off.open(Page::Bluetooth);
    let mut services = ready();
    services.open(Page::Network);
    for (id, value) in [
        (Id::Ssh, "1"),
        (Id::Samba, "1"),
        (Id::Player, "2"),
        (Id::UsbMode, "network"),
    ] {
        services.values.insert(id, value.into());
    }
    services.cursor = services.row_of(Id::Samba);
    // Config-usb: the console on the PC's internet, Wi-Fi held off.
    let mut usb_internet = services.clone();
    usb_internet.values.insert(Id::UsbMode, "internet".into());
    usb_internet.usb =
        crate::settings::network::Usb::parse("link=online\naddress=192.168.137.42\nwifi=held\n");
    usb_internet.cursor = usb_internet.row_of(Id::UsbMode);
    let mut usb_fallback = usb_internet.clone();
    usb_fallback.usb =
        crate::settings::network::Usb::parse("link=fallback\naddress=169.254.170.2\nwifi=held\n");
    usb_fallback.cursor = usb_fallback.row_of(Id::UsbState);
    let mut usb_rndis = services.clone();
    usb_rndis.values.insert(Id::UsbCompat, "1".into());
    usb_rndis.usb = crate::settings::network::Usb::parse("link=local\naddress=169.254.170.2\n");
    usb_rndis.cursor = usb_rndis.row_of(Id::UsbCompat);
    let mut datetime = ready();
    datetime.open(Page::Region);
    datetime.clock_draft = Some(crate::settings::datetime::Draft {
        year: 2026,
        month: 11,
        day: 15,
        hour: 18,
        minute: 12,
    });
    datetime.open(Page::DateTime);
    datetime.cursor = 1;
    let mut region = ready();
    region.open(Page::Region);
    region.values.insert(Id::Language, "pt_BR".into());
    region.values.insert(Id::KeyboardLayout, "br".into());
    region.values.insert(Id::KeyboardVariant, "abnt2".into());
    region.labels.insert(
        (Id::KeyboardLayout, "br".into()),
        "Portuguese (Brazil)".into(),
    );
    region
        .labels
        .insert((Id::KeyboardVariant, "abnt2".into()), "ABNT2".into());
    region.cursor = 2;
    let mut netplay = ready();
    netplay.open(Page::Games);
    netplay.open(Page::Netplay);
    netplay.values.insert(Id::Nickname, "douglas".into());
    netplay
        .values
        .insert(Id::NetplayHost, "192.168.3.20".into());
    netplay.values.insert(Id::Relay, "saopaulo".into());
    netplay.cursor = 4;
    let mut scraper = ready();
    scraper.open(Page::Games);
    scraper.open(Page::Scraper);
    scraper.scrape = crate::settings::Scrape {
        available: true,
        user: "douglas".into(),
        threads: 1,
        done: 612,
        total: 612,
        scraped: 563,
        missing: 49,
        outcome: Some("settings.scrape_done"),
        ..Default::default()
    };
    scraper.cursor = 5;
    let mut running = scraper.clone();
    running.scrape.running = true;
    running.scrape.outcome = None;
    running.scrape.done = 140;
    running.scrape.system = "Super Nintendo".into();
    let mut media = scraper.clone();
    media.open(Page::ScraperMedia);
    media.cursor = 2;
    let mut media_all = media.clone();
    media_all.values.insert(
        Id::ScraperMedia,
        "box,box3d,mix,screenshot,title,wheel,video,manual".into(),
    );
    media_all.cursor = 6;
    let mut scraper_all = scraper.clone();
    scraper_all.values = media_all.values.clone();
    scraper_all.cursor = 3;
    use crate::settings::storage::{Card, Confirm};
    let mut storage = ready();
    storage.open(Page::Storage);
    storage.values.insert(Id::Automount, "1".into());
    storage.storage.card = Some(Card {
        name: "settings.card_internal".into(),
        detail: "settings.card_detail|fs=ext4|used=@4.1 GB|total=@25.3 GB".into(),
        percent: 16,
    });
    storage.storage.second = Some(Card {
        name: "settings.card_external|label=EASYROMS".into(),
        detail: "settings.card_detail|fs=exfat|used=@41.2 GB|total=@119.0 GB".into(),
        percent: 35,
    });
    storage.storage.backup = Some("settings.backup_today|time=14:42".into());
    storage.cursor = 1;
    let mut storage_end = storage.clone();
    storage_end.cursor = 6;
    storage_end.storage.password = "Pl4yR00m".into();
    let mut storage_wifi = storage.clone();
    storage_wifi.storage.confirm = Some(Confirm::BackupWifi);
    let mut storage_backup = storage.clone();
    storage_backup.storage.confirm = Some(Confirm::Backup);
    let mut storage_reset = storage_end.clone();
    storage_reset.storage.confirm = Some(Confirm::ResetFinal);
    let mut storage_working = storage.clone();
    storage_working.storage.working = Some("settings.backing_up");
    let mut services_password = services.clone();
    services_password.cursor = services_password.row_of(Id::RootPassword);
    services_password.handle(Button::A);
    for button in [Button::A; 6] {
        services_password.handle(button);
    }
    let mut services_confirm = services_password.clone();
    services_confirm.handle(Button::Start);
    let mut storage_errors = storage.clone();
    storage_errors.storage.second.as_mut().unwrap().detail = "settings.card_errors".into();
    let mut storage_internal = storage.clone();
    storage_internal.storage.second = None;
    storage_internal.storage.backup = None;
    storage_internal.cursor = 0;
    // Unified storage off (cursor on its switch), on, and the question
    // before separating the cards.
    let mut storage_separate_cards = storage.clone();
    storage_separate_cards.cursor = 3;
    let mut storage_unified = storage.clone();
    storage_unified.values.insert(Id::MergedStorage, "1".into());
    storage_unified.storage.unified = Some(Card {
        name: "settings.card_unified|first=@64|second=@128 GB|total=@192 GB".into(),
        detail: "settings.used_total|used=@45.3 GB|total=@144.3 GB".into(),
        percent: 31,
    });
    storage_unified.cursor = 4;
    let mut storage_unified_top = storage_unified.clone();
    storage_unified_top.cursor = 0;
    let mut storage_separate = storage_unified.clone();
    storage_separate.storage.confirm = Some(Confirm::Separate);
    let mut unavailable = ready();
    unavailable.open(Page::Games);
    unavailable.open(Page::Scraper);
    let mut games = ready();
    let pair = |emulator: &str, core: &str, options: &[Id]| crate::settings::GameCore {
        emulator: emulator.into(),
        core: core.into(),
        default: false,
        options: options.to_vec(),
    };
    let options = [Id::Ratio, Id::Filter, Id::Autosave, Id::StateSlot];
    games.games.replace(vec![crate::settings::GameSystem {
        name: "snes".into(),
        fullname: "Super Nintendo".into(),
        cores: vec![
            pair("retroarch", "snes9x", &options),
            pair("retroarch", "bsnes", &options),
            pair("snes9x-sa", "snes9x-sa", &[]),
        ],
        saved: [(Id::Autosave, "1".to_owned()), (Id::StateSlot, "1".into())].into(),
        ..Default::default()
    }]);
    games.sync_games();
    games.open(Page::Games);
    let mut standalone = games.clone();
    standalone.complete(Id::Emulator, Ok("snes9x-sa".into()));
    standalone.cursor = 3;
    let mut raimport = ready();
    raimport.open(Page::System);
    raimport.open(Page::RaImport);
    let pairs = |items: &[(&str, &str)]| -> Vec<(String, String)> {
        items
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    };
    raimport.raimport.found = Some(crate::settings::raimport::Found {
        settings: 14,
        skipped: 9,
        cores: vec!["mGBA".into(), "Snes9x".into(), "FCEUmm".into()],
        overrides: 3,
        presets: 2,
        remaps: 1,
        apply: pairs(&[
            ("video_scale_integer", "true"),
            ("video_scale_integer_overscale", "true"),
            ("aspect_ratio_index", "23"),
            ("audio_latency", "64"),
            ("input_menu_toggle_gamepad_combo", "2"),
            ("config/mGBA/mGBA.cfg", "raimport.file_settings|count=3"),
            ("shaders/presets/mGBA/Game.slangp", "raimport.file_preset"),
        ]),
        ignored: pairs(&[
            ("video_driver", "raimport.why_blocked"),
            ("libretro_directory", "raimport.why_blocked"),
            ("audio_out_rate", "raimport.why_unknown"),
            ("config/Mupen64Plus-Next", "raimport.why_core"),
            ("shaders/crt-royale.slangp", "raimport.why_shader"),
        ]),
        ..Default::default()
    });
    raimport.cursor = 5;
    use crate::settings::roms::{Check, Scan, Status};
    let mut storage_roms = ready();
    storage_roms.open(Page::Storage);
    storage_roms.storage.card = Some(crate::settings::storage::Card {
        name: "settings.card_internal".into(),
        detail: "settings.card_parts|system=@6.4 GB|roms=@13.2 GB".into(),
        percent: 32,
    });
    storage_roms.storage.roms = Status::parse("LAYOUT=exfat\nROMS_FS=errors\n");
    storage_roms.cursor = 1;
    let mut roms = ready();
    roms.open(Page::Storage);
    roms.open(Page::Roms);
    roms.storage.roms = Status::parse("LAYOUT=ext4\n");
    roms.roms.scan = Some(Scan {
        check: Check::parse(
            "ROMS_FILES=1507\nROMS_MIB=7987\nSTORAGE_AFTER_MIB=8192\nROMS_PART_MIB=21504\n\
             RENAMES=3\nPOWER=ok\nRESULT=ok\n",
        ),
        names: vec![
            (
                "snes/Zelda: A Link to the Past.sfc".into(),
                "Zelda_ A Link to the Past.sfc".into(),
            ),
            ("gba/Mario & Luigi?.gba".into(), "Mario & Luigi_.gba".into()),
            (
                "n64/mario kart 64.z64".into(),
                "mario kart 64 (2).z64".into(),
            ),
        ],
        battery: Some((87, true)),
    });
    roms.cursor = 3;
    let mut roms_list = roms.clone();
    roms_list.cursor = 1;
    roms_list.handle(Button::A);
    assert_eq!(roms_list.page(), Page::RomsList);
    let mut roms_confirm = roms.clone();
    roms_confirm.handle(Button::A);
    let mut roms_armed = roms.clone();
    roms_armed.storage.roms = Status::parse("LAYOUT=migrating\nSTATE=armed\n");
    roms_armed.cursor = 0;
    let mut roms_exfat = roms.clone();
    roms_exfat.storage.roms =
        Status::parse("LAYOUT=exfat\nROMS_FS=repaired\nNOT_MIGRATED=/storage/roms-not-migrated\n");
    roms_exfat.cursor = 0;
    let mut raimport_list = raimport.clone();
    raimport_list.cursor = 3;
    raimport_list.handle(Button::A);
    assert_eq!(raimport_list.page(), Page::RaImportList);
    let mut sound = ready();
    sound.open(Page::Sound);
    let sink = "Built-in Audio Internal Speaker".to_owned();
    sound.options.insert(Id::Audio, vec![sink.clone()]);
    sound.values.insert(Id::Audio, sink);
    // Volume and brightness move through archr-levels; the sounds slider
    // still slides here.
    sound.values.insert(Id::Volume, "64".into());
    sound.cursor = 4;
    sound.handle(Button::R);
    sound.handle(Button::R);
    assert!(!sound.slides.is_empty() && sound.pending.is_none());
    let mut appearance = ready();
    appearance.values.insert(Id::Accent, "#FF6B4A".into());
    appearance.open(Page::Appearance);
    appearance.cursor = 4;
    let mut custom = appearance.clone();
    custom.handle(Button::A);
    assert_eq!(custom.page(), Page::AccentColor);
    let mut custom_value = custom.clone();
    custom_value.cursor = 2;
    let mut custom_hex = custom.clone();
    custom_hex.cursor = 3;
    let mut hex_keyboard = custom_hex.clone();
    hex_keyboard.handle(Button::A);
    assert_eq!(hex_keyboard.page(), Page::Keyboard);
    // The whole interface in a very light accent, as after saving it.
    let mut applied_light = ready();
    applied_light.values.insert(Id::Accent, "#FFE14D".into());
    applied_light.open(Page::Appearance);
    applied_light.cursor = 2;
    let mut applied_light_custom = applied_light.clone();
    applied_light_custom.handle(Button::A);
    applied_light_custom.cursor = 1;
    let mut mangohud = ready();
    mangohud.mangohud_supported = true;
    mangohud.values.insert(Id::Mangohud, "1".into());
    mangohud.open(Page::Games);
    mangohud.open(Page::Mangohud);
    mangohud.cursor = 2;
    let mut mangohud_items = mangohud.clone();
    mangohud_items
        .values
        .insert(Id::MangohudLayout, "detailed".into());
    mangohud_items.open(Page::MangohudItems);
    mangohud_items.cursor = 6;
    let mut mangohud_wide = mangohud.clone();
    for (id, value) in [
        (Id::MangohudLayout, "horizontal"),
        (Id::MangohudPosition, "bottom-center"),
        (Id::MangohudSize, "30"),
        (Id::MangohudAlpha, "100"),
        (Id::MangohudFps, "60"),
    ] {
        mangohud_wide.values.insert(id, value.into());
    }
    mangohud_wide.cursor = 4;
    let mut mangohud_custom = mangohud.clone();
    for (id, value) in [
        (Id::MangohudLayout, "custom"),
        (Id::MangohudItems, "fps,frametime,ram,battery,time,game"),
        (Id::MangohudPosition, "top-right"),
        (Id::MangohudSize, "18"),
        (Id::MangohudAlpha, "0"),
    ] {
        mangohud_custom.values.insert(id, value.into());
    }
    mangohud_custom.cursor = 3;
    let mut mangohud_off = mangohud.clone();
    mangohud_off.mangohud_supported = false;
    mangohud_off.values.insert(Id::Mangohud, "0".into());
    mangohud_off.cursor = 0;
    let mut games_mangohud = games.clone();
    games_mangohud.mangohud_supported = true;
    games_mangohud.cursor = 6;
    let at_renderer = |state: &mut Settings| {
        state.cursor = state
            .visible_rows()
            .iter()
            .position(|r| r.id == Id::GraphicsBackend)
            .unwrap();
    };
    let mut games_renderer = games.clone();
    games_renderer.vulkan_supported = true;
    games_renderer.complete(Id::GraphicsBackend, Ok("vulkan".into()));
    at_renderer(&mut games_renderer);
    let mut games_renderer_libmali = games.clone();
    at_renderer(&mut games_renderer_libmali);
    // Output resolution on a 1024x768 screen: the PSP (half by default).
    let mut games_output = ready();
    games_output.output_scale = Some(vec!["psp".into(), "pspminis".into()]);
    games_output
        .games
        .replace(vec![crate::settings::GameSystem {
            name: "psp".into(),
            fullname: "PlayStation Portable".into(),
            cores: vec![pair("ppsspp", "ppsspp-arch", &[Id::Autosave])],
            saved: [(Id::Autosave, "1".to_owned())].into(),
            ..Default::default()
        }]);
    games_output.sync_games();
    games_output.open(Page::Games);
    games_output.cursor = games_output
        .visible_rows()
        .iter()
        .position(|r| r.id == Id::OutputScale)
        .unwrap();
    let mut controls = ready();
    controls.open(Page::Controls);
    // Controls on an AISLPC RK3562 handheld: Vibration and Stick LEDs.
    let mut controls_hw = controls.clone();
    controls_hw.rumble_supported = true;
    controls_hw.leds_supported = true;
    controls_hw.cursor = 3;
    let mut rumble = controls_hw.clone();
    rumble.open(Page::Rumble);
    rumble.values.insert(Id::RumbleStrength, "70".into());
    rumble.cursor = 1;
    let mut rumble_off = rumble.clone();
    rumble_off.values.insert(Id::Rumble, "0".into());
    rumble_off.cursor = 0;
    let mut leds = controls_hw.clone();
    leds.open(Page::StickLeds);
    leds.values.insert(Id::LedsMode, "static".into());
    leds.values.insert(Id::LedsColor, "cyan".into());
    leds.cursor = 1;
    let mut leds_rainbow = controls_hw.clone();
    leds_rainbow.open(Page::StickLeds);
    let mut launcher_controls = controls.clone();
    launcher_controls.open(Page::LauncherControls);
    launcher_controls
        .values
        .insert(Id::Buttons, "B,A,X,Y,L1,R1,START".into());
    launcher_controls.cursor = 2;
    let mut launcher_press = launcher_controls.clone();
    launcher_press.cursor = 3;
    launcher_press.handle(Button::A);
    let mut hotkeys = controls.clone();
    hotkeys
        .values
        .extend(crate::settings::hotkeys::hotkey_values(|key| {
            (key == "key.dpad.events").then(|| "1".into())
        }));
    hotkeys.values.insert(Id::HotkeyOn(2), "0".into());
    hotkeys.open(Page::Hotkeys);
    hotkeys.cursor = 2;
    let mut hotkey_press = hotkeys.clone();
    hotkey_press.cursor = 4;
    hotkey_press.handle(Button::A);
    hotkey_press.captured(crate::pad::Pad::R1);
    let mut hotkey_conflict = hotkeys.clone();
    hotkey_conflict.handle(Button::A);
    hotkey_conflict.captured(crate::pad::Pad::A);
    let mut hotkey_modifier = hotkeys.clone();
    hotkey_modifier.cursor = 0;
    // Sound and display › Picture (Tela-imagem): a raised gamma, warm.
    let mut image = ready();
    image.open(Page::Image);
    image.values.insert(Id::Gamma, "1.10".into());
    image.values.insert(Id::ColorTemp, "4500".into());
    image.values.insert(Id::Saturation, "60".into());
    let mut all = savesync_pages();
    all.splice(
        0..0,
        [
            // First, so the list snaps to its scrolled end.
            ("storage-end", storage_end),
            ("sound-sliding", sound),
            ("imagem", image),
            ("wifi", wifi),
            ("wifi-searching-a", wifi_searching.clone()),
            ("wifi-searching-b", wifi_searching),
            ("wifi-empty-a", wifi_empty.clone()),
            ("wifi-empty-b", wifi_empty),
            ("bluetooth-searching-a", bt_searching.clone()),
            ("bluetooth-searching-b", bt_searching),
            ("password", password),
            ("forget", forget),
            ("connecting", connecting),
            ("wifi-rejoining", rejoining),
            ("wifi-joined", joined),
            ("wifi-rejoin-failed", rejoin_failed),
            ("bluetooth", bluetooth),
            ("bluetooth-forget", bt_forget),
            ("bluetooth-pairing", bt_pairing),
            ("bluetooth-off", bt_off),
            ("services", services),
            ("services_usb_internet", usb_internet),
            ("services_usb_fallback", usb_fallback),
            ("services_usb_rndis", usb_rndis),
            ("region", region),
            ("datetime", datetime),
            ("games", games),
            ("games-standalone", standalone),
            ("netplay", netplay),
            ("scraper", scraper),
            ("scraper-running", running),
            ("scraper-unavailable", unavailable),
            ("scraper-media", media),
            ("scraper-media-all", media_all),
            ("scraper-all-media", scraper_all),
            ("storage", storage),
            ("storage-internal", storage_internal),
            ("storage-unified-off", storage_separate_cards),
            ("storage-unified", storage_unified),
            ("storage-unified-top", storage_unified_top),
            ("storage-separate", storage_separate),
            ("storage-errors", storage_errors),
            ("storage-backup", storage_backup),
            ("storage-backup-wifi", storage_wifi),
            ("storage-reset-final", storage_reset),
            ("storage-working", storage_working),
            ("services-password", services_password),
            ("services-password-confirm", services_confirm),
            ("appearance-custom", appearance),
            ("custom", custom),
            ("custom-value", custom_value),
            ("custom-hex", custom_hex),
            ("custom-keyboard", hex_keyboard),
            ("applied-appearance", applied_light),
            ("applied-custom", applied_light_custom),
            ("mangohud", mangohud),
            ("mangohud-items", mangohud_items),
            ("mangohud-wide", mangohud_wide),
            ("mangohud-custom", mangohud_custom),
            ("mangohud-unsupported", mangohud_off),
            ("games-mangohud", games_mangohud),
            ("games-renderer", games_renderer),
            ("games-renderer-libmali", games_renderer_libmali),
            ("games-output-scale", games_output),
            ("controls", controls),
            ("controles-hw", controls_hw),
            ("vibracao", rumble),
            ("vibracao-desligada", rumble_off),
            ("leds-analogicos", leds),
            ("leds-analogicos-arcoiris", leds_rainbow),
            ("controls-launcher", launcher_controls),
            ("controls-launcher-press", launcher_press),
            ("controls-hotkeys", hotkeys),
            ("controls-hotkeys-modifier", hotkey_modifier),
            ("controls-hotkeys-press", hotkey_press),
            ("controls-hotkeys-conflict", hotkey_conflict),
            ("raimport", raimport),
            ("raimport-list", raimport_list),
            ("storage-roms", storage_roms),
            ("roms", roms),
            ("roms-list", roms_list),
            ("roms-confirm", roms_confirm),
            ("roms-armed", roms_armed),
            ("roms-exfat", roms_exfat),
        ],
    );
    // Settings › Library (the old Config-launcher's lists).
    let mut launcher = ready();
    launcher.open(Page::Launcher);
    launcher.launcher_facts(crate::settings::launcher::Facts {
        games: 1284,
        missing: 12,
        cover_bytes: 142 * 1024 * 1024,
        hidden: 2,
        recent: 5,
        synced: Some(std::time::SystemTime::now() - Duration::from_secs(2 * 3600 + 60)),
        version: "1241a58".into(),
        semver: String::new(),
    });
    let mut launcher_ask = launcher.clone();
    launcher_ask.cursor = 1;
    launcher_ask.launcher.confirm = Some(Id::PruneMissing);
    let mut launcher_done = launcher.clone();
    launcher_done.cursor = 1;
    launcher_done.note("launcher.pruned|count=4".into());
    // System, its top and its maintenance (Config-launcher-fim before).
    let mut system = ready();
    system.open(Page::System);
    system.launcher_facts(crate::settings::launcher::Facts {
        games: 1284,
        missing: 12,
        cover_bytes: 142 * 1024 * 1024,
        hidden: 2,
        recent: 5,
        synced: Some(std::time::SystemTime::now() - Duration::from_secs(2 * 3600 + 60)),
        version: "1241a58".into(),
        semver: String::new(),
    });
    system.values.insert(Id::Update, "20261130".into());
    let mut system_end = system.clone();
    system_end.cursor = system_end.row_of(Id::RestartLauncher);
    // The root's new pages, in their mockups' state.
    let mut network = ready();
    network.open(Page::Network);
    network.values.insert(Id::WifiSwitch, "1".into());
    network.values.insert(Id::Samba, "1".into());
    network.networks = vec![crate::settings::network::Network {
        ssid: "MinhaCasa".into(),
        security: "psk".into(),
        signal: 80,
        connected: true,
        known: true,
    }];
    network.host = "archr".into();
    let mut power = ready();
    power.open(Page::Power);
    // Reset battery gauge (#132): the row where the console can, its
    // question with Cancel in focus and with Reset, the unplug notice and
    // the wait while the console turns off.
    let reset = |dialog| {
        let mut state = power.clone();
        state.battery.available = Some(true);
        state.cursor = state.row_of(Id::BatteryReset);
        state.battery.dialog = dialog;
        state
    };
    use crate::settings::battery::Dialog;
    let power_reset_row = reset(None);
    let power_reset = reset(Some(Dialog::Confirm { on_reset: false }));
    let power_reset_focus = reset(Some(Dialog::Confirm { on_reset: true }));
    let power_unplug = reset(Some(Dialog::Unplug));
    let power_off = reset(Some(Dialog::PoweringOff));
    let mut idle = power.clone();
    idle.open(Page::IdleScreen);
    let mut performance = ready();
    performance.turbo_supported = true;
    performance.open(Page::Performance);
    performance.values.insert(Id::Gpu, "panfrost".into());
    let mut performance_end = performance.clone();
    performance_end.cursor = performance_end.row_of(Id::InGameLink);
    let mut games_all = ready();
    games_all.compat_supported = true;
    games_all.open(Page::Games);
    games_all.cursor = games_all.row_of(Id::NetplayLink);
    all.extend([
        ("config-launcher-aviso", launcher_done),
        ("config-launcher", launcher),
        ("config-launcher-pergunta", launcher_ask),
        ("config-sistema", system),
        ("config-sistema-manutencao", system_end),
        ("config-rede", network),
        ("config-energia", power),
        ("config-energia-zerar-linha", power_reset_row),
        ("config-energia-zerar", power_reset),
        ("config-energia-zerar-foco", power_reset_focus),
        ("config-energia-desconectar", power_unplug),
        ("config-energia-desligando", power_off),
        ("config-inatividade", idle),
        ("config-desempenho", performance),
        ("config-desempenho-fim", performance_end),
        ("config-jogos-todos", games_all),
    ]);
    all.into_iter().chain(lists()).collect()
}
/// Lista-media and Lista-longa: the row's mark and hint, the panel on the
/// SNES cores, the pages of time zones and of systems.
fn lists() -> Vec<(&'static str, Settings)> {
    let mut region = ready();
    region.open(Page::Region);
    let zones = [
        ("Africa/Cairo", "UTC+2"),
        ("Africa/Johannesburg", "UTC+2"),
        ("Africa/Lagos", "UTC+1"),
        ("America/Argentina/Buenos_Aires", "UTC-3"),
        ("America/Bogota", "UTC-5"),
        ("America/Chicago", "UTC-6"),
        ("America/Fortaleza", "UTC-3"),
        ("America/Los_Angeles", "UTC-8"),
        ("America/Manaus", "UTC-4"),
        ("America/Mexico_City", "UTC-6"),
        ("America/New_York", "UTC-5"),
        ("America/Noronha", "UTC-2"),
        ("America/Recife", "UTC-3"),
        ("America/Santiago", "UTC-4"),
        ("America/Sao_Paulo", "UTC-3"),
        ("America/St_Johns", "UTC-3:30"),
        ("America/Toronto", "UTC-5"),
        ("Asia/Dubai", "UTC+4"),
        ("Asia/Kolkata", "UTC+5:30"),
        ("Asia/Tokyo", "UTC+9"),
        ("Atlantic/Azores", "UTC-1"),
        ("Australia/Sydney", "UTC+10"),
        ("Europe/Lisbon", "UTC"),
        ("Europe/London", "UTC"),
        ("Europe/Madrid", "UTC+1"),
        ("Europe/Moscow", "UTC+3"),
        ("Pacific/Auckland", "UTC+12"),
        ("UTC", "UTC"),
    ];
    for (zone, offset) in zones {
        region
            .notes
            .insert((Id::Timezone, zone.into()), offset.into());
    }
    let zones: Vec<String> = zones.iter().map(|(zone, _)| (*zone).into()).collect();
    region.options.insert(Id::Timezone, zones);
    region
        .values
        .insert(Id::Timezone, "America/Sao_Paulo".into());
    region.cursor = 1;
    let mut timezone = region.clone();
    timezone.handle(Button::A);
    let pair = |emulator: &str, core: &str, default: bool| crate::settings::GameCore {
        emulator: emulator.into(),
        core: core.into(),
        default,
        options: vec![Id::Ratio, Id::Filter],
    };
    let snes = [
        "snes9x",
        "snes9x2010",
        "snes9x2005",
        "snes9x2005_plus",
        "snes9x2002",
        "bsnes",
        "bsnes_hd_beta",
        "mesen-s",
        "beetle_supafaust",
    ];
    let mut systems = vec![crate::settings::GameSystem {
        name: "snes".into(),
        fullname: "Super Nintendo".into(),
        manufacturer: "Nintendo".into(),
        games: 42,
        cores: snes
            .iter()
            .map(|core| pair("retroarch", core, *core == "snes9x"))
            .chain([pair("snes9x-sa", "snes9x-sa", false)])
            .collect(),
        ..Default::default()
    }];
    for (name, fullname, maker, games) in [
        ("nes", "Nintendo Entertainment System", "Nintendo", 61),
        ("gb", "Game Boy", "Nintendo", 18),
        ("gbc", "Game Boy Color", "Nintendo", 12),
        ("gba", "Game Boy Advance", "Nintendo", 35),
        ("n64", "Nintendo 64", "Nintendo", 9),
        ("nds", "Nintendo DS", "Nintendo", 4),
        ("fds", "Famicom Disk System", "Nintendo", 0),
        ("virtualboy", "Virtual Boy", "Nintendo", 0),
        ("megadrive", "Mega Drive", "Sega", 27),
        ("mastersystem", "Master System", "Sega", 8),
        ("gamegear", "Game Gear", "Sega", 6),
        ("segacd", "Sega CD", "Sega", 2),
        ("psx", "PlayStation", "Sony", 14),
        ("psp", "PlayStation Portable", "Sony", 3),
        ("pcengine", "PC Engine", "NEC", 5),
        ("pcenginecd", "PC Engine CD", "NEC", 1),
        ("atari2600", "Atari 2600", "Atari", 20),
        ("atarilynx", "Atari Lynx", "Atari", 2),
        ("3do", "3DO Interactive Multiplayer", "Panasonic", 0),
        ("ports", "Ports", "", 7),
    ] {
        systems.push(crate::settings::GameSystem {
            name: name.into(),
            fullname: fullname.into(),
            manufacturer: maker.into(),
            games,
            cores: vec![pair("retroarch", &format!("{name}-core"), true)],
            ..Default::default()
        });
    }
    let mut games = ready();
    games.games.replace(systems);
    games.sync_games();
    games.open(Page::Games);
    let at = |state: &Settings, id| {
        state
            .visible_rows()
            .iter()
            .position(|r| r.id == id)
            .unwrap()
    };
    let mut core = games.clone();
    core.cursor = at(&core, Id::Core);
    core.handle(Button::A);
    core.handle(Button::Down);
    let mut system = games.clone();
    system.cursor = at(&system, Id::GameSystem);
    system.handle(Button::A);
    // Network › USB cable function: the row (no arrows) and its list.
    let mut usb_row = ready();
    usb_row.open(Page::Network);
    usb_row.values.insert(Id::UsbMode, "disabled".into());
    usb_row.cursor = usb_row.row_of(Id::UsbMode);
    let mut usb_list = usb_row.clone();
    usb_list.handle(Button::A);
    usb_list.handle(Button::Down);
    usb_list.handle(Button::Down);
    vec![
        ("list-usb-row", usb_row),
        ("list-usb-mode", usb_list),
        ("list-region-hint", region),
        ("list-timezone", timezone),
        ("list-games-core", core),
        ("list-games-system", system),
    ]
}
#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR required"]
fn capture_network_and_games_pages() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_SETTINGS_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let theme = Theme::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes/default"),
    );
    let theme = theme.fitted(capture_size().0, capture_size().1);
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(name),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    let languages =
        std::env::var("ARCHR_SETTINGS_CAPTURE_LANGUAGES").unwrap_or_else(|_| "pt_BR,ru".into());
    for language in languages.split(',') {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        for (name, mut state) in pages() {
            if state.page() == Page::Region {
                let code = match ui.shell.catalog.language() {
                    "en" => "en_US",
                    "es" => "es_ES",
                    "ru" => "ru_RU",
                    "de" => "de_DE",
                    code => code,
                };
                state.values.insert(Id::Language, code.into());
            }
            ui.canvas.set_draw_color(color(theme.background));
            ui.canvas.clear();
            let look = if name.starts_with("applied-") {
                state.appearance().apply(&theme)
            } else {
                theme.clone()
            };
            // The search dots are drawn at two points of their loop.
            ui.frame.now =
                ui.born + Duration::from_millis(if name.ends_with("-b") { 840 } else { 480 });
            // Twice: dialogs fade in, so the second frame shows them settled.
            for _ in 0..2 {
                ui.canvas.set_draw_color(color(look.background));
                ui.canvas.clear();
                ui.settings_page(&state, &look).unwrap();
                ui.snap_animations();
            }
            save(&mut ui, format!("{name}-{language}.png"));
        }
        struct Home(Vec<archr_index::cache::SystemEntry>);
        impl crate::state::DataSource for Home {
            fn systems(&self) -> &[archr_index::cache::SystemEntry] {
                &self.0
            }
            fn games(&self, _: &str) -> &[archr_index::Game] {
                &[]
            }
            fn origin(&self, _: &str, _: usize) -> Option<(String, usize)> {
                None
            }
            fn cores(&self, _: &str) -> Vec<(String, String)> {
                Vec::new()
            }
            fn current_core(&self, _: &str, _: usize) -> Option<(String, String)> {
                None
            }
        }
        let systems = [
            ("gba", "Game Boy Advance", 146),
            ("snes", "Super Nintendo", 213),
            ("megadrive", "Mega Drive", 98),
            ("n64", "Nintendo 64", 41),
        ]
        .map(
            |(name, fullname, game_count)| archr_index::cache::SystemEntry {
                name: name.into(),
                fullname: fullname.into(),
                game_count,
                dir_mtime: 0,
                source_fingerprint: 0,
            },
        );
        let home = Home(systems.to_vec());
        let app = crate::state::App::new(10);
        for (name, accent) in [
            ("light", "#FFE14D"),
            ("dark", "#1B2A6B"),
            ("coral", "#FF6B4A"),
        ] {
            let look = Appearance {
                accent: accent.into(),
                ..Appearance::default()
            }
            .apply(&theme);
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw(&app, &home, &look, None).unwrap();
            }
            save(&mut ui, format!("home-{name}-{language}.png"));
        }
        let mut moonlight = crate::moonlight::State::new(capture_size());
        moonlight.busy = false;
        moonlight.keyboard = Some(crate::keyboard::Keyboard::new(
            crate::keyboard::Mode::Ipv4,
            "192.168.3.2".into(),
        ));
        ui.canvas.set_draw_color(color(theme.background));
        ui.canvas.clear();
        ui.moonlight_page(&moonlight, &theme).unwrap();
        save(&mut ui, format!("moonlight-keyboard-{language}.png"));
    }
}

/// A small library for the browsing screens.
struct Shelf {
    systems: Vec<archr_index::cache::SystemEntry>,
    games: Vec<archr_index::Game>,
    /// Each game's folder; the list shows folders when there are any.
    dirs: Vec<&'static str>,
}
impl Shelf {
    fn new() -> Self {
        let systems = [
            ("gba", "Game Boy Advance", 146),
            ("snes", "Super Nintendo", 213),
            ("megadrive", "Mega Drive", 98),
            ("n64", "Nintendo 64", 41),
            ("psx", "PlayStation", 64),
            ("nes", "Nintendo Entertainment System", 120),
        ]
        .map(
            |(name, fullname, game_count)| archr_index::cache::SystemEntry {
                name: name.into(),
                fullname: fullname.into(),
                game_count,
                dir_mtime: 0,
                source_fingerprint: 0,
            },
        )
        .to_vec();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let games = [
            "Chrono Trigger",
            "Donkey Kong Country",
            "F-Zero",
            "Kirby Super Star",
            "Mega Man X",
            "Super Mario World",
            "Super Metroid",
            "The Legend of Zelda: A Link to the Past",
            "Yoshi's Island",
        ]
        .iter()
        .enumerate()
        .map(|(n, name)| archr_index::Game {
            path: format!("{name}.sfc").into(),
            name: (*name).into(),
            image: None,
            video: None,
            favorite: n == 5,
            last_played: (n == 3).then(|| now - 3 * 86_400),
            year: Some(1990 + n as u16),
            players: Some("1-2".into()),
            details: archr_index::Details {
                description: "Ataque os oito Mavericks e enfrente Sigma. \
                              Атакуйте восемь Мавериков и сразитесь с Сигмой. "
                    .repeat(4),
                genre: "Platform".into(),
                developer: "Capcom".into(),
                publisher: "Capcom".into(),
                rating: Some(80),
                ..Default::default()
            },
        })
        .collect();
        Self {
            systems,
            games,
            dirs: Vec::new(),
        }
    }
}
impl crate::state::DataSource for Shelf {
    fn systems(&self) -> &[archr_index::cache::SystemEntry] {
        &self.systems
    }
    fn games(&self, system: &str) -> &[archr_index::Game] {
        if system == "snes" {
            &self.games
        } else {
            &[]
        }
    }
    fn origin(&self, system: &str, game: usize) -> Option<(String, usize)> {
        Some((system.into(), game))
    }
    fn manufacturer(&self, system: &str) -> Option<(&str, &str)> {
        (system == "snes").then_some(("Nintendo", "1990"))
    }
    fn cores(&self, _: &str) -> Vec<(String, String)> {
        Vec::new()
    }
    fn current_core(&self, _: &str, _: usize) -> Option<(String, String)> {
        None
    }
    fn folders(&self, _: &str) -> Vec<&str> {
        self.dirs.clone()
    }
    fn shows_folders(&self, _: &str) -> bool {
        !self.dirs.is_empty()
    }
}
/// A stand-in box art: a dusk gradient with a sun and a horizon.
fn box_art(
    creator: &sdl2::render::TextureCreator<sdl2::video::WindowContext>,
) -> sdl2::render::Texture<'_> {
    let (w, h) = (300u32, 420u32);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let t = y as f32 / h as f32;
            let (dx, dy) = (x as f32 - 150., y as f32 - 190.);
            let sun = dx.hypot(dy) < 70.;
            let ground = y > 300;
            let [r, g, b] = if sun {
                [250, 192, 74]
            } else if ground {
                [27, 42, 107]
            } else {
                [
                    (122. + 120. * t) as u8,
                    (59. + 60. * t) as u8,
                    (47. + 20. * t) as u8,
                ]
            };
            pixels.extend([r, g, b, 255]);
        }
    }
    let mut texture = creator
        .create_texture_static(sdl2::pixels::PixelFormatEnum::RGBA32, w, h)
        .unwrap();
    texture.update(None, &pixels, (w * 4) as usize).unwrap();
    texture.set_blend_mode(sdl2::render::BlendMode::Blend);
    texture
}

#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR required"]
fn capture_views() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_SETTINGS_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let cover = box_art(&creator);
    let shelf = Shelf::new();
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(name),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    let languages =
        std::env::var("ARCHR_SETTINGS_CAPTURE_LANGUAGES").unwrap_or_else(|_| "pt_BR,ru".into());
    let views = std::env::var("ARCHR_CAPTURE_VIEWS")
        .unwrap_or_else(|_| "default:lista,default:vitrine".into());
    for spec in views.split(',') {
        // folder:view, or folder:view:noart for a library without pictures.
        let mut parts = spec.split(':');
        let (folder, view) = (parts.next().unwrap(), parts.next().unwrap());
        let noart = parts.next() == Some("noart");
        // A folder may also be a theme outside the repository (absolute path).
        let label = std::path::Path::new(folder)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(folder);
        let default = themes.join("default");
        let theme = Theme::load_over(&themes.join(folder), &Theme::load(&default));
        let mut theme = theme.fitted(capture_size().0, capture_size().1);
        theme.active_view = view.into();
        let empty = output.join("no-art");
        ui.theme_dir = Some(if noart {
            empty.clone()
        } else {
            themes.join(folder)
        });
        ui.default_theme_dir = Some(if noart { empty } else { default });
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        let view_id = view;
        let view = &*format!("{view}{}", if noart { "-noart" } else { "" });
        for language in languages.split(',') {
            ui.shell.catalog =
                I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
            let mut app = crate::state::App::new(10);
            app.set_view(&theme.view(view_id));
            app.cursor = 1;
            // System art loads on the worker after the first frame.
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                ui.tick();
                ui.snap_animations();
                ui.draw(&app, &shelf, &theme, None).unwrap();
                std::thread::sleep(Duration::from_millis(20));
            }
            save(&mut ui, format!("{label}-{view}-systems-{language}.png"));
            // Frames in the middle of each motion, to prove they exist.
            let midway = |ui: &mut Ui, app: &crate::state::App, art, wait: u64, name: &str| {
                ui.draw(app, &shelf, &theme, art).unwrap();
                std::thread::sleep(Duration::from_millis(wait));
                ui.draw(app, &shelf, &theme, art).unwrap();
                assert!(ui.animating(), "{name} is still moving");
                save(ui, format!("{label}-{view}-{name}-{language}.png"));
            };
            ui.start_opening();
            midway(&mut ui, &app, None, 110, "opening-mid");
            ui.snap_animations();
            app.cursor = 1;
            app.handle(crate::state::Button::A, &shelf);
            app.cursor = 3;
            midway(&mut ui, &app, Some(&cover), 80, "slide-mid");
            for (name, art) in [("games", Some(&cover)), ("games-nocover", None)] {
                for _ in 0..2 {
                    ui.snap_animations();
                    ui.draw(&app, &shelf, &theme, art).unwrap();
                }
                save(&mut ui, format!("{label}-{view}-{name}-{language}.png"));
            }
            // The ROMs partition went read-only: the footer says so.
            if let Some(status) = &mut ui.shell.status {
                status.roms = Some("roms.alert_readonly");
            }
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw(&app, &shelf, &theme, Some(&cover)).unwrap();
            }
            save(
                &mut ui,
                format!("{label}-{view}-games-alert-{language}.png"),
            );
            if let Some(status) = &mut ui.shell.status {
                status.roms = None;
            }
            ui.snap_animations();
            ui.draw(&app, &shelf, &theme, Some(&cover)).unwrap();
            app.cursor = 4;
            midway(&mut ui, &app, None, 90, "crossfade-mid");
            ui.snap_animations();
            app.cursor = 3;
            ui.draw(&app, &shelf, &theme, Some(&cover)).unwrap();
            app.handle(crate::state::Button::Y, &shelf);
            midway(&mut ui, &app, Some(&cover), 60, "dialog-mid");
            ui.snap_animations();
            ui.draw(&app, &shelf, &theme, Some(&cover)).unwrap();
            save(&mut ui, format!("{label}-{view}-dialog-{language}.png"));
            // The details screen of the game under the cursor.
            let browsing = std::mem::replace(
                &mut app.screen,
                crate::state::Screen::Details {
                    system: "snes".into(),
                    game: 4,
                },
            );
            let art = crate::render::Art {
                cover: Some(&cover),
                ..Default::default()
            };
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw_with_settings(&app, &shelf, &theme, art, None)
                    .unwrap();
            }
            save(&mut ui, format!("{label}-{view}-details-{language}.png"));
            // The Start menu with a module's tile (and its live value) and
            // shortcut: a tile, then each shortcut, selected.
            let entry = |id: &str, label: &str| crate::modules::Entry {
                id: id.into(),
                label: label.into(),
                icon: None,
                target: crate::modules::Target::Action("a".into()),
            };
            let mut modules = crate::modules::View {
                modules: vec![crate::modules::Module {
                    id: "clima".into(),
                    enabled: true,
                    granted: true,
                    tiles: vec![entry("t", "Clima")],
                    shortcuts: vec![entry("s", "Clima")],
                    ..Default::default()
                }],
                ..Default::default()
            };
            modules
                .values
                .insert(("clima".into(), "tile:t".into()), "24 °C".into());
            app.modules = std::sync::Arc::new(modules);
            let hub = |row, tile, shortcut| crate::state::Screen::StartHub {
                row,
                tile,
                shortcut,
            };
            for (name, screen) in [("hub-tile", hub(0, 2, 0))]
                .into_iter()
                .chain((0..7).map(|n| ("hub-shortcut", hub(1, 0, n))))
                .chain([("hub-module", hub(0, 3, 0))])
                .enumerate()
                .map(|(n, (name, screen))| (format!("{name}{}", n.saturating_sub(1)), screen))
            {
                app.screen = screen;
                for _ in 0..2 {
                    ui.snap_animations();
                    ui.draw(&app, &shelf, &theme, None).unwrap();
                }
                save(&mut ui, format!("{label}-{view}-{name}-{language}.png"));
            }
            app.modules = Default::default();
            app.screen = browsing;
            // Appearance with this theme installed and active.
            let mut look = ready();
            look.base_theme = theme.clone();
            look.values.insert(Id::Theme, folder.into());
            look.values.insert(Id::View, view_id.into());
            look.theme_names.insert(folder.into(), theme.name.clone());
            look.open(Page::Appearance);
            // On the View row, so the accent dots show unhighlighted.
            look.cursor = 3;
            ui.canvas.set_draw_color(color(theme.background));
            ui.canvas.clear();
            ui.settings_page(&look, &look.appearance().apply(&theme))
                .unwrap();
            save(&mut ui, format!("{label}-{view}-appearance-{language}.png"));
        }
    }
}

/// Achievements page states (Config-ra) and its sign-in keyboard.
fn cheevos_pages() -> Vec<(&'static str, Settings)> {
    let mut base = ready();
    base.values.insert(Id::Cheevos, "1".into());
    base.options.insert(
        Id::CheevosSound,
        vec!["none".into(), "unlock".into(), "zelda".into()],
    );
    base.open(Page::Achievements);
    let signed_out = base.clone();
    let mut off = base.clone();
    off.values.insert(Id::Cheevos, "0".into());
    let mut signed_in = base.clone();
    signed_in.cheevos.user = "douglas".into();
    signed_in.cheevos.profile = Some(crate::settings::cheevos::Profile {
        points: 1240,
        softcore: 87,
        ..Default::default()
    });
    for id in [Id::CheevosHardcore, Id::CheevosVerbose] {
        signed_in.values.insert(id, "1".into());
    }
    let mut scrolled = signed_in.clone();
    scrolled.cursor = scrolled.visible_rows().len() - 1;
    let mut user = base.clone();
    user.cursor = 1;
    user.handle(Button::A);
    user.keyboard = Some(crate::keyboard::Keyboard::new(
        crate::keyboard::Mode::Text,
        "douglas".into(),
    ));
    let mut password = user.clone();
    password.handle(Button::Start);
    for button in [Button::A; 6] {
        password.handle(button);
    }
    let mut verifying = base.clone();
    verifying.cheevos.verifying = true;
    verifying.cursor = 1;
    // The web API key row: missing, saved (the card gains its extras),
    // refused, its keyboard, and a session the service no longer accepts.
    let mut keyed = signed_in.clone();
    keyed.cheevos.web_key = true;
    if let Some(profile) = keyed.cheevos.profile.as_mut() {
        profile.since = "2021".into();
        profile.last_game = "Super Mario World".into();
    }
    keyed.cursor = 2;
    let mut refused = signed_in.clone();
    refused.cheevos.web_key = true;
    refused.cheevos.key_refused = true;
    refused.cursor = 2;
    let mut key_keyboard = signed_in.clone();
    key_keyboard.cursor = 2;
    key_keyboard.handle(Button::A);
    for button in [Button::A; 8] {
        key_keyboard.handle(button);
    }
    let mut expired = keyed.clone();
    expired.cheevos.expired = true;
    let mut offline = signed_in.clone();
    offline.cheevos.user = "Archer".into();
    offline.cheevos.profile = Some(crate::settings::cheevos::Profile {
        points: 1420,
        softcore: 860,
        since: "2024".into(),
        last_game: "Super Mario World".into(),
    });
    offline.cheevos.offline = crate::settings::cheevos::Offline {
        user: "Archer".into(),
        game: "Super Mario World".into(),
        ready: true,
        pending: 2,
        sync_time: "13:48".into(),
        today: true,
        ..Default::default()
    };
    offline.values.insert(Id::CheevosHardcore, "0".into());
    offline.values.insert(Id::CheevosOffline, "1".into());
    offline.values.insert(Id::CheevosRichPresence, "1".into());
    offline.cursor = 4;
    let mut hardcore = offline.clone();
    hardcore.values.insert(Id::CheevosHardcore, "1".into());
    hardcore.cursor = 3;
    let mut disabled = offline.clone();
    disabled.values.insert(Id::CheevosOffline, "0".into());
    disabled.cheevos.offline = Default::default();
    vec![
        ("offline", offline),
        ("hardcore", hardcore),
        ("desativado", disabled),
        ("conquistas-chave-ausente", {
            let mut s = signed_in.clone();
            s.cursor = 2;
            s
        }),
        ("conquistas-chave-informada", keyed),
        ("conquistas-chave-recusada", refused),
        ("conquistas-teclado-chave", key_keyboard),
        ("conquistas-sessao-expirada", expired),
        ("conquistas-deslogado", signed_out),
        ("conquistas-desligado", off),
        ("conquistas-logado", signed_in),
        ("conquistas-logado-fim", scrolled),
        ("conquistas-teclado-usuario", user),
        ("conquistas-teclado-senha", password),
        ("conquistas-verificando", verifying),
    ]
}
#[test]
#[ignore = "manual capture, ARCHR_CHEEVOS_CAPTURE_DIR required"]
fn capture_achievements() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_CHEEVOS_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let pilot = std::env::var_os("ARCHR_CHEEVOS_PILOT").is_some();
    let theme = Theme::load(&themes.join("default"));
    let theme = if pilot {
        Theme::load_over(&themes.join("ellegance"), &theme)
    } else {
        theme
    };
    let theme = theme.fitted(capture_size().0, capture_size().1);
    ui.theme_dir = Some(themes.join(if pilot { "ellegance" } else { "default" }));
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    if pilot {
        ui.set_motion(crate::motion::Motion::Off);
        let mut status = crate::status::Status::new(None, Instant::now());
        status.clock = "14:32".into();
        status.battery = Some(crate::status::Battery {
            percent: 87,
            charging: false,
        });
        ui.shell.status = Some(status);
    }
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(name),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    // Badges as the lookup leaves them on disk: a few coloured squares.
    let badge_dir = tempfile::tempdir().unwrap();
    let badge = |n: u8, gray: bool| {
        let path = badge_dir.path().join(format!("{n}.png"));
        let rgb = if gray {
            [90, 96, 104]
        } else {
            [40 + n * 30, 160, 255 - n * 25]
        };
        image::RgbaImage::from_fn(64, 64, |x, y| {
            let edge = x < 6 || y < 6 || x > 57 || y > 57;
            let c = if edge { rgb.map(|v| v / 2) } else { rgb };
            image::Rgba([c[0], c[1], c[2], 255])
        })
        .save(&path)
        .unwrap();
        path
    };
    let item =
        |title: &str, description: &str, points: u64, unlocked: bool, badge| crate::cheevos::Item {
            title: title.into(),
            description: description.into(),
            points,
            unlocked,
            badge,
        };
    let sheet = crate::cheevos::Sheet {
        fetch: crate::cheevos::Fetch::Fresh,
        hardcore: true,
        items: vec![
            item("Começo de jornada", "Termine a primeira fase", 5, true, Some(badge(1, false))),
            item("Caça às moedas", "Junte 100 moedas numa fase", 10, true, Some(badge(2, false))),
            item("Mundo das estrelas", "Abra a Estrada Estelar", 25, false, Some(badge(3, true))),
            item("Sem uma vida perdida", "Termine o mundo 1 sem morrer", 25, false, None),
            item(
                "Segredo do castelo",
                "Ache a saída secreta do castelo de Bowser sem usar a capa nem o Yoshi em nenhum momento",
                10,
                false,
                None,
            ),
            item("Все звёзды", "Соберите все звёзды в Мире звёзд", 50, false, None),
            item("Último", "Página dois", 1, false, None),
        ],
    };
    let mut badges =
        crate::covers::CoverCache::new(&creator, badge_dir.path().join("thumbs"), 36, 36);
    let wanted: Vec<_> = sheet.items.iter().filter_map(|i| i.badge.clone()).collect();
    let deadline = Instant::now() + Duration::from_secs(3);
    while wanted.iter().any(|p| badges.peek(p).is_none()) && Instant::now() < deadline {
        badges.request(&wanted);
        badges.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    let shelf = Shelf::new();
    for language in ["pt_BR", "ru", "es", "en", "de", "zh_CN"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        if pilot {
            // Long labels can otherwise silently turn into "Unavailable".
            let mut view = View {
                ui: &mut ui,
                theme: &theme,
            };
            for (key, width, size, face) in [
                ("settings.ra_prepare", 276., 12., Face::Regular),
                ("settings.ra_ready", 183., 13., Face::Semibold),
                ("settings.ra_suspended", 183., 13., Face::Semibold),
                ("settings.ra_pending", 174., 13., Face::Semibold),
                ("settings.ra_not_ready", 183., 13., Face::Semibold),
            ] {
                let expected = view.tr(key);
                let (lines, _, _) = view
                    .fit((0., 0., width, 18.), &expected, size, face)
                    .unwrap();
                assert_eq!(lines.join(" "), expected, "{language} {key}");
            }
        }
        for (name, state) in cheevos_pages() {
            if pilot {
                if !matches!(name, "offline" | "hardcore" | "desativado") {
                    continue;
                }
                ui.shell.status.as_mut().unwrap().wifi = if name == "offline" {
                    crate::status::Radio::On
                } else {
                    crate::status::Radio::Connected
                };
            }
            // Each state is a fresh page, not a switch flipped on the last one.
            ui.switches.clear();
            ui.snap_animations();
            ui.canvas.set_draw_color(color(theme.background));
            ui.canvas.clear();
            ui.settings_page(&state, &theme).unwrap();
            save(&mut ui, format!("{name}-{language}.png"));
        }
        if pilot {
            continue;
        }
        // The game screen (RA-jogo) and the game menu that opens it.
        let mut app = crate::state::App::new(1);
        app.set_view(&theme.view(&theme.active_view));
        app.cheevos = true;
        app.screen = crate::state::Screen::games("snes");
        app.cursor = 5;
        app.handle(Button::Y, &shelf);
        app.cursor = 1;
        let art = crate::render::Art {
            badges: Some(&badges),
            ..Default::default()
        };
        let frame = |ui: &mut Ui, app: &crate::state::App, name: &str| {
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw_with_settings(app, &shelf, &theme, art, None)
                    .unwrap();
            }
            save(ui, format!("{name}-{language}.png"));
        };
        frame(&mut ui, &app, "jogo-menu");
        app.handle(Button::A, &shelf);
        frame(&mut ui, &app, "jogo-carregando");
        app.sheet = sheet.clone();
        app.cursor = 1;
        frame(&mut ui, &app, "jogo-conquistas");
        app.sheet_page = ui.achievements_page;
        app.handle(Button::R, &shelf);
        app.sheet.fetch = crate::cheevos::Fetch::Saved;
        frame(&mut ui, &app, "jogo-conquistas-pagina2");
        app.sheet = crate::cheevos::Sheet {
            fetch: crate::cheevos::Fetch::Failed("cheevos.unsupported"),
            ..Default::default()
        };
        frame(&mut ui, &app, "jogo-sem-formato");
    }
}
/// A theme's preview as GitHub would serve it: its own colours, a list and a cover.
fn store_preview(
    dir: &std::path::Path,
    name: &str,
    colors: ([u8; 3], [u8; 3], [u8; 3]),
) -> std::path::PathBuf {
    let (back, ink, accent) = colors;
    let path = dir.join(format!("{name}.png"));
    image::RgbaImage::from_fn(640, 480, |x, y| {
        let row = (y as i32 - 70) / 44;
        let c = if (412..600).contains(&x) && (80..380).contains(&y) {
            ink.map(|v| v / 2 + back[0] / 4)
        } else if (30..380).contains(&x)
            && (70..334).contains(&(y as i32))
            && (y as i32 - 70) % 44 < 30
        {
            if row == 1 {
                accent
            } else {
                ink.map(|v| (u16::from(v) * 2 / 5 + u16::from(back[0]) * 3 / 5) as u8)
            }
        } else if !(44..432).contains(&y) {
            back.map(|v| v.saturating_add(12))
        } else {
            back
        };
        image::Rgba([c[0], c[1], c[2], 255])
    })
    .save(&path)
    .unwrap();
    path
}
fn store_pages(dir: &std::path::Path) -> Vec<(&'static str, Settings)> {
    use crate::settings::store::{Card, Detail, Origin, Reply, Tab};
    let card =
        |owner: &str, repo: &str, name: &str, stars: u64, preview: Option<std::path::PathBuf>| {
            Card {
                owner: owner.into(),
                repo: repo.into(),
                name: crate::layout::Names::plain(name),
                stars,
                branch: "main".into(),
                pushed: "2026-10-12".into(),
                preview,
                ..Card::default()
            }
        };
    let cards = vec![
        card(
            "archr-linux",
            "grafite",
            "Grafite",
            312,
            Some(store_preview(
                dir,
                "grafite",
                ([11, 15, 20], [230, 237, 243], [30, 136, 255]),
            )),
        ),
        card(
            "archr-linux",
            "praia",
            "Praia",
            260,
            Some(store_preview(
                dir,
                "praia",
                ([10, 37, 64], [243, 246, 250], [255, 201, 60]),
            )),
        ),
        card(
            "kaio-dev",
            "neon-arcade",
            "Neon Arcade",
            214,
            Some(store_preview(
                dir,
                "neon",
                ([18, 0, 34], [245, 230, 255], [255, 46, 151]),
            )),
        ),
        card(
            "marina-s",
            "papel",
            "Papel",
            98,
            Some(store_preview(
                dir,
                "papel",
                ([244, 241, 234], [31, 27, 22], [210, 69, 43]),
            )),
        ),
        card(
            "retrofolks",
            "game-boy",
            "Game Boy",
            77,
            Some(store_preview(
                dir,
                "gb",
                ([155, 188, 15], [15, 56, 15], [15, 56, 15]),
            )),
        ),
        card("sw-themes", "mono", "Mono", 41, None),
        card(
            "ana",
            "aurora-boreal-extremamente-longa",
            "Aurora Boreal Extremamente Longa",
            9,
            None,
        ),
    ];
    let mut grid = ready();
    grid.open(Page::Appearance);
    grid.open(Page::Store);
    grid.store.fetched = Some(std::time::SystemTime::now());
    grid.store_reply(Reply::Installed(
        [
            ("archr-linux-grafite".to_owned(), "a".to_owned()),
            ("archr-linux-praia".to_owned(), "b".to_owned()),
        ]
        .into_iter()
        .collect(),
        cards[..2].to_vec(),
    ));
    grid.store.tab = Tab::Popular;
    grid.store_reply(Reply::Listed {
        tab: Tab::Popular,
        cards: cards.clone(),
        problem: None,
        fetched: Some(std::time::SystemTime::now()),
    });
    grid.cursor = 2;
    let mut lower = grid.clone();
    lower.cursor = 6;
    let mut detail = grid.clone();
    detail.handle(Button::A);
    let shots: Vec<_> = (1..=3)
        .map(|n| {
            store_preview(
                dir,
                &format!("neon-{n}"),
                ([18 + n * 10, 0, 34], [245, 230, 255], [255, 46, 151]),
            )
        })
        .collect();
    let mut facts = Detail::describe(
        cards[2].clone(),
        "name = \"Neon Arcade\"\ndescription = { en = \"Neon pink over deep purple, a glowing showcase and arcade sounds.\", \
         pt_BR = \"Rosa neon sobre roxo profundo, vitrine com brilho e sons de fliperama.\", \
         ru = \"Неоново-розовый на глубоком фиолетовом, витрина с подсветкой и звуки игровых автоматов.\" }\n\
         author = \"kaio-dev\"\nversion = \"1.2.0\"\nlicense = \"CC BY 4.0\"\n",
        &[
            ("theme.toml".into(), 2_000),
            ("fonts/Neon.ttf".into(), 2_400_000),
            ("systems/snes.png".into(), 900_000),
            ("sounds/move.ogg".into(), 300_000),
        ],
        "0.1.0",
    )
    .unwrap();
    facts.date = "2026-10-12".into();
    facts.reference = "v1.2.0".into();
    facts.tree = "t2".into();
    facts.images = [cards[2].preview.clone().unwrap()]
        .into_iter()
        .chain(shots)
        .collect();
    detail.store_reply(Reply::Detail(
        "kaio-dev-neon-arcade".into(),
        Ok(Box::new(facts)),
    ));
    let mut loading = grid.clone();
    loading.handle(Button::A);
    let mut installing = detail.clone();
    installing.handle(Button::A);
    let mut installed = installing.clone();
    let mut map = installed.store.installed.clone();
    map.insert("kaio-dev-neon-arcade".into(), "t2".into());
    installed.store_reply(Reply::Installed(map, cards[..3].to_vec()));
    installed.store_reply(Reply::Done(Ok("store.installed_ok")));
    let mut remove = installed.clone();
    remove.error = None;
    remove.handle(Button::X);
    let mut offline = ready();
    offline.open(Page::Appearance);
    offline.open(Page::Store);
    offline.store_reply(Reply::Listed {
        tab: Tab::Popular,
        cards: Vec::new(),
        problem: Some("store.offline"),
        fetched: None,
    });
    let mut limited = offline.clone();
    limited.store_reply(Reply::Listed {
        tab: Tab::Popular,
        cards: Vec::new(),
        problem: Some("store.rate_limited"),
        fetched: None,
    });
    let mut saved = grid.clone();
    saved.store.problem = Some("store.rate_limited");
    let mut mine = installed.clone();
    mine.handle(Button::B);
    mine.error = None;
    mine.handle(Button::L);
    mine.store.loading = false;
    let mut from_card = ready();
    from_card.open(Page::Appearance);
    from_card.open(Page::Store);
    from_card.store.landing = true;
    from_card
        .values
        .insert(Id::Theme, "archr-linux-solo".into());
    let item = |file: &str, name: &str, art: &std::path::PathBuf| Card {
        origin: Origin::Card,
        theme: file.into(),
        ..card("", file, name, 0, Some(art.clone()))
    };
    let art: Vec<_> = cards.iter().filter_map(|c| c.preview.clone()).collect();
    from_card.store_reply(Reply::Installed(
        ["archr-linux-solo", "0xMarduk-midnight"]
            .map(|folder| (folder.to_owned(), "a".to_owned()))
            .into_iter()
            .collect(),
        vec![
            card("archr-linux", "solo", "Solo", 9, Some(art[0].clone())),
            card(
                "0xMarduk",
                "midnight",
                "Midnight Station",
                4,
                Some(art[1].clone()),
            ),
            item("pixel.zip", "Pixel Archer", &art[2]),
            item("kalm.zip", "Kalm-Place", &art[3]),
        ],
    ));
    from_card.store_reply(Reply::Listed {
        tab: Tab::Popular,
        cards: Vec::new(),
        problem: Some("store.offline"),
        fetched: None,
    });
    from_card.cursor = 2;
    let mut none = from_card.clone();
    none.store_reply(Reply::Installed(Default::default(), Vec::new()));
    none.cursor = 0;
    vec![
        ("loja-cartao", from_card),
        ("loja-cartao-vazio", none),
        ("loja-grade", grid),
        ("loja-grade-rolada", lower),
        ("loja-detalhes-carregando", loading),
        ("loja-detalhes", detail),
        ("loja-instalando", installing),
        ("loja-instalado-usar-agora", installed),
        ("loja-remover", remove),
        ("loja-instalados", mine),
        ("loja-sem-rede", offline),
        ("loja-limite", limited),
        ("loja-limite-lista-salva", saved),
    ]
}
/// Each page drawn, once the pictures it asked for are decoded.
fn store_shots(
    ui: &mut Ui<'_, '_>,
    theme: &Theme,
    pages: &[(&'static str, Settings)],
    language: &str,
    output: &std::path::Path,
) {
    for (name, state) in pages {
        // Draw, let the loader decode what the page asked for, draw again.
        let deadline = Instant::now() + Duration::from_secs(5);
        ui.switches.clear();
        for _ in 0..2 {
            ui.snap_animations();
            ui.settings_page(state, theme).unwrap();
        }
        loop {
            ui.snap_animations();
            ui.canvas.set_draw_color(color(theme.background));
            ui.canvas.clear();
            ui.settings_page(state, theme).unwrap();
            let wanted = ui.store_wanted.clone();
            let ready = wanted
                .iter()
                .all(|p| ui.store_art.as_ref().is_some_and(|a| a.peek(p).is_some()));
            if ready || Instant::now() > deadline {
                break;
            }
            ui.tick();
            std::thread::sleep(Duration::from_millis(20));
        }
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(format!("{name}-{language}.png")),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
/// Boot screens (Loja-telas, Loja-tela). ARCHR_BOOT_SCREENS holds real ones
/// (cartridge.png, cartridge-1.png, cartridge-2.png, cartridge.anim, …);
/// without it the pictures are stand-ins.
fn screen_pages(dir: &std::path::Path) -> Vec<(&'static str, Settings)> {
    use crate::{
        layout::Names,
        settings::store::{Card, Detail, Reply, Tab, SYSTEM_SCREEN},
    };
    let real = std::env::var_os("ARCHR_BOOT_SCREENS").map(std::path::PathBuf::from);
    let picture = |name: &str| {
        let found = real.as_ref().map(|r| r.join(format!("{name}.png")));
        found.filter(|p| p.is_file()).unwrap_or_else(|| {
            store_preview(dir, name, ([6, 16, 30], [230, 237, 243], [0, 200, 239]))
        })
    };
    let card = |owner: &str, repo: &str, names: (&str, &str), stars: u64, art: &str| Card {
        owner: owner.into(),
        repo: repo.into(),
        name: Names::parse(
            Some(&toml::Value::Table(
                [("en", names.0), ("pt_BR", names.1)]
                    .map(|(l, n)| (l.to_owned(), toml::Value::String(n.into())))
                    .into_iter()
                    .collect(),
            )),
            "name",
        ),
        stars,
        branch: "main".into(),
        pushed: "2027-01-01".into(),
        preview: Some(picture(art)),
        ..Card::default()
    };
    let cards = [
        card("pixel-serra", "ridge", ("Ridge", "Serra"), 128, "ridge"),
        card(
            "kaio-dev",
            "cartridge",
            ("Cartridge", "Cartucho"),
            96,
            "cartridge",
        ),
        card("retrofolks", "tube", ("Tube on", "Tubo ligado"), 71, "tube"),
        card(
            "marina-s",
            "terminal",
            ("Terminal", "Terminal"),
            40,
            "terminal",
        ),
        card("sw-themes", "wave", ("Wave", "Onda"), 22, "wave"),
    ];
    let (owner, repo) = SYSTEM_SCREEN.split_once('-').unwrap();
    let system = card(owner, repo, ("ArcherOS", "ArcherOS"), 0, "archeros");
    let own = Card {
        name: Names::plain("Minha tela"),
        ..card("", "minha-tela.anim", ("", ""), 0, "mine")
    };
    let map = |folders: &[&str]| {
        folders
            .iter()
            .map(|f| ((*f).to_owned(), "t1".to_owned()))
            .collect()
    };
    let in_use = |state: &mut Settings, card: &Card| {
        state.screens_reply(Reply::Active(card.folder(), card.name.clone()));
    };
    let mut look = ready();
    look.open(Page::Appearance);
    look.cursor = 2;
    in_use(&mut look, &cards[2]);
    let mut mine = ready();
    mine.open(Page::Appearance);
    mine.open_screens();
    in_use(&mut mine, &cards[2]);
    mine.screens_reply(Reply::Installed(
        map(&["retrofolks-tube"]),
        vec![system.clone(), cards[2].clone(), own.clone()],
    ));
    let mut grid = mine.clone();
    mine.screens.tab = Tab::Installed;
    mine.screens.loading = false;
    mine.cursor = 0;
    grid.screens.tab = Tab::Popular;
    grid.screens_reply(Reply::Listed {
        tab: Tab::Popular,
        cards: cards.to_vec(),
        problem: None,
        fetched: Some(std::time::SystemTime::now()),
    });
    grid.cursor = 1;
    let about = |card: &Card, source: &str, clip: &str, tenths, size| {
        let mut detail = Detail::describe(card.clone(), source, &[], "0.25.0").unwrap();
        detail.date = "2027-01-01".into();
        detail.reference = "1.0".into();
        detail.tree = "t1".into();
        (detail.tenths, detail.size) = (tenths, size);
        detail.shapes = vec!["4:3", "16:9"];
        detail.images = vec![
            picture(clip),
            picture(&format!("{clip}-1")),
            picture(&format!("{clip}-2")),
        ];
        let film = real.as_ref().map(|r| r.join(format!("{clip}.anim")));
        detail.clip = film.filter(|p| p.is_file());
        detail
    };
    let mut detail = grid.clone();
    detail.handle(Button::A);
    let facts = about(
        &cards[1],
        "name = { en = \"Cartridge\", pt_BR = \"Cartucho\" }\n\
         description = { en = \"A cartridge drops into its slot and the power light comes on.\", \
         pt_BR = \"Um cartucho cai no encaixe e a luz acende.\" }\n\
         author = \"kaio-dev\"\nversion = \"1.0\"\nlicense = \"CC BY 4.0\"\n",
        "cartridge",
        (18, 30),
        90_112,
    );
    detail.screens_reply(Reply::Detail(
        "kaio-dev-cartridge".into(),
        Ok(Box::new(facts)),
    ));
    let mut installed = detail.clone();
    installed.handle(Button::A);
    installed.screens_reply(Reply::Installed(
        map(&["retrofolks-tube", "kaio-dev-cartridge"]),
        vec![system, cards[1].clone(), cards[2].clone()],
    ));
    installed.screens_reply(Reply::Done(Ok("screens.installed_ok")));
    let mut used = installed.clone();
    in_use(&mut used, &cards[1]);
    used.screens_reply(Reply::Done(Ok("screens.used")));
    let mut remove = installed.clone();
    remove.error = None;
    remove.handle(Button::X);
    let mut trying = detail.clone();
    trying.handle(Button::Y);
    let mut card_file = mine.clone();
    card_file.cursor = 2;
    card_file.handle(Button::A);
    let file = about(&own, "name = \"Minha tela\"", "mine", (0, 25), 412_000);
    card_file.screens_reply(Reply::Detail(
        own.folder(),
        Ok(Box::new(Detail {
            shapes: vec!["4:3"],
            ..file
        })),
    ));
    let mut offline = ready();
    offline.open(Page::Appearance);
    offline.open_screens();
    offline.screens_reply(Reply::Listed {
        tab: Tab::Popular,
        cards: Vec::new(),
        problem: Some("store.offline"),
        fetched: None,
    });
    vec![
        ("telas-aparencia", look),
        ("telas-instaladas", mine),
        ("telas-populares", grid),
        ("telas-detalhes", detail),
        ("telas-usar", installed),
        ("telas-em-uso", used),
        ("telas-remover", remove),
        ("telas-testar", trying),
        ("telas-do-cartao", card_file),
        ("telas-sem-rede", offline),
    ]
}
#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR required"]
fn capture_screens() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_SETTINGS_CAPTURE_DIR").expect("capture directory"),
    );
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let skin = std::env::var("ARCHR_SKIN").unwrap_or_else(|_| "default".into());
    let images = tempfile::tempdir().unwrap();
    let ttf = sdl2::ttf::init().unwrap();
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    let creator = ui.canvas.texture_creator();
    let mut theme = Theme::load(&themes.join("default"));
    if skin != "default" {
        theme = Theme::load_over(&themes.join(&skin), &theme);
    }
    let theme = theme.fitted(capture_size().0, capture_size().1);
    ui.theme_dir = Some(themes.join(&skin));
    // A manual run: the fonts and textures may outlive it.
    let (ttf, creator) = (Box::leak(Box::new(ttf)), Box::leak(Box::new(creator)));
    ui.configure(ttf, creator, &theme, None).unwrap();
    ui.root = Some(images.path().to_path_buf());
    let pages = screen_pages(images.path());
    for language in ["pt_BR", "ru", "es", "en", "de", "zh_CN"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        store_shots(&mut ui, &theme, &pages, language, &output);
    }
}
#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR required"]
fn capture_store() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_SETTINGS_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let skin = std::env::var("ARCHR_SKIN").unwrap_or_else(|_| "default".into());
    let theme = Theme::load_over(&themes.join(&skin), &Theme::load(&themes.join("default")));
    let theme = theme.fitted(capture_size().0, capture_size().1);
    let images = tempfile::tempdir().unwrap();
    ui.theme_dir = Some(themes.join(&skin));
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    ui.root = Some(images.path().to_path_buf());
    let pages = store_pages(images.path());
    for language in ["pt_BR", "ru", "es", "en", "de", "zh_CN"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        store_shots(&mut ui, &theme, &pages, language, &output);
    }
}

/// Updates (Atualizacoes*): the page, its run screens and the START mark.
fn updates_pages() -> Vec<(&'static str, Settings)> {
    use crate::settings::updates::{Package, Progress, Reboot, Report, Run, Stage};
    let package = |name: &str, old: &str, new: &str, size: u64| Package {
        name: name.into(),
        old: old.into(),
        new: new.into(),
        size,
    };
    let mut page = ready();
    page.info.version = "v3.0.3 · 20261118.3".into();
    page.open_updates();
    page.updates.checked = Instant::now().checked_sub(Duration::from_secs(125));
    page.updates.report = Some(Report {
        version: "v3.0.3 · 20261118.3".into(),
        channel: "stable".into(),
        packages: vec![
            package("archr-launcher", "1.4.2", "1.5.0", 2_202_009),
            package("linux-rk3326", "6.18.55-2", "6.18.57-1", 32_925_696),
            package("retroarch", "1.21.0-3", "1.22.0-1", 13_421_772),
            package("mesa", "26.2.1", "26.2.2", 1_992_294),
        ],
        download: 50_541_772,
        reboot: Some(Reboot::Kernel),
        new_version: "20261118.4".into(),
        news: "Launcher 1.5: loja de temas e sons. Kernel com carregamento mais rápido. RetroArch 1.22."
            .into(),
    });
    let mut current = page.clone();
    current.updates.report = Some(Report {
        version: "v3.0.3 · 20261118.3".into(),
        ..Default::default()
    });
    current.cursor = 3;
    let mut checking = page.clone();
    checking.updates.report = None;
    checking.updates.checking = true;
    let mut offline = checking.clone();
    offline.updates.checking = false;
    offline.updates.failed = Some("network".into());
    let mut many = page.clone();
    if let Some(report) = &mut many.updates.report {
        for n in 0..14 {
            report.packages.push(package(
                &format!("lib-extra-{n}"),
                "1.0-1",
                "1.1-1",
                400_000,
            ));
        }
    }
    let mut packages = many.clone();
    packages.open(Page::UpdatePackages);
    packages.cursor = 2;
    let mut progress = page.clone();
    progress.updates.run = Some(Run::Working(Progress {
        stage: Stage::Download,
        package: "retroarch-1.22.0-1".into(),
        bytes: 33_449_574,
        total: 50_541_772,
        speed: 1_887_436,
        percent: 66,
        ..Default::default()
    }));
    let mut installing = page.clone();
    installing.updates.run = Some(Run::Working(Progress {
        stage: Stage::Install,
        package: "linux-rk3326".into(),
        current: 2,
        count: 4,
        percent: 50,
        bytes: 50_541_772,
        total: 50_541_772,
        ..Default::default()
    }));
    let mut done = page.clone();
    done.updates.run = Some(Run::Done {
        reboot: Some(Reboot::Kernel),
        from: "2.1.1".into(),
        to: "2.1.2".into(),
        count: 4,
    });
    let mut failed = page.clone();
    failed.updates.run = Some(Run::Failed {
        reason: "download".into(),
        line: "error: failed retrieving file 'retroarch-1.22.0-1-aarch64.pkg.tar.zst'".into(),
        changed: false,
    });
    // Versions pinned to a commit (AIC8800 on the device), two that share
    // their first 7 characters, two 64-character hashes that differ only in
    // the last one, a long plain version and a new dependency: no line
    // shows any of them.
    let absurd = "0123456789abcdef".repeat(4);
    let other = format!("{}e", &absurd[..63]);
    let mut hashed = page.clone();
    if let Some(report) = &mut hashed.updates.report {
        report.packages = vec![
            package(
                "AIC8800",
                "b6ba4cbacf9657caecce26c2426880c5bb485266-1",
                "1018f17a629c638acc1a01df19e3f2146e7b4f5c-1",
                368_204,
            ),
            package(
                "colisao",
                &format!("abc1234{}-1", "a".repeat(33)),
                &format!("abc1234{}-1", "b".repeat(33)),
                2_202_009,
            ),
            package(
                "firmware-absurdo",
                &format!("{absurd}-1"),
                &format!("{other}-1"),
                1_992_294,
            ),
            package("versao-longa", &"x".repeat(64), &"y".repeat(64), 400_000),
            package("dependencia-nova", "", &format!("{absurd}-1"), 52_000),
        ];
    }
    let mut hashed_list = hashed.clone();
    hashed_list.open(Page::UpdatePackages);
    // Names of 20 to 40 characters beside the largest plausible size.
    let mut named = page.clone();
    if let Some(report) = &mut named.updates.report {
        report.packages = [
            "linux-firmware-realtek",
            "python-requests-toolbelt-extras",
            "rk3326-mali-bifrost-userspace-driver-gl",
        ]
        .iter()
        .map(|name| package(name, "1-1", "2-1", 1_048_471_142))
        .collect();
    }
    let mut named_list = named.clone();
    named_list.open(Page::UpdatePackages);
    let mut hashed_progress = hashed.clone();
    hashed_progress.updates.run = Some(Run::Working(Progress {
        stage: Stage::Download,
        package:
            "deadbeefcafe0-tools-1018f17a629c638acc1a01df19e3f2146e7b4f5c-1-aarch64.pkg.tar.zst"
                .into(),
        bytes: 368_204,
        total: 2_570_408,
        speed: 180_000,
        percent: 14,
        ..Default::default()
    }));
    vec![
        ("atualizacoes", page),
        ("atualizacoes-hash", hashed),
        ("atualizacoes-hash-pacotes", hashed_list),
        ("atualizacoes-hash-progresso", hashed_progress),
        ("atualizacoes-nomes", named),
        ("atualizacoes-nomes-pacotes", named_list),
        ("atualizacoes-em-dia", current),
        ("atualizacoes-verificando", checking),
        ("atualizacoes-sem-rede", offline),
        ("atualizacoes-muitos", many),
        ("atualizacoes-pacotes", packages),
        ("atualizacoes-progresso", progress),
        ("atualizacoes-instalando", installing),
        ("atualizacoes-concluida", done),
        ("atualizacoes-erro", failed),
    ]
}
#[test]
#[ignore = "manual capture, ARCHR_UPDATES_CAPTURE_DIR required"]
fn capture_updates() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_UPDATES_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let theme = Theme::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes/default"),
    );
    let theme = theme.fitted(capture_size().0, capture_size().1);
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(name),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    let shelf = Shelf::new();
    for language in ["pt_BR", "ru", "en", "es", "de", "zh_CN"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        for (name, state) in updates_pages() {
            ui.switches.clear();
            ui.frame.now = ui.born + Duration::from_millis(480);
            for _ in 0..2 {
                ui.canvas.set_draw_color(color(theme.background));
                ui.canvas.clear();
                ui.settings_page(&state, &theme).unwrap();
                ui.snap_animations();
            }
            save(&mut ui, format!("{name}-{language}.png"));
        }
        // The START menu with an update waiting, on the update shortcut and off it.
        let mut app = crate::state::App::new(1);
        app.updates = 4;
        for (name, shortcut) in [("start-atualizacao", 1), ("start-marca", 0)] {
            app.screen = crate::state::Screen::StartHub {
                row: 1,
                tile: 1,
                shortcut,
            };
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw_with_settings(&app, &shelf, &theme, crate::render::Art::default(), None)
                    .unwrap();
            }
            save(&mut ui, format!("{name}-{language}.png"));
        }
    }
}

/// The status card's top line (0.21.25): with the update id in the
/// version ("v3.3.1 · 20261228.39") the title no longer fit at 640x480 in
/// English and the generic fitter wrote "UNAVAILABLE" above "The system is
/// up to date". It now always says something true: the whole title where
/// it fits, else without the channel, else the version cut with "…"; in
/// every language, at 640x480, 720x720 and 480x320.
#[test]
fn the_update_card_title_never_reads_unavailable() {
    let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let ttf = sdl2::ttf::init().unwrap();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let default = Theme::load(&themes.join("default"));
    let pages: std::collections::HashMap<_, _> = updates_pages().into_iter().collect();
    let real = "v3.3.1 · 20261228.39";
    let long = "v3.3.1 · 20261228.39-rc4+0123456789abcdef0123456789abcdef";
    for (folder, (w, h)) in ["default", "ellegance", "praia"]
        .into_iter()
        .flat_map(|t| [(640, 480), (720, 720), (480, 320)].map(|size| (t, size)))
    {
        let base = Theme::load_over(&themes.join(folder), &default);
        let creator;
        let mut ui = Ui::new(w, h, true).unwrap();
        creator = ui.canvas.texture_creator();
        let theme = base.fitted(w, h);
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        for language in ["pt_BR", "en", "es", "de", "ru", "zh_CN"] {
            ui.shell.catalog =
                I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
            let unavailable = ui.shell.catalog.text("settings.unavailable").to_uppercase();
            for version in [real, long] {
                let mut state = pages["atualizacoes"].clone();
                state.info.version = version.into();
                if let Some(report) = &mut state.updates.report {
                    report.version = version.into();
                }
                let mut view = View {
                    ui: &mut ui,
                    theme: &theme,
                };
                let title = view.update_card_title(&state, updates::CARD_TOP).unwrap();
                let at = format!("{folder} {language} {w}x{h} {version}: {title}");
                assert!(title.starts_with("ARCHEROS "), "{at}");
                assert!(!title.contains(&unavailable), "{at}");
                assert!(
                    view.fits(updates::CARD_TOP, &title, 11., Face::Regular)
                        .unwrap(),
                    "{at}"
                );
                // What the line draws is that title, not the fallback.
                let (lines, _, _) = view
                    .fit(updates::CARD_TOP, &title, 11., Face::Regular)
                    .unwrap();
                assert_eq!(lines, [title.clone()], "{at}");
                if version == real && (w, h) != (480, 320) {
                    assert!(title.contains("V3.3.1 · 20261228.39"), "{at}");
                }
                if version == long {
                    assert!(title.ends_with('…'), "{at}");
                }
            }
        }
    }
}

/// Long versions (a 64-character hash among them) stay on their own line:
/// nothing reaches the gap between the rows and the packages panel, nor the
/// screen's right margin; each line shows the name, update or new and the
/// size, never a version, and the progress names the package, not its file.
#[test]
fn update_versions_stay_inside_their_line() {
    use crate::settings::updates::{Package, Run, Stage};
    let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let theme = Theme::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes/default"),
    );
    let theme = theme.fitted(capture_size().0, capture_size().1);
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    let pages: std::collections::HashMap<_, _> = updates_pages().into_iter().collect();
    let draw = |ui: &mut Ui, state: &Settings, area: sdl2::rect::Rect| {
        ui.switches.clear();
        ui.frame.now = ui.born + Duration::from_millis(480);
        for _ in 0..2 {
            ui.canvas.set_draw_color(color(theme.background));
            ui.canvas.clear();
            ui.settings_page(state, &theme).unwrap();
            ui.snap_animations();
        }
        ui.canvas
            .read_pixels(Some(area), sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap()
    };
    let mut empty = pages["atualizacoes"].clone();
    if let Some(report) = &mut empty.updates.report {
        report.packages.clear();
    }
    for language in ["pt_BR", "ru", "de", "zh_CN"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        // The gap column and the right margin, beside the package lines.
        for area in [
            sdl2::rect::Rect::new(370, 70, 12, 140),
            sdl2::rect::Rect::new(626, 70, 14, 140),
        ] {
            let clean = draw(&mut ui, &empty, area);
            let hashed = draw(&mut ui, &pages["atualizacoes-hash"], area);
            assert!(
                clean == hashed,
                "a version left its line ({language}, {area:?})"
            );
        }
        let edge = sdl2::rect::Rect::new(626, 50, 14, 140);
        let clean = draw(&mut ui, &empty, edge);
        let list = draw(&mut ui, &pages["atualizacoes-hash-pacotes"], edge);
        assert!(clean == list, "the list passed the margin ({language})");
    }
    // Names of 20 to 40 characters beside the largest plausible size end in
    // "…" and never become "unavailable": their start draws as a short
    // prefix of them does, and unlike the localized "unavailable".
    let one = |state: &Settings, name: &str| {
        let mut state = state.clone();
        if let Some(report) = &mut state.updates.report {
            report.packages = vec![Package {
                name: name.into(),
                old: "1-1".into(),
                new: "2-1".into(),
                size: 1_048_471_142,
            }];
        }
        state
    };
    let names = [
        "linux-firmware-realtek".to_owned(),
        format!("{:-<30}", "python-requests-toolbelt"),
        format!("{:-<40}", "rk3326-mali-bifrost-userspace-driver"),
    ];
    for language in ["pt_BR", "ru", "de", "zh_CN"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        if language == "pt_BR" {
            assert_eq!(ui.shell.catalog.size(1_048_471_142), "999,9 MB");
        }
        let unavailable = ui.shell.catalog.text("settings.unavailable");
        for (page, start) in [
            ("atualizacoes-hash", sdl2::rect::Rect::new(384, 75, 36, 16)),
            (
                "atualizacoes-hash-pacotes",
                sdl2::rect::Rect::new(30, 50, 36, 34),
            ),
        ] {
            for name in &names {
                assert!((20..=40).contains(&name.chars().count()), "{name}");
                let full = draw(&mut ui, &one(&pages[page], name), start);
                let prefix = draw(&mut ui, &one(&pages[page], &name[..8]), start);
                let fallback = draw(&mut ui, &one(&pages[page], &unavailable), start);
                assert!(
                    full == prefix,
                    "{name} does not start as itself ({language}, {page})"
                );
                assert!(
                    full != fallback,
                    "{name} became unavailable ({language}, {page})"
                );
            }
        }
    }
    // What each line says: its name, update or new, and the size; never a
    // version, which is a 40- or 64-character hash for some packages.
    let view = View {
        ui: &mut ui,
        theme: &theme,
    };
    view.ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
    let report = pages["atualizacoes-hash"].updates.report.clone().unwrap();
    for package in &report.packages {
        let (kind, size) = view.package_note(package);
        let line = format!("{}{kind}{size}", package.name);
        assert!(
            line.contains(&view.ui.shell.catalog.size(package.size)),
            "{line}"
        );
        let expected = if package.old.is_empty() {
            "novo"
        } else {
            "atualização"
        };
        assert_eq!(kind, expected);
        for version in [&package.old, &package.new] {
            let start: String = version.chars().take(7).collect();
            assert!(
                start.is_empty() || !line.contains(&start),
                "{line} shows {version}"
            );
        }
    }
    // The progress screen names the package, not its file.
    let state = &pages["atualizacoes-hash-progresso"];
    let Some(Run::Working(mut progress)) = state.updates.run.clone() else {
        panic!("a run in progress");
    };
    let (now, _, _) = view.progress_text(state, &progress);
    assert!(now.contains("deadbeefcafe0-tools"), "{now}");
    assert!(
        !now.contains("1018f17") && !now.contains("aarch64"),
        "{now}"
    );
    progress.stage = Stage::Install;
    progress.package = "deadbeefcafe1-tools".into();
    let (now, _, install) = view.progress_text(state, &progress);
    for text in [&now, &install] {
        assert!(text.contains("deadbeefcafe1-tools"), "{text}");
    }
    // From the card the file is prepared first, and the network's package
    // list counts for nothing.
    let mut card = state.clone();
    card.updates.from_card = Some("/storage/roms/update/archr-update-1.tar".into());
    let progress = crate::settings::updates::Progress {
        stage: Stage::Extract,
        percent: 40,
        ..Default::default()
    };
    let said = view.progress_text(&card, &progress);
    assert_eq!(
        said,
        ("Preparando a atualização…".into(), 40, String::new())
    );
}

/// System › Modules, the module store, the permission page, a module page
/// and a module tile on the Start menu, as installed on a device.
fn module_view() -> crate::modules::View {
    use crate::modules::{
        Context, Entry, Module, Page as ModPage, Permission, Quick, Row as ModRow, RowKind, Status,
        Target,
    };
    let icons =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes/default/icons");
    let svg = |name: &str| {
        Some(
            std::fs::read_to_string(icons.join(format!("{name}.svg")))
                .unwrap()
                .into(),
        )
    };
    let permission = |key, detail: &str, sensitive| Permission {
        key,
        detail: detail.into(),
        sensitive,
    };
    let row = |label: &str, section: Option<&str>, kind, default: &str| ModRow {
        label: label.into(),
        subtitle: None,
        section: section.map(Into::into),
        kind,
        default: default.into(),
    };
    let battery = Module {
        id: "bateria-detalhada".into(),
        name: "Bateria detalhada".into(),
        description: "Carga, potência e saúde da bateria no menu Start.".into(),
        author: "archr-linux".into(),
        version: "1.0.2".into(),
        license: "MIT".into(),
        icon: svg("battery-full"),
        enabled: true,
        granted: true,
        source: "archr-linux/archr-bateria".into(),
        reviewed: true,
        permissions: vec![
            permission("modules.perm_none", "modules.perm_none_detail", false),
            permission("modules.perm_tile", "", false),
            permission("modules.perm_page", "", false),
            permission("modules.perm_daemon", "", false),
        ],
        tiles: vec![Entry {
            id: "bateria".into(),
            label: "Bateria".into(),
            icon: svg("battery-full"),
            target: Target::Page(0),
        }],
        widgets: vec![Entry {
            id: "carga".into(),
            label: "Bateria detalhada".into(),
            icon: svg("battery-full"),
            target: Target::Page(0),
        }],
        pages: vec![ModPage {
            id: "main".into(),
            title: "Bateria detalhada".into(),
            detail: false,
            hint: None,
            aside: Vec::new(),
            aside_note: None,
            rows: vec![
                row(
                    "Agora",
                    Some("Estado"),
                    RowKind::Text { id: "agora".into() },
                    "",
                ),
                row("Saúde", None, RowKind::Text { id: "saude".into() }, ""),
                row(
                    "Mostrar potência",
                    Some("Opções"),
                    RowKind::Toggle {
                        key: "watts".into(),
                    },
                    "1",
                ),
                row(
                    "Atualizar a cada",
                    None,
                    RowKind::Value {
                        key: "intervalo".into(),
                        choices: vec!["5".into(), "15".into(), "30".into()],
                        labels: vec![
                            "5 segundos".into(),
                            "15 segundos".into(),
                            "30 segundos".into(),
                        ],
                        action: None,
                        alt: None,
                    },
                    "15",
                ),
                row(
                    "Atualizar agora",
                    None,
                    RowKind::Action {
                        action: "atualizar".into(),
                        confirm: None,
                        icon: None,
                    },
                    "",
                ),
            ],
        }],
        settings: [
            ("watts".to_owned(), "1".to_owned()),
            ("intervalo".to_owned(), "15".to_owned()),
        ]
        .into(),
        ..Module::default()
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let cpu = Module {
        id: "perfil-cpu".into(),
        name: "Perfil de CPU".into(),
        version: "2.0.0".into(),
        license: "MIT".into(),
        icon: svg("cpu"),
        enabled: true,
        granted: true,
        source: "archr-linux/archr-module-perfil-cpu".into(),
        reviewed: true,
        digest: format!("sha256:3f9a{}c21e", "0".repeat(56)),
        used: now - 600,
        auto_updated: now - 86400,
        permissions: vec![
            permission("modules.perm_config_write", "system.cpugovernor", true),
            permission(
                "modules.perm_hooks_launch",
                "modules.perm_hooks_launch_detail",
                false,
            ),
            permission(
                "modules.perm_cpu_profile",
                "modules.perm_cpu_profile_detail",
                false,
            ),
            permission("modules.perm_launch", "modules.perm_launch_detail", false),
            permission("modules.perm_quick", "", false),
            permission("modules.perm_daemon", "", false),
        ],
        quick: vec![Quick {
            id: "perfil".into(),
            label: "Perfil de CPU sugerido".into(),
            context: Context::Game,
            systems: Vec::new(),
            action: "sugerir".into(),
        }],
        ..Module::default()
    };
    let playtime = Module {
        id: "tempo-de-jogo".into(),
        name: "Tempo de jogo".into(),
        version: "0.3.0".into(),
        enabled: true,
        granted: true,
        status: Status::Failed,
        source: "kaio-dev/archr-tempo".into(),
        ..Module::default()
    };
    let backup = Module {
        id: "backup-nuvem".into(),
        name: "Backup na nuvem".into(),
        version: "0.4.1".into(),
        enabled: true,
        granted: true,
        source: "nuvem-dev/archr-backup".into(),
        pages: vec![ModPage {
            id: "main".into(),
            title: "Backup na nuvem".into(),
            detail: false,
            hint: None,
            aside: Vec::new(),
            aside_note: None,
            rows: vec![
                row(
                    "Enviando saves",
                    Some("Agora"),
                    RowKind::Progress { id: "envio".into() },
                    "",
                ),
                row(
                    "",
                    Some("Últimos jogos"),
                    RowKind::List {
                        id: "jogos".into(),
                        open: None,
                        alt: None,
                    },
                    "",
                ),
            ],
        }],
        ..Module::default()
    };
    let mut view = crate::modules::View {
        modules: vec![battery, cpu, playtime, backup],
        ..Default::default()
    };
    let key = |m: &str, t: &str| (m.to_owned(), t.to_owned());
    view.values
        .insert(key("bateria-detalhada", "widget:carga"), "87 %".into());
    view.details.insert(
        key("bateria-detalhada", "widget:carga"),
        "1,9 W · cerca de 3 h 40 min".into(),
    );
    view.progress
        .insert(key("bateria-detalhada", "widget:carga"), 87);
    view.values
        .insert(key("backup-nuvem", "row:envio"), "12 de 31".into());
    view.progress.insert(key("backup-nuvem", "row:envio"), 39);
    let item = |title: &str, subtitle: &str, value: &str| crate::modules::Item {
        id: title.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        value: value.into(),
        action: Some("abrir".into()),
        ..Default::default()
    };
    view.items.insert(
        key("backup-nuvem", "row:jogos"),
        vec![
            item("Super Mario World", "SNES · enviado", "há 2 h"),
            item("The Legend of Zelda", "NES · enviado", "ontem"),
            item("Castlevania: SotN", "PS1 · aguardando rede", "ontem"),
        ],
    );
    for (target, value) in [
        ("tile:bateria", "87 % · 1,9 W"),
        ("row:agora", "87 % · 1,9 W"),
        ("row:saude", "94 %"),
    ] {
        view.values
            .insert(("bateria-detalhada".into(), target.into()), value.into());
    }
    view
}
/// Desempenho e chip › Tensões e overclock (Modulo-tuner-tensao): value
/// rows whose choices, tags and values the module sent, a side panel and
/// A, X and B in the footer; opened from the module's first page by its
/// `page` row.
fn tuner_page() -> Settings {
    use crate::modules::{Module, Page as ModPage, Row as ModRow, RowKind, RowState, Tone};
    let value = |key: &str, label: &str, subtitle: &str, section: Option<&str>| ModRow {
        label: label.into(),
        subtitle: Some(subtitle.into()),
        section: section.map(Into::into),
        kind: RowKind::Value {
            key: key.into(),
            choices: Vec::new(),
            labels: Vec::new(),
            action: Some(("aplicar".into(), "Aplicar".into())),
            alt: Some(("todos".into(), "Todos".into())),
        },
        default: String::new(),
    };
    let module = Module {
        id: "desempenho".into(),
        name: "Desempenho e chip".into(),
        enabled: true,
        granted: true,
        pages: vec![
            ModPage {
                id: "main".into(),
                title: "Desempenho e chip".into(),
                detail: false,
                hint: None,
                aside: Vec::new(),
                aside_note: None,
                rows: vec![ModRow {
                    label: "Tensões e overclock".into(),
                    subtitle: Some("Undervolt da CPU a partir do próximo boot".into()),
                    section: None,
                    kind: RowKind::Page { page: 1 },
                    default: String::new(),
                }],
            },
            ModPage {
                id: "tensoes".into(),
                title: "Tensões e overclock".into(),
                detail: false,
                hint: Some("X: mesmo undervolt em toda a CPU".into()),
                aside: vec![
                    (
                        "Ao reiniciar".into(),
                        "Tudo vai para overlays/tuning.dtbo. O DTB do sistema não é \
                         tocado, e os updates não apagam o ajuste."
                            .into(),
                    ),
                    (
                        "Passos de 12,5 mV".into(),
                        "Abaixo do padrão, um de cada vez, com benchmark entre eles.".into(),
                    ),
                ],
                aside_note: Some(
                    "vdd_logic alimenta GPU, RAM e o resto do chip: margem pequena.".into(),
                ),
                rows: vec![
                    value(
                        "cpu_1416",
                        "1416 MHz",
                        "padrão 1350 mV",
                        Some("CPU · vdd_arm"),
                    ),
                    value("cpu_1296", "1296 MHz", "para chips que travam a 1416", None),
                    value("cpu_1200", "1200 MHz", "passo novo", None),
                    value("cpu_1008", "1008 MHz", "padrão 1175 mV", None),
                    value(
                        "gpu_650",
                        "GPU 650 MHz",
                        "turbo · teto do regulador",
                        Some("GPU e RAM · vdd_logic, compartilhado"),
                    ),
                ],
            },
        ],
        settings: [
            ("cpu_1416", "1325"),
            ("cpu_1296", "1300"),
            ("cpu_1200", "1250"),
            ("cpu_1008", "1175"),
            ("gpu_650", "1150"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect(),
        ..Module::default()
    };
    let mut view = crate::modules::View {
        modules: vec![module],
        ..Default::default()
    };
    // What the module sent: 12.5 mV steps under each default, and tags.
    for (key, top, badge) in [
        ("cpu_1416", 13500, ""),
        ("cpu_1296", 13250, "novo"),
        ("cpu_1200", 12750, "novo"),
        ("cpu_1008", 11750, ""),
        ("gpu_650", 11500, ""),
    ] {
        let choices: Vec<String> = (0..8)
            .map(|n| (top - n * 125) as f64 / 10.)
            .map(|mv| format!("{mv}"))
            .collect();
        let labels = choices
            .iter()
            .map(|c| format!("{} mV", c.replace('.', ",")))
            .collect();
        view.rows.insert(
            ("desempenho".into(), key.into()),
            RowState {
                choices: Some((choices, labels)),
                badge: badge.into(),
                tone: Tone::Info,
                subtitle: None,
            },
        );
    }
    let mut state = ready();
    state.set_modules(std::sync::Arc::new(view));
    state.open_module_page("desempenho", 0);
    state.handle(Button::A);
    state
}

fn module_pages(dir: &std::path::Path) -> Vec<(&'static str, Settings)> {
    use crate::modules::{Card, Offer, Permission, StoreReply, Tab as ModTab};
    let view = std::sync::Arc::new(module_view());
    let mut list = ready();
    list.set_modules(view.clone());
    list.open(Page::System);
    let mut system = list.clone();
    // The Update row as a console on 3.0.3 shows it, up to date.
    system
        .values
        .insert(Id::Update, "v3.0.3 · 20261118.3".into());
    system.updates.report = Some(crate::settings::updates::Report {
        version: "v3.0.3 · 20261118.3".into(),
        ..Default::default()
    });
    list.open(Page::Modules);
    let mut none = ready();
    none.open(Page::System);
    none.open(Page::Modules);
    let mut page = list.clone();
    page.open_module_page("bateria-detalhada", 0);
    page.cursor = 2;
    let mut rich = list.clone();
    rich.open_module_page("backup-nuvem", 0);
    rich.cursor = 1;
    let mut auto = list.clone();
    auto.values.insert(Id::ModulesAuto, "1".into());
    auto.cursor = 4;
    let mut details = list.clone();
    details.cursor = 1;
    details.handle(Button::Y);
    let mut store = list.clone();
    // The store link comes after the modules and the automatic updates.
    store.cursor = view.modules.len() + 1;
    store.handle(Button::A);
    let card =
        |owner: &str, repo: &str, name: &str, description: &str, icon: &str, stars, reviewed| {
            Card {
                owner: owner.into(),
                repo: repo.into(),
                id: repo.trim_start_matches("archr-").into(),
                name: name.into(),
                description: description.into(),
                icon: icon.into(),
                version: "1.0.2".into(),
                stars,
                reviewed,
                ..Card::default()
            }
        };
    let cards = vec![
        card(
            "archr-linux",
            "archr-bateria",
            "Bateria detalhada",
            "Bloco no Start com consumo e tempo restante",
            "battery-full",
            0,
            true,
        ),
        Card {
            version: "1.2.0".into(),
            ..card(
                "archr-linux",
                "archr-perfil-cpu",
                "Perfil de CPU",
                "Perfil de desempenho por jogo",
                "cpu",
                0,
                true,
            )
        },
        card(
            "nuvem-dev",
            "archr-backup",
            "Backup na nuvem",
            "Envia os saves para o seu WebDAV",
            "cloud",
            132,
            false,
        ),
        card(
            "kaio-dev",
            "archr-tempo",
            "Tempo de jogo",
            "Horas por jogo e por semana",
            "clock",
            87,
            false,
        ),
    ];
    store.module_store_reply(StoreReply::Listed {
        tab: ModTab::All,
        cards: cards.clone(),
        problem: None,
    });
    store.modules.tab = ModTab::All;
    store.module_store_reply(StoreReply::Listed {
        tab: ModTab::All,
        cards: cards.clone(),
        problem: None,
    });
    store.cursor = 2;
    let preview = dir.join("preview.png");
    image::RgbaImage::from_fn(640, 480, |x, y| {
        image::Rgba([(x / 3) as u8, 40 + (y / 4) as u8, 120, 255])
    })
    .save(&preview)
    .unwrap();
    let mut offer = store.clone();
    offer.handle(Button::A);
    let permission = |key, detail: &str, sensitive| Permission {
        key,
        detail: detail.into(),
        sensitive,
    };
    offer.module_store_reply(StoreReply::Offer(
        "nuvem-dev/archr-backup".into(),
        Ok(Box::new(Offer {
            card: cards[2].clone(),
            version: "0.4.1".into(),
            author: "nuvem-dev".into(),
            license: "MIT".into(),
            size: 180 * 1024,
            permissions: vec![
                permission("modules.perm_net", "modules.perm_net_detail", true),
                permission(
                    "modules.perm_read_screenshots",
                    "/storage/roms/screenshots",
                    true,
                ),
                permission("modules.perm_tile", "", false),
                permission("modules.perm_page", "", false),
            ],
            preview: Some(preview),
            ..Offer::default()
        })),
    ));
    let mut api2 = offer.clone();
    api2.modules.offer = None;
    api2.module_store_reply(StoreReply::Offer(
        "nuvem-dev/archr-backup".into(),
        Ok(Box::new(Offer {
            card: Card {
                name: "Perfil de CPU".into(),
                description: "Escolhe sozinho o perfil de CPU de cada jogo na hora de abrir: \
                    desempenho nos sistemas pesados, economia nos leves."
                    .into(),
                icon: "cpu".into(),
                ..cards[1].clone()
            },
            version: "2.0.0".into(),
            // A long author gives way; version, size and license stay.
            author: "ArchR Linux Project <contato@archr.dev>".into(),
            license: "MIT".into(),
            size: 24 * 1024,
            reviewed: true,
            permissions: vec![
                permission("modules.perm_config_write", "system.cpugovernor", true),
                permission(
                    "modules.perm_hooks_launch",
                    "modules.perm_hooks_launch_detail",
                    false,
                ),
                permission(
                    "modules.perm_cpu_profile",
                    "modules.perm_cpu_profile_detail",
                    false,
                ),
                permission("modules.perm_launch", "modules.perm_launch_detail", false),
                permission("modules.perm_quick", "", false),
                permission("modules.perm_daemon", "", false),
            ],
            preview: None,
            ..Offer::default()
        })),
    ));
    let mut actions = api2.clone();
    actions.modules.offer = None;
    actions.module_store_reply(StoreReply::Offer(
        "nuvem-dev/archr-backup".into(),
        Ok(Box::new(Offer {
            card: Card {
                name: "Painel rápido".into(),
                description: "Brilho, volume, Wi-Fi e captura de tela num bloco do Start.".into(),
                icon: "sun".into(),
                ..cards[1].clone()
            },
            version: "1.0.0".into(),
            author: "archr-linux".into(),
            license: "MIT".into(),
            size: 12 * 1024,
            reviewed: true,
            permissions: vec![
                permission("modules.perm_wifi", "modules.perm_wifi_detail", true),
                permission(
                    "modules.perm_brightness",
                    "modules.perm_brightness_detail",
                    false,
                ),
                permission("modules.perm_volume", "modules.perm_volume_detail", false),
                permission(
                    "modules.perm_screenshot",
                    "modules.perm_screenshot_detail",
                    false,
                ),
                permission("modules.perm_tile", "", false),
            ],
            ..Offer::default()
        })),
    ));
    let mut update = api2.clone();
    update.modules.offer = None;
    update.module_store_reply(StoreReply::Offer(
        "nuvem-dev/archr-backup".into(),
        Ok(Box::new(Offer {
            card: Card {
                name: "Perfil de CPU".into(),
                description: "Novidades: lembra o perfil que você escolheu para cada jogo e \
                    abre o jogo direto do menu Y."
                    .into(),
                icon: "cpu".into(),
                ..cards[1].clone()
            },
            version: "2.0.0".into(),
            installed: Some("1.2.0".into()),
            author: "archr-linux".into(),
            license: "MIT".into(),
            size: 24 * 1024,
            reviewed: true,
            added: vec![
                permission("modules.perm_config_write", "system.cpugovernor", true),
                permission("modules.perm_launch", "modules.perm_launch_detail", false),
            ],
            kept: vec![
                permission("modules.perm_hooks_launch", "", false),
                permission("modules.perm_cpu_profile", "", false),
            ],
            ..Offer::default()
        })),
    ));
    // Arquivos, a system app on by default: installed, with Desinstalar;
    // after it, the same page offers it again.
    let mut files_list = list.clone();
    let mut files_view = module_view();
    files_view.system_apps.push(crate::apps::Row {
        key: crate::apps::row("arquivos"),
        name: "Arquivos".into(),
        subtitle: String::new(),
        summary: String::new(),
        icon: None,
        art: None,
    });
    files_list.set_modules(std::sync::Arc::new(files_view));
    files_list.cursor = view.modules.len() + 1;
    files_list.handle(Button::A);
    let files_card = Card {
        owner: "archr-linux".into(),
        repo: "archr-module-arquivos".into(),
        id: "arquivos".into(),
        name: "Arquivos".into(),
        description: "Gerenciador de arquivos em dois painéis".into(),
        icon: "folder".into(),
        version: "1.0.0".into(),
        stars: 0,
        reviewed: true,
        ..Card::default()
    };
    let mut files_cards = vec![files_card.clone()];
    files_cards.extend(cards.iter().cloned());
    files_list.module_store_reply(StoreReply::Listed {
        tab: ModTab::Reviewed,
        cards: files_cards,
        problem: None,
    });
    let mut files = files_list.clone();
    files.handle(Button::A);
    files.module_store_reply(StoreReply::Offer(
        "archr-linux/archr-module-arquivos".into(),
        Ok(Box::new(Offer {
            card: files_card,
            version: "1.0.0".into(),
            installed: Some("1.0.0".into()),
            author: "archr-linux".into(),
            license: "GPL-3.0".into(),
            size: 4 * 1024,
            reviewed: true,
            permissions: vec![permission("modules.perm_files", "", true)],
            ..Offer::default()
        })),
    ));
    let mut files_off = files.clone();
    files_off.handle(Button::X);
    // Information's header: the version on one line beside the longest
    // device name on the right.
    let mut info = ready();
    info.info.version = "v3.0.3 · 20261118.3".into();
    info.info.device = "Game Console R36S Soysauce".into();
    info.info.kernel = "6.12.114".into();
    info.open(Page::Info);
    let mut from_card = list.clone();
    let mut here = module_view();
    here.modules.truncate(2);
    for (module, (id, source, version)) in here.modules.iter_mut().zip([
        ("arquivos", "archr-linux/archr-module-arquivos", "0.5.0"),
        ("itchio", "archr-linux/archr-module-itchio", "0.3.1"),
    ]) {
        module.id = id.into();
        module.source = source.into();
        module.version = version.into();
        module.reviewed = true;
    }
    from_card.set_modules(std::sync::Arc::new(here));
    from_card.cursor = 3;
    from_card.handle(Button::A);
    let item = |id: &str, name: &str, icon: &str, version: &str, reviewed| Card {
        repo: format!("{id}.tar.gz"),
        id: id.into(),
        name: name.into(),
        icon: icon.into(),
        version: version.into(),
        reviewed,
        on_card: true,
        ..Card::default()
    };
    from_card.module_store_reply(StoreReply::Listed {
        tab: ModTab::Installed,
        cards: vec![
            Card {
                owner: "archr-linux".into(),
                on_card: false,
                ..item("arquivos", "Arquivos", "folder", "0.5.0", false)
            },
            item("itchio", "Itch.io", "store", "0.4.0", true),
            item(
                "ajuste-cpu",
                "Ajuste automático de CPU",
                "cpu",
                "1.2.0",
                true,
            ),
            item("meu-modulo", "Meu módulo", "cpu", "0.1.0", false),
        ],
        problem: None,
    });
    from_card.module_store_reply(StoreReply::Listed {
        tab: ModTab::Reviewed,
        cards: Vec::new(),
        problem: Some("store.offline"),
    });
    from_card.cursor = 2;
    let mut nothing = from_card.clone();
    nothing.cursor = 0;
    nothing.module_store_reply(StoreReply::Listed {
        tab: ModTab::Installed,
        cards: Vec::new(),
        problem: None,
    });
    vec![
        ("modulos-cartao", from_card),
        ("modulos-cartao-vazio", nothing),
        ("sistema", system),
        ("informacoes", info),
        ("loja-modulo-fase2", api2),
        ("loja-modulo-sistema", actions),
        ("loja-modulo-atualizacao", update),
        ("loja-modulos-arquivos", files_list),
        ("loja-modulo-arquivos", files),
        ("loja-modulo-arquivos-desinstalado", files_off),
        ("modulos-auto", auto),
        ("modulo-detalhes", details),
        ("pagina-rica", rich),
        ("modulos", list),
        ("modulos-vazio", none),
        ("pagina-modulo", page),
        ("loja-modulos", store),
        ("permissoes", offer),
        ("tensoes", tuner_page()),
    ]
}
#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR required"]
fn capture_modules() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_SETTINGS_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let skin = std::env::var("ARCHR_SKIN").unwrap_or_else(|_| "default".into());
    let theme = Theme::load_over(&themes.join(&skin), &Theme::load(&themes.join("default")));
    let theme = theme.fitted(capture_size().0, capture_size().1);
    let images = tempfile::tempdir().unwrap();
    ui.theme_dir = Some(themes.join(&skin));
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    ui.root = Some(images.path().to_path_buf());
    let pages = module_pages(images.path());
    struct Data;
    impl crate::state::DataSource for Data {
        fn systems(&self) -> &[archr_index::cache::SystemEntry] {
            &[]
        }
        fn games(&self, _: &str) -> &[archr_index::Game] {
            &[]
        }
        fn origin(&self, _: &str, _: usize) -> Option<(String, usize)> {
            None
        }
        fn cores(&self, _: &str) -> Vec<(String, String)> {
            Vec::new()
        }
        fn current_core(&self, _: &str, _: usize) -> Option<(String, String)> {
            None
        }
    }
    let mut hub = crate::state::App::new(8);
    hub.modules = std::sync::Arc::new(module_view());
    hub.updates = 4;
    hub.screen = crate::state::Screen::StartHub {
        row: 0,
        tile: 3,
        shortcut: 0,
    };
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(name),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    for language in ["pt_BR", "ru", "es", "en", "de", "zh_CN"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        for (name, state) in &pages {
            let deadline = Instant::now() + Duration::from_secs(5);
            ui.switches.clear();
            loop {
                ui.snap_animations();
                ui.canvas.set_draw_color(color(theme.background));
                ui.canvas.clear();
                ui.settings_page(state, &theme).unwrap();
                let wanted = ui.store_wanted.clone();
                let ready = wanted
                    .iter()
                    .all(|p| ui.store_art.as_ref().is_some_and(|a| a.peek(p).is_some()));
                if ready || Instant::now() > deadline {
                    break;
                }
                ui.tick();
                std::thread::sleep(Duration::from_millis(20));
            }
            save(&mut ui, format!("{name}-{language}.png"));
        }
        ui.snap_animations();
        ui.draw(&hub, &Data, &theme, None).unwrap();
        ui.snap_animations();
        ui.draw(&hub, &Data, &theme, None).unwrap();
        save(&mut ui, format!("start-bloco-{language}.png"));
        let screen = std::mem::replace(
            &mut hub.screen,
            crate::state::Screen::StartHub {
                row: 2,
                tile: 1,
                shortcut: 0,
            },
        );
        ui.snap_animations();
        ui.draw(&hub, &Data, &theme, None).unwrap();
        ui.snap_animations();
        ui.draw(&hub, &Data, &theme, None).unwrap();
        save(&mut ui, format!("start-widget-{language}.png"));
        // The "control" style (Ellegance): the widgets in a 64 px band.
        let mut control = theme.clone();
        control.screens.start.control = true;
        ui.snap_animations();
        ui.draw(&hub, &Data, &control, None).unwrap();
        ui.snap_animations();
        ui.draw(&hub, &Data, &control, None).unwrap();
        save(&mut ui, format!("start-widget-control-{language}.png"));
        hub.screen = screen;
    }
}

/// Network › USB adapters, the announcement card and the save conversion
/// dialog (Rede-adaptadores, Dongle-aviso, Converter-save).
#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR required"]
fn capture_dongle_and_saves() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_SETTINGS_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let theme = Theme::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes/default"),
    );
    let theme = theme.fitted(capture_size().0, capture_size().1);
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    let advice = "seq\t3\nadded\t0bda:b733\n\
        dev\t0bda:b733\tRealtek RTL8733BU\twifi+bt\t2.4+5\t-\t-\t-\t-\tno_driver\n";
    let seen = "dev\t2604:0013\tAIC8800DC (Tenda AX300)\twifi\t2.4\taic8800_fdrv_usb\taic8800_fdrv_usb\twlan0\t-\tworks\n\
        dev\t0e8d:7663\tMediaTek MT7663U\twifi\t2.4+5\tmt7663u\tmt7663u\t-\tmediatek/mt7663pr2h.bin\tfirmware\n\
        dev\t1286:2043\tMarvell 88W8797\twifi\t2.4+5\tmwifiex_usb\tmwifiex_usb\t-\tmrvl/usb8797_uapsta.bin\tfirmware\n";
    let table =
        "date\t2026-10-30\nchip\tRTL8821CU\twifi\t2.4+5\nchip\tRTL8812BU / 8822BU\twifi\t2.4+5\n\
        chip\tRTL8188FTV / 8188EUS\twifi\t2.4\nchip\tMT7601U\twifi\t2.4\nchip\tRTL8761B\tbt\tbt\n";
    let mut usb = ready();
    let _ = usb.open_usb();
    usb.adapters = Some(crate::usb::Adapters::new(advice, seen, table));
    let mut usb_seen = usb.clone();
    usb_seen.cursor = 2;
    let mut usb_details = usb.clone();
    usb_details.usb_details = true;
    let mut wifi = ready();
    wifi.open(Page::Wifi);
    wifi.networks = vec![network("Casa_5G", "psk", 92, true)];
    wifi.cursor = wifi.wifi_rows() - 1;
    let mut games = ready();
    games.games.replace(vec![crate::settings::GameSystem {
        name: "nds".into(),
        fullname: "Nintendo DS".into(),
        cores: vec![
            crate::settings::GameCore {
                emulator: "drastic".into(),
                core: "drastic-arch".into(),
                default: true,
                options: Vec::new(),
            },
            crate::settings::GameCore {
                emulator: "melonds".into(),
                core: "melonds-sa".into(),
                default: false,
                options: Vec::new(),
            },
        ],
        saved: [(Id::Emulator, "melonds".to_owned())].into_iter().collect(),
        ..Default::default()
    }]);
    games.sync_games();
    games.open(Page::Games);
    games.cursor = 1;
    let offer = crate::convert::Offer {
        system: "nds".into(),
        from_name: "DraStic".into(),
        to_name: "melonDS".into(),
        from_ext: ".dsv".into(),
        to_ext: ".sav".into(),
        count: 12,
        keep: "roms/nds/.antes-melonds".into(),
        ..Default::default()
    };
    games.convert = Some(offer.clone());
    let mut n64 = games.clone();
    if let Some(offer) = n64.convert.as_mut() {
        offer.from_name = "Mupen64Plus-Next".into();
        offer.to_name = "Mupen64Plus".into();
        (offer.from_ext, offer.to_ext) = (".srm".into(), ".eep".into());
        offer.keep = "roms/n64/.antes-mupen64plus".into();
        (offer.count, offer.up_to, offer.replace) = (7, true, 2);
    }
    let mut later = games.clone();
    later.convert.as_mut().unwrap().on_convert = false;
    let mut converting = ready();
    converting.open(Page::Games);
    converting.converting = true;
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(name),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    let shelf = Shelf::new();
    let languages =
        std::env::var("ARCHR_SETTINGS_CAPTURE_LANGUAGES").unwrap_or_else(|_| "pt_BR,ru".into());
    for language in languages.split(',') {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        for (name, state) in [
            ("usb-adapters", &usb),
            ("usb-adapters-seen", &usb_seen),
            ("usb-details", &usb_details),
            ("wifi-usb-row", &wifi),
            ("convert-settings", &games),
            ("convert-later", &later),
            ("convert-n64", &n64),
            ("convert-working", &converting),
        ] {
            for _ in 0..2 {
                ui.canvas.set_draw_color(color(theme.background));
                ui.canvas.clear();
                ui.settings_page(state, &theme).unwrap();
                ui.snap_animations();
            }
            save(&mut ui, format!("{name}-{language}.png"));
        }
        let advice = crate::usb::Advice::parse(advice);
        let mut app = crate::state::App::new(10);
        app.cursor = 1;
        for (name, adapter) in [
            ("dongle-card", advice.now[0].clone()),
            ("dongle-card-works", crate::usb::parse_seen(seen)[0].clone()),
        ] {
            ui.shell.dongle = Some(crate::usb::Card {
                adapter,
                chips: crate::usb::Table::parse(table).chips,
                since: Instant::now(),
            });
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw(&app, &shelf, &theme, None).unwrap();
            }
            save(&mut ui, format!("{name}-{language}.png"));
        }
        ui.shell.dongle = None;
        app.convert = Some(crate::convert::Offer {
            rom: Some("Mario Kart DS.nds".into()),
            count: 1,
            ..offer.clone()
        });
        for _ in 0..2 {
            ui.snap_animations();
            ui.draw(&app, &shelf, &theme, None).unwrap();
        }
        save(&mut ui, format!("convert-game-{language}.png"));
    }
}

/// A game screen like the mockups' (sky, sun, hills, ground), to a file.
fn scene(
    path: &std::path::Path,
    (top, bottom, hill, ground): ([u8; 3], [u8; 3], [u8; 3], [u8; 3]),
) {
    image::RgbaImage::from_fn(640, 480, |x, y| {
        let (fx, fy) = (x as f32, y as f32);
        let t = fy / 480.;
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) as u8;
        let c = if (fx - 448.).hypot(fy - 106.) < 38. {
            [245, 240, 192]
        } else if fy > 365. {
            if (x / 62) % 2 == 0 {
                ground
            } else {
                ground.map(|v| v.saturating_sub(18))
            }
        } else if (fx - 96.).hypot(fy - 330.) < 150. || (fx - 344.).hypot(fy - 330.) < 100. {
            hill
        } else {
            [
                mix(top[0], bottom[0]),
                mix(top[1], bottom[1]),
                mix(top[2], bottom[2]),
            ]
        };
        image::Rgba([c[0], c[1], c[2], 255])
    })
    .save(path)
    .unwrap();
}

/// The status bar's Wi-Fi in its three states, in every bundled theme:
/// `ARCHR_STATUS_CAPTURE_DIR`, at `ARCHR_CAPTURE_SIZE`.
#[test]
#[ignore = "manual capture, ARCHR_STATUS_CAPTURE_DIR required"]
fn capture_status_wifi() {
    use crate::status::Radio;
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_STATUS_CAPTURE_DIR").expect("capture directory"),
    );
    let (width, height) = capture_size();
    let ttf;
    let creator;
    let mut ui = Ui::new(width, height, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let shelf = Shelf::new();
    for name in ["default", "praia"] {
        let theme = Theme::load(&themes.join(name)).fitted(width, height);
        ui.theme_dir = Some(themes.join(name));
        ui.set_motion(crate::motion::Motion::Off);
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        let mut app = crate::state::App::new(10);
        app.set_view(&theme.view(&theme.active_view));
        for (state, label) in [
            (Radio::Off, "off"),
            (Radio::On, "on"),
            (Radio::Connected, "connected"),
        ] {
            let mut status = crate::status::Status::new(
                Some(std::path::Path::new("/nonexistent")),
                Instant::now(),
            );
            status.clock = "14:32".into();
            status.wifi = state;
            status.battery = Some(crate::status::Battery {
                percent: 87,
                charging: false,
            });
            ui.shell.status = Some(status);
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw_with_settings(&app, &shelf, &theme, Default::default(), None)
                    .unwrap();
            }
            let pixels = ui
                .canvas
                .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                .unwrap();
            image::save_buffer(
                output.join(format!("status-{name}-{width}x{height}-{label}.png")),
                &pixels,
                width,
                height,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}

/// The Start menu's radio switches: both adapters with Wi-Fi joined and a
/// Bluetooth device linked (Wi-Fi, then Bluetooth focused), and a console
/// without Bluetooth: `ARCHR_RADIOS_CAPTURE_DIR`, at `ARCHR_CAPTURE_SIZE`.
#[test]
#[ignore = "manual capture, ARCHR_RADIOS_CAPTURE_DIR required"]
fn capture_start_radios() {
    use crate::status::{Radio, Radios};
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_RADIOS_CAPTURE_DIR").expect("capture directory"),
    );
    let (width, height) = capture_size();
    let ttf;
    let creator;
    let mut ui = Ui::new(width, height, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let theme = Theme::load(&themes.join("default")).fitted(width, height);
    ui.theme_dir = Some(themes.join("default"));
    ui.set_motion(crate::motion::Motion::Off);
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
    let shelf = Shelf::new();
    let mut app = crate::state::App::new(10);
    app.set_view(&theme.view(&theme.active_view));
    let both = Radios {
        wifi: true,
        bluetooth: true,
    };
    let wifi_only = Radios {
        bluetooth: false,
        ..both
    };
    for (name, radios, bluetooth, shortcut) in [
        ("both-wifi", both, Radio::Connected, 4),
        ("both-bluetooth", both, Radio::Connected, 5),
        ("no-bluetooth", wifi_only, Radio::Off, 4),
    ] {
        let mut status =
            crate::status::Status::new(Some(std::path::Path::new("/nonexistent")), Instant::now());
        status.clock = "14:32".into();
        status.wifi = Radio::Connected;
        status.bluetooth = bluetooth;
        status.radios = radios;
        status.network = Some(("Casa".into(), "192.168.0.42".into()));
        status.battery = Some(crate::status::Battery {
            percent: 87,
            charging: false,
        });
        ui.shell.status = Some(status);
        app.radios = radios;
        app.screen = crate::state::Screen::StartHub {
            row: 1,
            tile: 1,
            shortcut,
        };
        for _ in 0..2 {
            ui.snap_animations();
            ui.draw(&app, &shelf, &theme, None).unwrap();
        }
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(format!("start-{name}-{width}x{height}.png")),
            &pixels,
            width,
            height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

#[test]
#[ignore = "manual capture, ARCHR_RESUME_CAPTURE_DIR required"]
fn capture_resume() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_RESUME_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let theme = Theme::load(&themes.join("default"));
    let theme = theme.fitted(capture_size().0, capture_size().1);
    ui.theme_dir = Some(themes.join("default"));
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    let mut status =
        crate::status::Status::new(Some(std::path::Path::new("/nonexistent")), Instant::now());
    status.clock = "14:32".into();
    status.wifi = crate::status::Radio::Connected;
    status.battery = Some(crate::status::Battery {
        percent: 87,
        charging: false,
    });
    ui.shell.status = Some(status);
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(name),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    let dir = tempfile::tempdir().unwrap();
    let pictures: Vec<_> = [
        (
            [92, 148, 252],
            [156, 196, 255],
            [63, 163, 77],
            [200, 116, 58],
        ),
        (
            [29, 59, 110],
            [77, 138, 208],
            [46, 110, 142],
            [216, 192, 112],
        ),
        ([43, 26, 74], [208, 96, 106], [90, 58, 106], [58, 42, 64]),
        ([14, 42, 26], [46, 122, 74], [30, 90, 52], [74, 58, 34]),
    ]
    .iter()
    .enumerate()
    .map(|(n, colors)| {
        let path = dir.path().join(format!("{n}.png"));
        scene(&path, *colors);
        path
    })
    .collect();
    let mut cache = crate::covers::CoverCache::new(&creator, dir.path().join("thumbs"), 640, 480);
    let deadline = Instant::now() + Duration::from_secs(5);
    while pictures.iter().any(|p| cache.peek(p).is_none()) && Instant::now() < deadline {
        cache.request(&pictures);
        cache.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let shelf = Shelf::new();
    let recent = |n: usize, picture: Option<usize>, entry: bool, ago: u64| crate::resume::Recent {
        system: "snes".into(),
        game: n,
        name: shelf.games[n].name.clone(),
        picture: picture.map(|p| pictures[p].clone()),
        left: Some(now - ago),
        entry: entry.then(|| "--entryslot=auto".into()),
    };
    let mut resume = Settings::default();
    resume.loading = false;
    resume.open(Page::Resume);
    let mut power = Settings::default();
    power.loading = false;
    power.open(Page::Power);
    power.values.insert(Id::Idle, "5".into());
    power.values.insert(Id::IdleGame, "15".into());
    power.values.insert(Id::Suspend, "off".into());
    let mut in_game = Settings::default();
    in_game.loading = false;
    in_game.open(Page::InGame);
    let mut performance = Settings::default();
    performance.loading = false;
    performance.turbo_supported = true;
    performance.open(Page::Performance);
    performance.values.insert(Id::Governor, "ondemand".into());
    for language in ["pt_BR", "ru", "de", "zh_CN", "en", "es"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        for (name, state) in [
            ("config-retomar", &resume),
            ("config-energia", &power),
            ("config-durante-jogo", &in_game),
            ("config-desempenho", &performance),
        ] {
            ui.switches.clear();
            for _ in 0..2 {
                ui.snap_animations();
                ui.canvas.set_draw_color(color(theme.background));
                ui.canvas.clear();
                ui.settings_page(state, &theme).unwrap();
            }
            save(&mut ui, format!("{name}-{language}.png"));
        }
        let art = crate::render::Art {
            pictures: Some(&cache),
            ..Default::default()
        };
        let mut app = crate::state::App::new(1);
        app.screen = crate::state::Screen::Switcher;
        app.switcher = vec![
            recent(4, Some(0), true, 7200),
            recent(0, Some(1), true, 20),
            recent(7, Some(2), false, 86_400 * 3),
            recent(2, None, false, 86_400 * 9),
            recent(5, Some(3), true, 86_400 * 12),
            recent(8, None, false, 86_400 * 20),
        ];
        app.cursor = 1;
        let frame = |ui: &mut Ui, app: &crate::state::App, name: &str| {
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw_with_settings(app, &shelf, &theme, art, None)
                    .unwrap();
            }
            save(ui, format!("{name}-{language}.png"));
        };
        frame(&mut ui, &app, "alternador");
        app.cursor = 2;
        frame(&mut ui, &app, "alternador-sem-retomar");
        app.switcher.clear();
        frame(&mut ui, &app, "alternador-vazio");
        app.screen = crate::state::Screen::Resume;
        app.boot = Some(crate::resume::Boot {
            game: recent(0, Some(1), true, 86_400),
            ready: true,
            power_off: true,
            progress: 0.6,
        });
        frame(&mut ui, &app, "retomar-boot");
        app.boot = Some(crate::resume::Boot {
            game: recent(7, None, false, 600),
            ready: true,
            power_off: true,
            progress: 0.2,
        });
        frame(&mut ui, &app, "retomar-boot-sem-estado");
    }
}

/// The automatic CPU tuning module (examples/modules/ajuste-cpu) as it
/// shows on a device after some games, in `language`: its texts come from
/// the module's own locales (Modulo-ajuste-auto, Modulo-ajuste-jogo).
fn tune_pages(language: &str, picture: &std::path::Path) -> Vec<(&'static str, Settings)> {
    use crate::modules::{
        Item, Module, Page as ModPage, Permission, Row as ModRow, RowKind, Tone, View as ModView,
    };
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/modules/ajuste-cpu");
    let table = |lang: &str| -> toml::Table {
        std::fs::read_to_string(root.join(format!("locales/{lang}.toml")))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    };
    let (own, en) = (table(language), table("en"));
    let tr = |text: &str, args: &[(&str, &str)]| -> String {
        let Some(key) = text.strip_prefix('@') else {
            return text.to_owned();
        };
        let mut text = own
            .get(key)
            .or_else(|| en.get(key))
            .and_then(|v| v.as_str())
            .unwrap_or(key)
            .to_owned();
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    };
    let svg = |name: &str| {
        std::fs::read_to_string(root.join(format!("icons/{name}.svg")))
            .ok()
            .map(Into::into)
    };
    let row = |kind, label: &str, section: Option<&str>| ModRow {
        label: tr(label, &[]),
        subtitle: None,
        section: section.map(|s| tr(s, &[])),
        kind,
        default: String::new(),
    };
    let action = |name: &str, label: &str, icon: &str| {
        row(
            RowKind::Action {
                action: name.into(),
                confirm: None,
                icon: svg(icon),
            },
            label,
            None,
        )
    };
    let module = Module {
        id: "ajuste-cpu".into(),
        name: tr("@title", &[]),
        version: "1.0.0".into(),
        license: "MIT".into(),
        icon: svg("cpu"),
        enabled: true,
        granted: true,
        source: "archr-linux/archr-ajuste-cpu".into(),
        reviewed: true,
        permissions: vec![
            Permission {
                key: "modules.perm_hooks_launch",
                detail: "modules.perm_hooks_launch_detail".into(),
                sensitive: false,
            },
            Permission {
                key: "modules.perm_cpu_tune",
                detail: "modules.perm_cpu_tune_detail".into(),
                sensitive: false,
            },
            Permission {
                key: "modules.perm_page",
                detail: String::new(),
                sensitive: false,
            },
        ],
        pages: vec![
            ModPage {
                id: "main".into(),
                title: tr("@title", &[]),
                detail: false,
                hint: Some(tr("@hint.page", &[])),
                aside: Vec::new(),
                aside_note: None,
                rows: vec![
                    row(
                        RowKind::Stats {
                            id: "resumo".into(),
                        },
                        "",
                        None,
                    ),
                    row(
                        RowKind::List {
                            id: "jogos".into(),
                            open: Some(1),
                            alt: Some(("reaprender".into(), tr("@hint.relearn", &[]))),
                        },
                        "",
                        Some("@section.games"),
                    ),
                ],
            },
            ModPage {
                id: "jogo".into(),
                title: tr("@title", &[]),
                detail: true,
                hint: Some(tr("@hint.detail", &[])),
                aside: Vec::new(),
                aside_note: None,
                rows: vec![
                    row(
                        RowKind::Header {
                            id: "cabeca".into(),
                        },
                        "",
                        None,
                    ),
                    row(
                        RowKind::Bars {
                            id: "barras".into(),
                        },
                        "@bars.title",
                        None,
                    ),
                    ModRow {
                        default: tr("@note", &[]),
                        ..row(RowKind::Text { id: "nota".into() }, "", None)
                    },
                    row(RowKind::Facts { id: "fatos".into() }, "", None),
                    action("reaprender", "@button.relearn", "refresh-cw"),
                    action("maximo", "@button.max", "zap"),
                ],
            },
        ],
        ..Module::default()
    };
    let item = |title: &str, sub: String, value: &str, detail: String, badge: &str, tone| Item {
        id: title.to_lowercase().replace(' ', "-"),
        title: title.into(),
        subtitle: sub,
        value: value.into(),
        action: Some("detalhes".into()),
        detail,
        badge: badge.into(),
        tone,
        ..Item::default()
    };
    let learned = |system: &str, n: &str| tr("@sub.learned", &[("system", system), ("n", n)]);
    let saving = |pct: &str| tr("@detail.saving", &[("pct", pct)]);
    let games = vec![
        item(
            "Chrono Trigger",
            tr(
                "@sub.testing",
                &[("system", "Super Nintendo"), ("mhz", "816 MHz")],
            ),
            "",
            tr("@detail.session", &[("n", "2"), ("of", "3")]),
            &tr("@badge.learning", &[]),
            Tone::Info,
        ),
        item(
            "Super Mario 64",
            tr("@sub.out", &[("system", "Nintendo 64")]),
            "",
            tr("@detail.always", &[("mhz", "1416 MHz")]),
            &tr("@badge.out", &[]),
            Tone::Muted,
        ),
        item(
            "Super Mario World",
            learned("Super Nintendo", "6"),
            "816 MHz",
            saving("38"),
            "",
            Tone::Plain,
        ),
        item(
            "Pokémon Emerald",
            learned("Game Boy Advance", "4"),
            "1008 MHz",
            saving("27"),
            "",
            Tone::Plain,
        ),
        item(
            "Castlevania: SotN",
            learned("PlayStation", "3"),
            "1008 MHz",
            saving("16"),
            "",
            Tone::Plain,
        ),
    ];
    let stat = |title: &str, value: &str, subtitle: String, tone| Item {
        title: tr(title, &[]),
        value: value.into(),
        subtitle,
        tone,
        ..Item::default()
    };
    let bar = |mhz: &str, speed: u8, tone| Item {
        title: mhz.into(),
        value: format!("{speed}%"),
        progress: Some(speed),
        tone,
        ..Item::default()
    };
    let fact = |title: &str, value: &str, tone| Item {
        title: tr(title, &[]),
        value: value.into(),
        tone,
        ..Item::default()
    };
    let mut view = ModView {
        modules: vec![module],
        ..ModView::default()
    };
    let target = |t: &str| ("ajuste-cpu".to_owned(), t.to_owned());
    view.items.insert(
        target("row:resumo"),
        vec![
            stat(
                "@stat.saving",
                "−22%",
                tr("@stat.saving_sub", &[]),
                Tone::Good,
            ),
            stat(
                "@stat.learned",
                "14",
                tr("@stat.learned_sub", &[]),
                Tone::Plain,
            ),
            stat(
                "@stat.learning",
                "3",
                tr("@stat.learning_sub", &[("n", "3")]),
                Tone::Plain,
            ),
        ],
    );
    view.items.insert(target("row:jogos"), games);
    let game = ("snes".to_owned(), "snes/Super Mario World.sfc".to_owned());
    view.items.insert(
        target("row:cabeca"),
        vec![Item {
            id: "super-mario-world".into(),
            title: "Super Mario World".into(),
            subtitle: tr(
                "@sub.core",
                &[("system", "Super Nintendo"), ("core", "snes9x")],
            ),
            badge: tr("@badge.learned", &[]),
            tone: Tone::Good,
            game: Some(game.clone()),
            ..Item::default()
        }],
    );
    view.items.insert(
        target("row:barras"),
        vec![
            bar("408 MHz", 96, Tone::Bad),
            bar("816 MHz", 68, Tone::Info),
            bar("1008 MHz", 57, Tone::Plain),
            bar("1416 MHz", 44, Tone::Plain),
        ],
    );
    view.items.insert(
        target("row:fatos"),
        vec![
            fact("@fact.cap", "816 MHz", Tone::Plain),
            fact("@fact.sessions", "6", Tone::Plain),
            fact("@fact.limit", "0%", Tone::Plain),
            fact("@fact.saving", "−38%", Tone::Good),
            fact(
                "@fact.battery",
                &tr("@fact.minutes", &[("n", "40")]),
                Tone::Plain,
            ),
        ],
    );
    let view = std::sync::Arc::new(view);
    let mut list = ready();
    list.set_modules(view.clone());
    list.open(Page::System);
    list.open(Page::Modules);
    let mut auto = list.clone();
    auto.open_module_page("ajuste-cpu", 0);
    auto.cursor = 2;
    let mut learning = auto.clone();
    learning.cursor = 0;
    let mut detail = auto.clone();
    detail.modules.images.insert(game, picture.to_path_buf());
    detail.handle(Button::A);
    let mut details = list.clone();
    details.handle(Button::Y);
    vec![
        ("ajuste-auto", auto),
        ("ajuste-aprendendo", learning),
        ("ajuste-jogo", detail),
        ("ajuste-detalhes", details),
    ]
}
#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR required"]
fn capture_tune() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_SETTINGS_CAPTURE_DIR").expect("capture directory"),
    );
    let (ttf, creator);
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let theme = Theme::load(&themes.join("default"));
    let theme = theme.fitted(capture_size().0, capture_size().1);
    let images = tempfile::tempdir().unwrap();
    ui.theme_dir = Some(themes.join("default"));
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    ui.root = Some(images.path().to_path_buf());
    // A game picture: sky, hills and ground.
    let picture = images.path().join("smw.png");
    image::RgbaImage::from_fn(256, 224, |_, y| match y {
        0..=140 => image::Rgba([92 + (y / 4) as u8, 148 + (y / 4) as u8, 252, 255]),
        141..=180 => image::Rgba([63, 163, 77, 255]),
        _ => image::Rgba([200, 116, 58, 255]),
    })
    .save(&picture)
    .unwrap();
    for language in ["pt_BR", "ru", "es", "en", "de", "zh_CN"] {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        for (name, state) in tune_pages(language, &picture) {
            let deadline = Instant::now() + Duration::from_secs(5);
            ui.switches.clear();
            loop {
                ui.snap_animations();
                ui.canvas.set_draw_color(color(theme.background));
                ui.canvas.clear();
                ui.settings_page(&state, &theme).unwrap();
                let wanted = ui.store_wanted.clone();
                let ready = wanted
                    .iter()
                    .all(|p| ui.store_art.as_ref().is_some_and(|a| a.peek(p).is_some()));
                if ready || Instant::now() > deadline {
                    break;
                }
                ui.tick();
                std::thread::sleep(Duration::from_millis(20));
            }
            let pixels = ui
                .canvas
                .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                .unwrap();
            image::save_buffer(
                output.join(format!("{name}-{language}.png")),
                &pixels,
                capture_size().0,
                capture_size().1,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}

/// Frames 640x480 must keep, pixel for pixel (tests/golden/640x480): the
/// systems list and tiles, games, details, the quick menu, the Start menu,
/// the switcher, settings with a dialog settled and halfway through its
/// fade. Everything that could vary is fixed: the shipped fonts, the clock
/// and status, no console pictures, generated covers and screens, and the
/// frame time of the fade. `ARCHR_GOLDEN_UPDATE=1` writes them again (after
/// a deliberate change, or a FreeType that hints differently).
#[test]
fn golden_frames_at_640x480() {
    let _sdl = crate::SDL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let golden = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/640x480");
    let update = std::env::var_os("ARCHR_GOLDEN_UPDATE").is_some();
    let ttf;
    let creator;
    let mut ui = Ui::new(640, 480, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let theme = Theme::load(&themes.join("default"));
    let empty = tempfile::tempdir().unwrap();
    // No console pictures: the generated card, the same on every host.
    ui.theme_dir = Some(empty.path().to_path_buf());
    ui.default_theme_dir = Some(empty.path().to_path_buf());
    ui.set_motion(crate::motion::Motion::Off);
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
    let mut status = crate::status::Status::new(Some(empty.path()), Instant::now());
    status.clock = "14:32".into();
    status.wifi = crate::status::Radio::Connected;
    // Both radios: the Start menu shows both switches.
    status.radios = crate::status::Radios {
        wifi: true,
        bluetooth: true,
    };
    status.battery = Some(crate::status::Battery {
        percent: 87,
        charging: false,
    });
    ui.shell.status = Some(status);
    let cover = box_art(&creator);
    let shelf = Shelf::new();
    let picture = empty.path().join("screen.png");
    scene(
        &picture,
        (
            [92, 148, 252],
            [156, 196, 255],
            [63, 163, 77],
            [200, 116, 58],
        ),
    );
    let mut cache = crate::covers::CoverCache::new(&creator, empty.path().join("thumbs"), 640, 480);
    let wanted = [picture.clone()];
    let deadline = Instant::now() + Duration::from_secs(5);
    while cache.peek(&picture).is_none() && Instant::now() < deadline {
        cache.request(&wanted);
        cache.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut frames: Vec<(&str, Vec<u8>)> = Vec::new();
    let mut keep = |ui: &mut Ui, name| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        frames.push((name, pixels));
    };
    let browse = |ui: &mut Ui, app: &crate::state::App, theme: &Theme, art| {
        for _ in 0..2 {
            ui.snap_animations();
            ui.draw_with_settings(app, &shelf, theme, art, None)
                .unwrap();
        }
    };
    let with_cover = crate::render::Art {
        cover: Some(&cover),
        ..Default::default()
    };
    let mut app = crate::state::App::new(10);
    app.radios = ui.radios();
    app.set_view(&theme.view(&theme.active_view));
    app.cursor = 1;
    browse(&mut ui, &app, &theme, Default::default());
    keep(&mut ui, "systems");
    let mut vitrine = theme.clone();
    vitrine.active_view = "vitrine".into();
    browse(&mut ui, &app, &vitrine, Default::default());
    keep(&mut ui, "systems-vitrine");
    app.handle(crate::state::Button::A, &shelf);
    app.cursor = 3;
    browse(&mut ui, &app, &theme, with_cover);
    keep(&mut ui, "games");
    app.handle(crate::state::Button::Y, &shelf);
    browse(&mut ui, &app, &theme, with_cover);
    keep(&mut ui, "quick-menu");
    // By folder (Pastas-lista, Pastas-dentro), then the search (Pastas-busca).
    {
        let mut folders = Shelf::new();
        folders.dirs = vec!["Hacks", "", "Hacks", "", "Traduções", "Hacks", "", "", ""];
        for game in folders.games.iter_mut().step_by(2) {
            game.image = Some(picture.clone());
        }
        let covers = crate::render::Art {
            covers: Some(&cache),
            ..Default::default()
        };
        let mut list = crate::state::App::new(10);
        list.set_view(&theme.view(&theme.active_view));
        list.screen = crate::state::Screen::games("snes");
        for (name, art) in [("games-folders", covers), ("games-folder", with_cover)] {
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw_with_settings(&list, &folders, &theme, art, None)
                    .unwrap();
            }
            keep(&mut ui, name);
            list.handle(crate::state::Button::A, &folders);
            list.cursor = 1;
        }
        list.handle(crate::state::Button::Y, &folders);
        list.cursor = list
            .quick_menu_items(&folders)
            .iter()
            .position(|i| *i == crate::state::QuickItem::Search)
            .unwrap();
        list.handle(crate::state::Button::A, &folders);
        list.search.as_mut().unwrap().keyboard =
            crate::keyboard::Keyboard::new(crate::keyboard::Mode::Text, "su".into());
        for _ in 0..2 {
            ui.snap_animations();
            ui.draw_with_settings(&list, &folders, &theme, Default::default(), None)
                .unwrap();
        }
        keep(&mut ui, "search");
    }
    // The systems menu: the divider sits above the power actions.
    let mut systems_menu = crate::state::App::new(10);
    systems_menu.set_view(&theme.view(&theme.active_view));
    systems_menu.cursor = 1;
    systems_menu.handle(crate::state::Button::Y, &shelf);
    browse(&mut ui, &systems_menu, &theme, Default::default());
    keep(&mut ui, "systems-menu");
    app.screen = crate::state::Screen::Details {
        system: "snes".into(),
        game: 4,
    };
    browse(&mut ui, &app, &theme, with_cover);
    keep(&mut ui, "details");
    // An app (API 4): its catalog in the games layout, an item's detail in
    // the details layout, with the module's own picture.
    {
        use crate::apps::{
            Action, Chip, Fact, Item, Layout, Message, Prep, Screen as Page, Session, Transfer,
        };
        use crate::modules::Tone;
        let mut session = Session::new("demo", "Demo catalog", true);
        let items = ["Pixel Hop", "Blue Lines", "Red Shift", "Violet Sky"]
            .iter()
            .enumerate()
            .map(|(n, title)| Item {
                id: format!("g{n}"),
                title: (*title).into(),
                subtitle: "Game Boy · ArchR · 2026".into(),
                badge: if n == 1 { "Instalado" } else { "Grátis" }.into(),
                tone: if n == 1 { Tone::Good } else { Tone::Info },
                image: Some(picture.clone()),
            })
            .collect();
        let chips = ["Todos", "GB", "GBC", "GBA", "NES"]
            .iter()
            .enumerate()
            .map(|(n, label)| Chip {
                id: format!("c{n}"),
                label: (*label).into(),
                selected: n == 1,
            })
            .collect();
        session.apply(Message::Show(Box::new(Page {
            id: "catalog".into(),
            title: "Catálogo".into(),
            chips,
            items,
            y: Some(Action {
                label: "Ordenar".into(),
                action: "sort".into(),
                ..Action::default()
            }),
            footer: "1.240 jogos".into(),
            ..Page::default()
        })));
        session.top_mut().unwrap().cursor = 1;
        ui.shell.app = Some(session);
        browse(&mut ui, &app, &theme, with_cover);
        keep(&mut ui, "app-collection");
        let detail = Page {
            id: "game:g1".into(),
            title: "Blue Lines".into(),
            layout: Layout::Detail,
            subtitle: "Game Boy · ArchR · 2025".into(),
            facts: vec![
                Fact {
                    title: "Preço".into(),
                    value: "Grátis".into(),
                    tone: Tone::Good,
                },
                Fact {
                    title: "Tamanho".into(),
                    value: "128 KB".into(),
                    tone: Tone::Plain,
                },
            ],
            text: "Um cartucho de teste do catálogo de demonstração. ".repeat(12),
            buttons: vec![
                Action {
                    id: "get".into(),
                    label: "Baixando".into(),
                    action: "get".into(),
                    progress: Some(42),
                    ..Action::default()
                },
                Action {
                    id: "page".into(),
                    label: "Página".into(),
                    action: "page".into(),
                    ..Action::default()
                },
            ],
            ..Page::default()
        };
        ui.shell
            .app
            .as_mut()
            .unwrap()
            .apply(Message::Show(Box::new(detail.clone())));
        let shot = crate::render::Art {
            shot: Some(&cover),
            ..Default::default()
        };
        browse(&mut ui, &app, &theme, shot);
        keep(&mut ui, "app-detail");
        // Downloading (Progresso-itch-baixando): the steps above the
        // buttons, the bytes below, three buttons on one line and A's hint.
        let mut busy = detail;
        busy.buttons[0].hint = Some("Cancelar download".into());
        busy.buttons.insert(
            1,
            Action {
                id: "delete".into(),
                label: "Apagar download".into(),
                action: "delete".into(),
                disabled: true,
                ..Action::default()
            },
        );
        busy.transfer = Some(Transfer::new(Prep {
            steps: vec!["Baixar".into(), "Instalar em Game Boy".into()],
            step: 0,
            done: 16_462_643,
            total: 28_311_552,
        }));
        ui.shell
            .app
            .as_mut()
            .unwrap()
            .apply(Message::Show(Box::new(busy)));
        browse(&mut ui, &app, &theme, shot);
        keep(&mut ui, "app-detail-transfer");
        ui.shell.app = None;
    }
    app.screen = crate::state::Screen::StartHub {
        row: 0,
        tile: 1,
        shortcut: 0,
    };
    browse(&mut ui, &app, &theme, Default::default());
    keep(&mut ui, "start");
    app.screen = crate::state::Screen::Switcher;
    app.switcher = vec![crate::resume::Recent {
        system: "snes".into(),
        game: 0,
        name: shelf.games[0].name.clone(),
        picture: Some(picture.clone()),
        left: Some(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
                - 20,
        ),
        entry: Some("--entryslot=auto".into()),
    }];
    app.cursor = 0;
    let pictures = crate::render::Art {
        pictures: Some(&cache),
        ..Default::default()
    };
    browse(&mut ui, &app, &theme, pictures);
    keep(&mut ui, "switcher");
    // Appearance: the game's picture behind the switcher, under a curtain.
    let mut curtained = theme.clone();
    curtained.user.switcher_curtain = Some(60);
    browse(&mut ui, &app, &curtained, pictures);
    keep(&mut ui, "switcher-curtain");
    // The idle screen (Inatividade) over the switcher, which it hides:
    // everything on, over black, then over the last game's picture.
    let mut idle = idle_sample(Some(picture.clone()));
    ui.shell.idle = Some(idle.clone());
    browse(&mut ui, &app, &theme, pictures);
    keep(&mut ui, "idle");
    idle.prefs.background = crate::idle::Background::Cover;
    idle.picture = Some(picture.clone());
    ui.shell.idle = Some(idle.clone());
    browse(&mut ui, &app, &theme, pictures);
    keep(&mut ui, "idle-cover");
    // Only the clock and the date: the middle takes the screen.
    idle.prefs = crate::idle::Prefs {
        weather: false,
        status: false,
        music: false,
        last_game: false,
        ..crate::idle::Prefs::default()
    };
    ui.shell.idle = Some(idle);
    browse(&mut ui, &app, &theme, pictures);
    keep(&mut ui, "idle-clock");
    ui.shell.idle = None;
    // Settings read "updated 5 s ago" against this frame time.
    let start = ui.born + Duration::from_secs(10);
    let settled = |ui: &mut Ui, state: &Settings| {
        for _ in 0..2 {
            ui.frame.now = start;
            ui.snap_animations();
            ui.canvas.set_draw_color(color(theme.background));
            ui.canvas.clear();
            ui.settings_page(state, &theme).unwrap();
        }
    };
    let mut root = Settings::default();
    root.loading = false;
    settled(&mut ui, &root);
    keep(&mut ui, "settings");
    let launcher_pages = pages();
    for (golden_name, sample) in [
        ("settings-biblioteca", "config-launcher"),
        ("settings-biblioteca-pergunta", "config-launcher-pergunta"),
        ("settings-biblioteca-aviso", "config-launcher-aviso"),
        ("settings-sistema", "config-sistema"),
        ("settings-sistema-manutencao", "config-sistema-manutencao"),
        ("settings-rede", "config-rede"),
        ("settings-energia", "config-energia"),
        ("settings-energia-zerar", "config-energia-zerar"),
        ("settings-energia-desconectar", "config-energia-desconectar"),
        ("settings-inatividade", "config-inatividade"),
        ("settings-desempenho", "config-desempenho"),
        ("settings-desempenho-fim", "config-desempenho-fim"),
        ("settings-jogos-todos", "config-jogos-todos"),
    ] {
        let state = &launcher_pages.iter().find(|(n, _)| *n == sample).unwrap().1;
        settled(&mut ui, state);
        keep(&mut ui, golden_name);
    }
    let mut sound = root.clone();
    sound.open(Page::Sound);
    settled(&mut ui, &sound);
    keep(&mut ui, "settings-sound");
    let mut picture = root.clone();
    picture.open(Page::Image);
    picture.values.insert(Id::Gamma, "1.10".into());
    picture.values.insert(Id::ColorTemp, "4500".into());
    picture.values.insert(Id::Saturation, "60".into());
    settled(&mut ui, &picture);
    keep(&mut ui, "settings-image");
    let mut forget = pages()
        .into_iter()
        .find(|(name, _)| *name == "bluetooth-forget")
        .unwrap()
        .1;
    forget.bt_scanned = start.checked_sub(Duration::from_secs(5));
    settled(&mut ui, &forget);
    keep(&mut ui, "settings-dialog");
    // The same dialog 40 ms into its fade, at frame times set here.
    ui.set_motion(crate::motion::Motion::On);
    for (n, at) in [Duration::ZERO, Duration::from_millis(40)]
        .into_iter()
        .enumerate()
    {
        if n == 0 {
            // A frame without the dialog, so it enters afresh.
            ui.settle_entrances();
            ui.frame.now = start;
            ui.canvas.set_draw_color(color(theme.background));
            ui.canvas.clear();
            ui.settings_page(&root, &theme).unwrap();
            ui.settle_entrances();
        }
        ui.frame.now = start + at;
        ui.canvas.set_draw_color(color(theme.background));
        ui.canvas.clear();
        ui.settings_page(&forget, &theme).unwrap();
        ui.settle_entrances();
    }
    keep(&mut ui, "settings-dialog-fading");
    // Remote support stopped and opening (Suporte-parado,
    // Suporte-conectando); the open session's clock moves, so it is not here.
    ui.set_motion(crate::motion::Motion::Off);
    let mut remote = root.clone();
    remote.remote_supported = true;
    remote.remote_sync(None, true);
    remote.open(Page::RemoteSupport);
    settled(&mut ui, &remote);
    keep(&mut ui, "settings-remote");
    let opening = crate::support::Support::parse("state=connecting").unwrap();
    remote.remote_sync(Some(&opening), true);
    settled(&mut ui, &remote);
    keep(&mut ui, "settings-remote-opening");
    let mut changed = Vec::new();
    for (name, pixels) in frames {
        let path = golden.join(format!("{name}.png"));
        if update {
            std::fs::create_dir_all(&golden).unwrap();
            image::save_buffer(&path, &pixels, 640, 480, image::ColorType::Rgba8).unwrap();
            continue;
        }
        let expected = image::open(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .to_rgba8();
        let off = expected
            .as_raw()
            .chunks_exact(4)
            .zip(pixels.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        if off > 0 {
            let actual = std::env::temp_dir().join(format!("archr-golden-{name}.png"));
            image::save_buffer(&actual, &pixels, 640, 480, image::ColorType::Rgba8).unwrap();
            changed.push(format!("{name}: {off} pixels (now {})", actual.display()));
        }
    }
    assert!(changed.is_empty(), "640x480 changed: {changed:#?}");
}

/// Toasts (Avisos) over the systems list, a stack of an error and an
/// information, the left corner, and Settings › Appearance › Notifications:
/// `ARCHR_TOAST_CAPTURE_DIR`, at `ARCHR_CAPTURE_SIZE`.
#[test]
#[ignore = "manual capture, ARCHR_TOAST_CAPTURE_DIR required"]
fn capture_toasts() {
    use crate::toast::{Category, Kind, Toast};
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_TOAST_CAPTURE_DIR").expect("capture directory"),
    );
    let (width, height) = capture_size();
    let ttf;
    let creator;
    let mut ui = Ui::new(width, height, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let theme = Theme::load(&themes.join("default")).fitted(width, height);
    ui.theme_dir = Some(themes.join("default"));
    ui.set_motion(crate::motion::Motion::Off);
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    let mut status =
        crate::status::Status::new(Some(std::path::Path::new("/nonexistent")), Instant::now());
    status.clock = "14:32".into();
    status.wifi = crate::status::Radio::Connected;
    status.battery = Some(crate::status::Battery {
        percent: 87,
        charging: false,
    });
    ui.shell.status = Some(status);
    let shelf = Shelf::new();
    let mut app = crate::state::App::new(10);
    app.set_view(&theme.view(&theme.active_view));
    let mut page = ready();
    page.open(Page::Appearance);
    page.open(Page::Toasts);
    page.cursor = 2;
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(format!("{name}-{width}x{height}.png")),
            &pixels,
            width,
            height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    // Pushed this long ago: the time bars part spent.
    let ago = |ms| {
        Instant::now()
            .checked_sub(Duration::from_millis(ms))
            .unwrap()
    };
    let languages =
        std::env::var("ARCHR_SETTINGS_CAPTURE_LANGUAGES").unwrap_or_else(|_| "pt_BR,en".into());
    for language in languages.split(',') {
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
        let text = |key: &str| ui.shell.catalog.text(key);
        let joined =
            Toast::new(Kind::Done, Category::Network, text("toast.wifi_joined")).detail("Casa_5G");
        let failed = Toast::new(Kind::Error, Category::Errors, text("toast.scrape_failed"))
            .detail(text("settings.scrape_quota"));
        let found = Toast::new(
            Kind::Info,
            Category::Updates,
            ui.shell
                .catalog
                .plural("updates.available", 3., &[("count", "3")]),
        )
        .detail(ui.shell.catalog.format(
            "updates.card",
            &[("version", "3.0.3"), ("channel", &text("updates.stable"))],
        ));
        let long = Toast::new(Kind::Info, Category::Storage, "Cópia de segurança concluída")
            .detail("12 jogos salvos e 340 capturas de tela copiados para o cartão SD na pasta backups/2026-11-16, prontos para levar ao PC");
        for (name, toasts, left) in [
            ("toast-systems", vec![(joined.clone(), 1500)], false),
            (
                "toast-stack",
                vec![(failed.clone(), 2500), (found.clone(), 600)],
                false,
            ),
            ("toast-left", vec![(long, 900), (joined, 300)], true),
        ] {
            ui.shell.toasts = Default::default();
            ui.shell.toasts.prefs.left = left;
            ui.shell.toasts.prefs.show = [true; 4];
            for (toast, at) in toasts {
                ui.shell.toasts.push(toast, ago(at));
            }
            for _ in 0..2 {
                ui.snap_animations();
                ui.draw_with_settings(&app, &shelf, &theme, Default::default(), None)
                    .unwrap();
            }
            save(&mut ui, format!("{name}-{language}"));
        }
        // The START menu with the system and both stores waiting, the same
        // dot on each, and the module store's news.
        let mut hub = crate::state::App::new(10);
        hub.set_view(&theme.view(&theme.active_view));
        hub.screen = crate::state::Screen::StartHub {
            row: 1,
            tile: 1,
            shortcut: 3,
        };
        (hub.updates, hub.theme_updates, hub.module_updates) = (3, 1, 2);
        let modules = ui
            .shell
            .catalog
            .plural("toast.module_updates", 2., &[("count", "2")]);
        ui.shell.toasts = Default::default();
        ui.shell
            .toasts
            .push(Toast::new(Kind::Info, Category::Updates, modules), ago(600));
        for _ in 0..2 {
            ui.snap_animations();
            ui.draw_with_settings(&hub, &shelf, &theme, Default::default(), None)
                .unwrap();
        }
        save(&mut ui, format!("toast-start-badges-{language}"));
        ui.shell.toasts = Default::default();
        for _ in 0..2 {
            ui.snap_animations();
            ui.draw_with_settings(&app, &shelf, &theme, Default::default(), Some(&page))
                .unwrap();
        }
        save(&mut ui, format!("toast-settings-{language}"));
    }
}

/// The test theme's Settings (tests/themes/prateleiras, `[settings]`
/// sidebar, tiles and groups): the root, pages with switches and lists, and
/// both forms of the picker draw at 640x480, 720x720 and 480x320, the root
/// as a sidebar. ARCHR_SETTINGS_THEMED_DIR keeps the pictures.
#[test]
fn the_sidebar_theme_draws_settings_on_every_screen() {
    let out = std::env::var_os("ARCHR_SETTINGS_THEMED_DIR").map(std::path::PathBuf::from);
    sidebar_settings("tests/themes/prateleiras", out, None);
}

/// The shipped Ellegance's Settings, the same states and sizes; its 640x480
/// frames are golden (tests/golden/ellegance-640x480/config-*.png,
/// `ARCHR_GOLDEN_UPDATE=1` writes them again). ARCHR_ELLEGANCE_CAPTURE_DIR
/// keeps the pictures.
#[test]
fn ellegance_draws_settings_on_every_screen() {
    let out = std::env::var_os("ARCHR_ELLEGANCE_CAPTURE_DIR").map(std::path::PathBuf::from);
    sidebar_settings(
        "../../themes/ellegance",
        out,
        Some("tests/golden/ellegance-640x480"),
    );
}

fn sidebar_settings(theme_dir: &str, out: Option<std::path::PathBuf>, golden: Option<&str>) {
    let _sdl = crate::SDL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let default = Theme::load(&manifest.join("../../themes/default"));
    let base = Theme::load_over(&manifest.join(theme_dir), &default);
    let update = std::env::var_os("ARCHR_GOLDEN_UPDATE").is_some();
    let mut changed = Vec::new();
    assert!(base.screens.settings.sidebar && base.screens.settings.inset);
    let mut root = ready();
    root.cursor = 1;
    let mut states = vec![("raiz".to_owned(), root)];
    let wanted = [
        "wifi",
        "wifi-searching-a",
        "wifi-empty-a",
        "password",
        "services",
        "games",
        "sound-sliding",
        "imagem",
        "saves",
        "saves-destino",
        "saves-conflito",
        "config-launcher",
        "config-sistema-manutencao",
        "config-launcher-pergunta",
    ];
    // ARCHR_SETTINGS_EVERY: every page, to look them all over.
    let every = std::env::var_os("ARCHR_SETTINGS_EVERY").is_some();
    let mut chosen: Vec<(String, Settings)> = pages()
        .into_iter()
        .filter(|(n, _)| every || wanted.contains(n))
        .map(|(n, state)| (n.to_owned(), state))
        .collect();
    // ARCHR_SETTINGS_ALL: every page the launcher has, those with samples
    // elsewhere (achievements, updates, store, modules) and one plain state
    // for each page without a sample, to find any the theme misses.
    let images = tempfile::tempdir().unwrap();
    if std::env::var_os("ARCHR_SETTINGS_ALL").is_some() {
        let extra = cheevos_pages()
            .into_iter()
            .chain(updates_pages())
            .chain(store_pages(images.path()))
            .chain(module_pages(images.path()));
        chosen.extend(extra.map(|(n, state)| (n.to_owned(), state)));
        use Page::*;
        for page in [
            Root,
            Sound,
            System,
            Region,
            Info,
            Wifi,
            Bluetooth,
            Network,
            Games,
            Netplay,
            Scraper,
            ScraperMedia,
            Appearance,
            AccentColor,
            Storage,
            Mangohud,
            MangohudItems,
            Achievements,
            Controls,
            LauncherControls,
            Hotkeys,
            Store,
            Updates,
            UpdatePackages,
            Modules,
            ModuleStore,
            RaImport,
            RaImportList,
            Roms,
            RomsList,
            UsbAdapters,
            Diagnostics,
            Bios,
            Resume,
            Power,
            Image,
            SaveSync,
            SaveSyncTarget,
            Shortcuts,
            Toasts,
            ErrorReports,
            ReportText,
            PadTest,
            PadCalibrate,
            DateTime,
        ] {
            let mut state = ready();
            if page != Root {
                state.open(page);
            }
            if page == Info {
                state.info = sample_info();
                let mut detail = state.clone();
                detail.open(InfoDetail(2));
                chosen.push(("pagina-infodetail".into(), detail));
            }
            chosen.push((format!("pagina-{page:?}").to_lowercase(), state));
        }
    }
    if every {
        // Each long page also scrolled to its last row.
        let ends: Vec<_> = chosen
            .iter()
            .filter(|(_, s)| s.picker.is_none() && s.visible_rows().len() > 6)
            .map(|(n, s)| {
                let mut end = s.clone();
                end.cursor = s.visible_rows().len() - 1;
                (format!("{n}-scrolled"), end)
            })
            .collect();
        chosen.extend(ends);
    }
    states.extend(chosen);
    let picks = ["list-games-core", "list-timezone"];
    states.extend(
        lists()
            .into_iter()
            .filter(|(n, _)| picks.contains(n))
            .map(|(n, state)| (n.to_owned(), state)),
    );
    let all = std::env::var_os("ARCHR_SETTINGS_ALL").is_some();
    assert!(every || all || states.len() == 17, "every state found");
    let ttf = sdl2::ttf::init().unwrap();
    for (w, h) in [(640, 480), (720, 720), (480, 320)] {
        let creator;
        let mut ui = Ui::new(w, h, true).unwrap();
        creator = ui.canvas.texture_creator();
        let theme = base.fitted(w, h);
        ui.set_motion(crate::motion::Motion::Off);
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        ui.root = Some(images.path().to_path_buf());
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
        let mut status = crate::status::Status::new(None, Instant::now());
        status.clock = "14:32".into();
        ui.shell.status = Some(status);
        for (name, state) in &states {
            for _ in 0..2 {
                ui.canvas.set_draw_color(color(theme.background));
                ui.canvas.clear();
                ui.settings_page(state, &theme).unwrap();
                ui.snap_animations();
            }
            let pixels = ui
                .canvas
                .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                .unwrap();
            if name == "raiz" {
                // The sidebar's glass stands apart from the background.
                let scale = ui.frame.scale;
                let stage = (w as f32 - 640. * scale) / 2.;
                let x = (stage + 40. * scale) as usize;
                let y = (h / 2) as usize;
                let at = (y * w as usize + x) * 4;
                let bg = theme.background;
                assert_ne!(
                    &pixels[at..at + 3],
                    &[bg.r, bg.g, bg.b],
                    "sidebar at {w}x{h}"
                );
            }
            if let Some(out) = &out {
                image::save_buffer(
                    out.join(format!("config-{name}-{w}x{h}.png")),
                    &pixels,
                    w,
                    h,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
            // Pages that print no time ("updated 5 s ago") are golden.
            let steady = ["raiz", "games", "services", "list-games-core"];
            if let Some(golden) =
                golden.filter(|_| (w, h) == (640, 480) && steady.contains(&name.as_str()))
            {
                let path = manifest.join(golden).join(format!("config-{name}.png"));
                if update {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    image::save_buffer(&path, &pixels, w, h, image::ColorType::Rgba8).unwrap();
                    continue;
                }
                let expected = image::open(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                    .to_rgba8();
                let off = expected
                    .as_raw()
                    .chunks_exact(4)
                    .zip(pixels.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count();
                if off > 0 {
                    changed.push(format!("config-{name}: {off} pixels"));
                }
            }
        }
    }
    assert!(
        changed.is_empty(),
        "{theme_dir} 640x480 changed: {changed:#?}"
    );
}

/// `groups = "inset"`, at every scroll of every page: each row in the
/// list's window lies in exactly one group, groups never overlap, and none
/// stands past the window by more than its overhang. A note under a row
/// (Services, "Internet pelo PC") stays in its row's group.
#[test]
fn inset_groups_hold_every_visible_row_at_every_scroll() {
    let (top, bottom) = (VIEW_TOP, VIEW_BOTTOM);
    let mut cases: Vec<(String, Vec<Placement>)> = pages()
        .into_iter()
        .map(|(name, state)| {
            let rows = state.visible_rows();
            (name.to_owned(), placements(state.page(), &rows))
        })
        .collect();
    // The note as `services` lays it out: under one row, the row above
    // keeping it in view, the rows below moved down.
    let mut noted = placements(Page::Network, Page::Network.rows());
    let at = noted.len() / 2;
    noted[at].trail = 90.;
    noted[at - 1].trail = noted[at].end() - noted[at - 1].bottom();
    for place in &mut noted[at + 1..] {
        place.top += 90.;
    }
    cases.push(("services-note".into(), noted));
    for (name, positions) in &cases {
        let end = positions.last().map_or(top, |p| p.end());
        let mut offset = 0.;
        while offset <= (end - bottom).max(0.) {
            let boxes = group_boxes(positions, offset, (top, bottom));
            for pair in boxes.windows(2) {
                assert!(
                    pair[0].bottom < pair[1].top,
                    "{name} at {offset}: groups overlap {boxes:?}"
                );
            }
            for group in &boxes {
                assert!(
                    group.top >= top - GROUP_OVERHANG && group.bottom <= bottom + GROUP_OVERHANG,
                    "{name} at {offset}: {group:?} past the window"
                );
                assert!(
                    group
                        .rules
                        .iter()
                        .all(|y| (top..bottom).contains(y) && (group.top..group.bottom).contains(y)),
                    "{name} at {offset}: rules {group:?}"
                );
            }
            for (n, place) in positions.iter().enumerate() {
                let (from, to) = (
                    (place.top - offset).max(top),
                    (place.end() - offset).min(bottom),
                );
                if from >= to {
                    continue;
                }
                let holding = boxes
                    .iter()
                    .filter(|g| g.top <= from && to <= g.bottom)
                    .count();
                assert_eq!(holding, 1, "{name} at {offset}: row {n} in {boxes:?}");
            }
            offset += 1.;
        }
    }
}

/// The Ellegance's Jogos (title on its own line, groups) scrolled to its
/// last row on every screen: every row in view stands on one layer of its
/// group's fill, the group cut at the list's top runs to that edge, and
/// nothing of the list shows between the title and the list's top.
#[test]
fn ellegance_groups_follow_the_rows_scrolled_under_the_title() {
    let _sdl = crate::SDL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let default = Theme::load(&manifest.join("../../themes/default"));
    let base = Theme::load_over(&manifest.join("../../themes/ellegance"), &default);
    assert!(base.screens.settings.inset && base.screens.settings.title_below);
    // Games: long enough to scroll on every screen, in groups.
    let games = pages()
        .into_iter()
        .find(|(name, _)| *name == "games")
        .expect("the games page")
        .1;
    let rows = games.visible_rows();
    let positions = placements(Page::Games, &rows);
    let mut end = games.clone();
    end.cursor = rows.len() - 1;
    let ttf = sdl2::ttf::init().unwrap();
    for (w, h) in [(640, 480), (720, 720), (480, 320)] {
        let creator;
        let mut ui = Ui::new(w, h, true).unwrap();
        creator = ui.canvas.texture_creator();
        let theme = base.fitted(w, h);
        ui.set_motion(crate::motion::Motion::Off);
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
        // Where the page's stage stands under the title's line (under_title).
        let scale = ui.frame.scale;
        let line = ui.px(TITLE_LINE) as u32;
        let tall = h as f32 / scale - TITLE_LINE;
        let sw = ((640. * scale).round() as u32).clamp(1, w);
        let sh = ((tall * scale).round() as u32).clamp(1, h - line);
        let (sx, sy) = ((w - sw) / 2, line + (h - line - sh) / 2);
        let view_bottom = VIEW_BOTTOM + tall - 480.;
        let shot = |ui: &mut Ui, state: &Settings| {
            for _ in 0..2 {
                ui.canvas.set_draw_color(color(theme.background));
                ui.canvas.clear();
                ui.settings_page(state, &theme).unwrap();
                ui.snap_animations();
            }
            let pixels = ui
                .canvas
                .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                .unwrap();
            let offset = ui.settings_scroll.tween.target;
            // A pixel by its place in the stage, in screen pixels.
            let at = move |x: u32, y: u32| {
                let i = (((sy + y) * w + sx + x) * 4) as usize;
                [pixels[i], pixels[i + 1], pixels[i + 2]]
            };
            (offset, at)
        };
        // One layer of fill, from the list at rest.
        let px = |v: f32| (v * scale).round() as u32;
        let (rest, at) = shot(&mut ui, &games);
        assert_eq!(rest, 0.);
        let first = positions
            .iter()
            .enumerate()
            .find(|(n, _)| *n != games.cursor)
            .expect("a row")
            .1;
        let fill = at(px(22.), px(first.top + first.height / 2.));
        let bg = theme.background;
        assert_ne!(fill, [bg.r, bg.g, bg.b], "{w}x{h}: the group's fill");
        // Scrolled down to a row that leaves another cut under the title:
        // the last one, else the nearest above it (rows may line up exactly).
        let cut_at = |offset: f32| {
            positions.iter().any(|place| {
                let (from, to) = (place.top - offset, place.bottom() - offset);
                from < VIEW_TOP && to - VIEW_TOP >= 4.
            })
        };
        let mut end = end.clone();
        let (offset, at) = loop {
            // Each try scrolls from the top, as on opening the page.
            ui.settings_scroll = Default::default();
            let (offset, at) = shot(&mut ui, &end);
            if cut_at(offset) || end.cursor == 0 {
                break (offset, at);
            }
            end.cursor -= 1;
        };
        assert!(offset > 0., "{w}x{h}: scrolled");
        let mut cut = false;
        for (n, place) in positions.iter().enumerate() {
            let (from, to) = (
                (place.top - offset).max(VIEW_TOP),
                (place.bottom() - offset).min(view_bottom),
            );
            if n == end.cursor || to - from < 4. {
                continue;
            }
            cut |= from == VIEW_TOP;
            assert_eq!(
                at(px(22.), px((from + to) / 2.)),
                fill,
                "{w}x{h}: row {n} ({:?}) on one layer of its group",
                rows[n].id
            );
        }
        assert!(cut, "{w}x{h}: a row cut at the list's top");
        // The group cut at the top reaches the edge, square.
        let edge = px(VIEW_TOP);
        assert_eq!(at(px(22.), edge), fill, "{w}x{h}: cut at the top");
        // Nothing of the list in the pixel rows above its top, under the title.
        for y in edge - 3..edge {
            for x in (px(16.)..px(624.)).step_by(3) {
                assert_eq!(
                    at(x, y),
                    [bg.r, bg.g, bg.b],
                    "{w}x{h}: drawn at ({x}, {y}) above the list"
                );
            }
        }
    }
}

/// A ports list for the game menu captures, with a compatibility mark.
struct Ports {
    systems: Vec<archr_index::cache::SystemEntry>,
    games: Vec<archr_index::Game>,
    compat: (String, String),
}
impl crate::state::DataSource for Ports {
    fn systems(&self) -> &[archr_index::cache::SystemEntry] {
        &self.systems
    }
    fn games(&self, system: &str) -> &[archr_index::Game] {
        if system == "ports" {
            &self.games
        } else {
            &[]
        }
    }
    fn origin(&self, system: &str, game: usize) -> Option<(String, usize)> {
        Some((system.into(), game))
    }
    fn cores(&self, _: &str) -> Vec<(String, String)> {
        Vec::new()
    }
    fn current_core(&self, _: &str, _: usize) -> Option<(String, String)> {
        None
    }
    fn compat(&self, _: &str, _: usize) -> (String, String) {
        self.compat.clone()
    }
}

/// System › Port compatibility, the ports' switch in the game menu and
/// the toasts runemu.sh sends (Compat-ports), in the default theme and
/// Ellegance at 640x480 and 1024x768: `ARCHR_COMPAT_CAPTURE_DIR`.
#[test]
#[ignore = "manual capture, ARCHR_COMPAT_CAPTURE_DIR required"]
fn capture_compat() {
    use crate::settings::compat::{Facts, Mark, Port};
    use crate::toast::{Category, Kind, Toast};
    let _sdl = crate::SDL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_COMPAT_CAPTURE_DIR").expect("capture directory"),
    );
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let default = Theme::load(&themes.join("default"));
    let manifest = "VERSION=20261125\nSIZE=65671168\n";
    let link = |state: &Settings| {
        state
            .visible_rows()
            .iter()
            .position(|r| r.id == Id::CompatLink)
            .unwrap()
    };
    let port = |script: &str, mark| Port {
        script: script.into(),
        mark,
    };
    let ports = vec![
        port("Terminal-Launcher.sh", Mark::Learned),
        port("Halo.sh", Mark::Chosen),
        port("Cuphead.sh", Mark::Refused),
    ];
    let page = |facts: Facts| {
        let mut state = ready();
        state.compat_supported = true;
        state.open(Page::System);
        state.cursor = link(&state);
        state.handle(Button::A);
        state.compat_done(Ok(None), facts);
        state
    };
    let missing = page(Facts::parse(manifest, "installed: no\n", Vec::new()));
    let mut downloading = missing.clone();
    downloading.cursor = 3;
    downloading.handle(Button::A);
    let mut ready_page = page(Facts::parse(
        manifest,
        "installed: /storage/.cache/compat-debian/x.squashfs\nlayer: 643M\t/x\n",
        ports.clone(),
    ));
    ready_page.cursor = 4;
    let mut question = ready_page.clone();
    question.handle(Button::A);
    let mut ports_end = ready_page.clone();
    ports_end.cursor = ports_end.visible_rows().len() - 1;
    let mut off = missing.clone();
    off.values.insert(Id::Compat, "0".into());
    let mut system = ready();
    system.compat_supported = true;
    system.open(Page::System);
    system.cursor = link(&system);
    let states = [
        ("sistema", &system),
        ("pagina", &missing),
        ("pagina-desligado", &off),
        ("baixando", &downloading),
        ("pronto", &ready_page),
        ("pronto-fim", &ports_end),
        ("liberar", &question),
    ];
    let entry = |name: &str| archr_index::cache::SystemEntry {
        name: name.into(),
        fullname: "Ports".into(),
        game_count: 3,
        dir_mtime: 0,
        source_fingerprint: 0,
    };
    let game = |name: &str| archr_index::Game {
        path: format!("{name}.sh").into(),
        name: name.into(),
        image: None,
        video: None,
        favorite: false,
        last_played: None,
        year: None,
        players: None,
        details: Default::default(),
    };
    let mut data = Ports {
        systems: vec![entry("ports")],
        games: ["Cuphead", "Halo", "Terminal-Launcher"].map(game).to_vec(),
        compat: Default::default(),
    };
    let ttf = sdl2::ttf::init().unwrap();
    let languages =
        std::env::var("ARCHR_SETTINGS_CAPTURE_LANGUAGES").unwrap_or_else(|_| "pt_BR".into());
    for (w, h) in [(640, 480), (1024, 768)] {
        for folder in ["default", "ellegance"] {
            let creator;
            let mut ui = Ui::new(w, h, true).unwrap();
            creator = ui.canvas.texture_creator();
            let theme = Theme::load_over(&themes.join(folder), &default).fitted(w, h);
            ui.theme_dir = Some(themes.join(folder));
            ui.default_theme_dir = Some(themes.join("default"));
            ui.set_motion(crate::motion::Motion::Off);
            ui.configure(&ttf, &creator, &theme, None).unwrap();
            let mut status = crate::status::Status::new(None, Instant::now());
            status.clock = "14:32".into();
            ui.shell.status = Some(status);
            let fresh = || {
                let mut app = crate::state::App::new(10);
                app.set_view(&theme.view(&theme.active_view));
                app.compat = true;
                app.screen = crate::state::Screen::games("ports");
                app.cursor = 2;
                app
            };
            let mut app = fresh();
            for language in languages.split(',') {
                ui.shell.catalog =
                    I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
                let shot = |ui: &mut Ui,
                            app: &crate::state::App,
                            data: &Ports,
                            settings: Option<&Settings>,
                            name: &str| {
                    for _ in 0..2 {
                        ui.snap_animations();
                        ui.draw_with_settings(app, data, &theme, Default::default(), settings)
                            .unwrap();
                    }
                    let pixels = ui
                        .canvas
                        .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                        .unwrap();
                    image::save_buffer(
                        output.join(format!("{folder}-{name}-{language}-{w}x{h}.png")),
                        &pixels,
                        w,
                        h,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                };
                ui.shell.toasts = Default::default();
                app.screen = crate::state::Screen::Systems;
                for (name, state) in states {
                    ui.switches.clear();
                    shot(&mut ui, &app, &data, Some(state), name);
                }
                // The game menu of a port, its switch selected, in each state.
                for (name, value, mark) in [
                    ("menu-auto", "", ""),
                    ("menu-auto-marcado", "", "wanted"),
                    ("menu-debian", "debian", ""),
                    ("menu-nativo", "native", ""),
                ] {
                    data.compat = (value.into(), mark.into());
                    app = fresh();
                    app.handle(Button::Y, &data);
                    let items = app.quick_menu_items(&data);
                    app.cursor = items
                        .iter()
                        .position(|i| *i == crate::state::QuickItem::Compat)
                        .unwrap();
                    shot(&mut ui, &app, &data, None, name);
                }
                // runemu.sh's toasts: the port's name as the title, what
                // happened under it (the port marked, the runtime missing).
                app = fresh();
                let marked = Toast::new(Kind::Info, Category::Errors, "Terminal-Launcher")
                    .detail("Na próxima vez abre com as bibliotecas do Debian");
                let offline = Toast::new(Kind::Error, Category::Network, "Terminal-Launcher")
                    .detail("Precisa baixar o Debian: conecte à internet (63 MB)");
                for (name, toast) in [("toast-marcado", marked), ("toast-sem-rede", offline)] {
                    ui.shell.toasts = Default::default();
                    ui.shell.toasts.prefs.show = [true; 4];
                    ui.shell.toasts.push(toast, Instant::now());
                    shot(&mut ui, &app, &data, None, name);
                }
                ui.shell.toasts = Default::default();
            }
        }
    }
}

/// System › Remote support (Suporte-*) in every state the mockups show,
/// with the chip beside the status pill while a session is open, in the
/// default theme and Ellegance at 640x480 and 1024x768:
/// `ARCHR_REMOTE_CAPTURE_DIR` (languages: `ARCHR_SETTINGS_CAPTURE_LANGUAGES`).
#[test]
#[ignore = "manual capture, ARCHR_REMOTE_CAPTURE_DIR required"]
fn capture_remote() {
    use crate::support::Support;
    let _sdl = crate::SDL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_REMOTE_CAPTURE_DIR").expect("capture directory"),
    );
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let default = Theme::load(&themes.join("default"));
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let session = |text: &str, left: u64| {
        Support::parse(&format!("{text}\nexpires={}", unix + left)).unwrap()
    };
    let waiting = session("state=ready\ncode=K7M42Q\nguests=0", 59 * 60 + 42);
    let joined = session("state=ready\ncode=K7M42Q\nguests=1", 41 * 60 + 8);
    let page = |online: bool, support: Option<&Support>| {
        let mut state = ready();
        state.remote_supported = true;
        state.open(Page::System);
        state.remote_sync(support, online);
        state.cursor = state
            .visible_rows()
            .iter()
            .position(|r| r.id == Id::RemoteLink)
            .unwrap();
        state
    };
    let system = page(true, None);
    let open = |online: bool, support: Option<&Support>| {
        let mut state = page(online, support);
        state.handle(Button::A);
        state
    };
    let idle = open(true, None);
    let mut allow = idle.clone();
    allow.handle(Button::A);
    let mut connecting = allow.clone();
    connecting.handle(Button::A);
    let mut offline = open(false, None);
    offline.handle(Button::A);
    let mut failed = connecting.clone();
    failed.remote_sync(
        Some(&Support::parse("state=error\nreason=relay").unwrap()),
        true,
    );
    let active = open(true, Some(&waiting));
    let connected = open(true, Some(&joined));
    let mut end = connected.clone();
    end.handle(Button::A);
    let states: [(&str, &Settings, Option<&Support>); 10] = [
        ("00-sistema", &system, None),
        ("01-parado", &idle, None),
        ("02-confirmacao", &allow, None),
        ("03-conectando", &connecting, None),
        ("04-ativa-aguardando", &active, Some(&waiting)),
        ("05-ativa-conectado", &connected, Some(&joined)),
        ("05b-encerrar", &end, Some(&joined)),
        ("06-sem-rede", &offline, None),
        ("06b-erro-servidor", &failed, None),
        ("08-sistema-com-sessao", &system, Some(&waiting)),
    ];
    let ttf = sdl2::ttf::init().unwrap();
    let languages =
        std::env::var("ARCHR_SETTINGS_CAPTURE_LANGUAGES").unwrap_or_else(|_| "pt_BR".into());
    for (w, h) in [(640, 480), (1024, 768)] {
        for folder in ["default", "ellegance"] {
            let creator;
            let mut ui = Ui::new(w, h, true).unwrap();
            creator = ui.canvas.texture_creator();
            let theme = Theme::load_over(&themes.join(folder), &default).fitted(w, h);
            ui.theme_dir = Some(themes.join(folder));
            ui.default_theme_dir = Some(themes.join("default"));
            ui.set_motion(crate::motion::Motion::Off);
            ui.configure(&ttf, &creator, &theme, None).unwrap();
            for language in languages.split(',') {
                ui.shell.catalog =
                    I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
                for (name, state, support) in states {
                    let mut status = crate::status::Status::frozen("14:32");
                    status.battery = Some(crate::status::Battery {
                        percent: 87,
                        charging: false,
                    });
                    status.wifi = if state.remote.online {
                        crate::status::Radio::Connected
                    } else {
                        crate::status::Radio::On
                    };
                    status.set_support(support.cloned(), unix);
                    ui.shell.status = Some(status);
                    ui.switches.clear();
                    for _ in 0..2 {
                        ui.canvas.set_draw_color(color(theme.background));
                        ui.canvas.clear();
                        ui.settings_page(state, &theme).unwrap();
                        ui.snap_animations();
                    }
                    let pixels = ui
                        .canvas
                        .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                        .unwrap();
                    image::save_buffer(
                        output.join(format!("{folder}-{name}-{language}-{w}x{h}.png")),
                        &pixels,
                        w,
                        h,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[test]
#[ignore = "manual capture, ARCHR_INTERNAL_WIFI_CAPTURE_DIR required"]
fn capture_internal_wifi() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_INTERNAL_WIFI_CAPTURE_DIR").expect("capture directory"),
    );
    let ttf;
    let creator;
    let mut ui = Ui::new(capture_size().0, capture_size().1, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let theme = Theme::load(&themes.join("default"));
    let theme = Theme::load_over(&themes.join("ellegance"), &theme);
    let theme = theme.fitted(capture_size().0, capture_size().1);
    ui.theme_dir = Some(themes.join("ellegance"));
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    {
        ui.set_motion(crate::motion::Motion::Off);
        let mut status = crate::status::Status::new(None, Instant::now());
        status.clock = "14:32".into();
        status.battery = Some(crate::status::Battery {
            percent: 87,
            charging: false,
        });
        ui.shell.status = Some(status);
    }
    let save = |ui: &mut Ui, name: String| {
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(name),
            &pixels,
            capture_size().0,
            capture_size().1,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
    for (value, name) in [("1", "ligado"), ("0", "desativado")] {
        let mut state = ready();
        state.internal_wifi_available = true;
        state.open(Page::Network);
        state.values.insert(Id::InternalWifi, value.into());
        state.values.insert(Id::Samba, "1".into());
        state.host = "archeros".into();
        state.cursor = state.row_of(Id::InternalWifi);
        ui.shell.status.as_mut().unwrap().wifi = if value == "1" {
            state.networks.push(network("Casa", "psk", 80, true));
            crate::status::Radio::Connected
        } else {
            state.access_ip.clear();
            crate::status::Radio::Off
        };
        ui.switches.clear();
        ui.snap_animations();
        ui.canvas.set_draw_color(color(theme.background));
        ui.canvas.clear();
        ui.settings_page(&state, &theme).unwrap();
        save(
            &mut ui,
            format!("{name}-{}x{}.png", capture_size().0, capture_size().1),
        );
    }
}

/// The idle screen as the mock-up (Inatividade) shows it, at a fixed time.
fn idle_sample(game: Option<std::path::PathBuf>) -> crate::idle::View {
    crate::idle::View {
        fixed: Some(("14:32".into(), "terça-feira, 22 de dezembro".into())),
        now: crate::idle::Now {
            weather: Some(crate::idle::Weather {
                temp: 24,
                sky: "player.weather.wmo_partly".into(),
                city: "São Paulo".into(),
            }),
            playing: Some(crate::idle::Playing {
                title: "Garota de Ipanema".into(),
                artist: "Tom Jobim".into(),
                position: 102.,
                length: Some(303.),
                running: false,
                at: Instant::now(),
            }),
        },
        last: Some(crate::resume::Recent {
            system: "snes".into(),
            name: "Super Mario World".into(),
            picture: game,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Ejecting a card or pendrive (m24) in the shipped theme (Ellegance): the
/// page with the pendrive, the question, the wait, the banner once out and
/// the "in use" question. `ARCHR_EJECT_CAPTURE_DIR`, at `ARCHR_CAPTURE_SIZE`.
#[test]
#[ignore = "manual capture, ARCHR_EJECT_CAPTURE_DIR required"]
fn capture_eject() {
    use crate::settings::storage::{Card, Confirm, Drive, Holder, Removable};
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_EJECT_CAPTURE_DIR").expect("capture directory"),
    );
    let (width, height) = capture_size();
    let ttf;
    let creator;
    let mut ui = Ui::new(width, height, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let theme = Theme::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes/ellegance"),
    )
    .fitted(width, height);
    ui.configure(&ttf, &creator, &theme, None).unwrap();
    ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
    let kingston = Removable {
        usb: true,
        mount: "/var/media/KINGSTON".into(),
        label: "KINGSTON".into(),
        fs: "vfat".into(),
        gb: 16,
    };
    let mut page = ready();
    page.open(Page::Storage);
    page.values.insert(Id::Automount, "1".into());
    page.storage.card = Some(Card {
        name: "settings.card_internal".into(),
        detail: "settings.card_detail|fs=ext4|used=@3.4 GB|total=@15.6 GB".into(),
        percent: 21,
    });
    page.storage.second = Some(Card {
        name: "settings.card_external|label=ROMS".into(),
        detail: "settings.card_detail|fs=exfat|used=@41.2 GB|total=@119 GB".into(),
        percent: 35,
    });
    page.storage.usb = vec![Drive {
        drive: kingston.clone(),
        card: Card {
            name: kingston.name(),
            detail: "settings.card_detail|fs=vfat|used=@3.2 GB|total=@14.9 GB".into(),
            percent: 21,
        },
    }];
    page.cursor = 2;
    let mut question = page.clone();
    question.storage.confirm = Some(Confirm::Eject(kingston.clone()));
    let mut working = page.clone();
    working.storage.working = Some("settings.ejecting_usb");
    let mut busy = page.clone();
    busy.storage.confirm = Some(Confirm::Busy {
        usb: true,
        holder: Holder::Player,
    });
    let mut done = page.clone();
    done.storage.usb.clear();
    done.storage.working = Some("settings.ejecting_usb");
    done.eject_done(kingston, Ok(()), false);
    for (name, state) in [
        ("m24-storage", page),
        ("m24b-question", question),
        ("m24c-working", working),
        ("m24d-done", done),
        ("m24e-busy", busy),
    ] {
        ui.frame.now = ui.born + Duration::from_millis(480);
        for _ in 0..2 {
            ui.canvas.set_draw_color(color(theme.background));
            ui.canvas.clear();
            ui.settings_page(&state, &theme).unwrap();
            ui.snap_animations();
        }
        let pixels = ui
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
            .unwrap();
        image::save_buffer(
            output.join(format!("{name}-{width}x{height}.png")),
            &pixels,
            width,
            height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

/// Module pages from JSON scenes (`ARCHR_MODULE_SCENES`, a folder): the
/// manifest's rows with their texts and what the module's `ui.update` left,
/// drawn in both themes, to compare a module with its approved mock-ups.
#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR and ARCHR_MODULE_SCENES required"]
fn capture_module_scenes() {
    use crate::modules::{
        Item, Module, Page as ModPage, Row as ModRow, RowKind, RowState, Tone, View,
    };
    use serde_json::Value as Json;
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let dir = |name: &str| std::path::PathBuf::from(std::env::var_os(name).expect(name));
    let (output, scenes) = (
        dir("ARCHR_SETTINGS_CAPTURE_DIR"),
        dir("ARCHR_MODULE_SCENES"),
    );
    let text = |v: &Json| v.as_str().unwrap_or("").to_owned();
    let some = |v: &Json| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let texts = |v: &Json| -> Vec<String> {
        v.as_array()
            .map_or(Vec::new(), |a| a.iter().map(text).collect())
    };
    let tone = |v: &Json| Tone::parse(v.as_str().unwrap_or(""));
    let id = || "module".to_owned();
    let mut shots = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(scenes)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    for file in files {
        let scene: Json = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let hint = |r: &Json, a: &str, l: &str| some(&r[a]).map(|action| (action, text(&r[l])));
        let row = |r: &Json| ModRow {
            label: text(&r["label"]),
            subtitle: some(&r["subtitle"]),
            section: some(&r["section"]),
            default: String::new(),
            kind: match r["type"].as_str().unwrap() {
                "stats" => RowKind::Stats { id: text(&r["id"]) },
                "value" => RowKind::Value {
                    key: text(&r["key"]),
                    choices: texts(&r["choices"]),
                    labels: Vec::new(),
                    action: hint(r, "action", "action_label"),
                    alt: hint(r, "alt_action", "alt_label"),
                },
                "action" => RowKind::Action {
                    action: text(&r["action"]),
                    confirm: some(&r["confirm"]),
                    icon: None,
                },
                "progress" => RowKind::Progress { id: text(&r["id"]) },
                "page" => RowKind::Page {
                    page: r["page_n"].as_u64().unwrap() as u8,
                },
                "list" => RowKind::List {
                    id: text(&r["id"]),
                    open: None,
                    alt: None,
                },
                other => panic!("row type {other}"),
            },
        };
        let mut module = Module {
            id: id(),
            name: text(&scene["name"]),
            enabled: true,
            granted: true,
            ..Module::default()
        };
        for page in scene["pages"].as_array().unwrap() {
            module.pages.push(ModPage {
                id: text(&page["id"]),
                title: text(&page["title"]),
                detail: false,
                hint: some(&page["hint"]),
                aside: page["aside"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| (text(&a[0]), text(&a[1])))
                    .collect(),
                aside_note: some(&page["aside_note"]),
                rows: page["rows"].as_array().unwrap().iter().map(row).collect(),
            });
        }
        let mut view = View::default();
        for (name, state) in scene["state"].as_object().unwrap() {
            let target = (id(), format!("row:{name}"));
            if state["hidden"] == true {
                view.hidden.insert(target.clone());
            }
            if let Some(items) = state["items"].as_array() {
                let items = items.iter().map(|i| Item {
                    id: text(&i["id"]),
                    title: text(&i["title"]),
                    subtitle: text(&i["subtitle"]),
                    value: text(&i["value"]),
                    action: some(&i["action"]),
                    tone: tone(&i["tone"]),
                    progress: i["progress"].as_u64().map(|p| p as u8),
                    ..Item::default()
                });
                view.items.insert(target.clone(), items.collect());
            }
            if let Some(progress) = state["progress"].as_u64() {
                view.progress.insert(target.clone(), progress as u8);
                view.values.insert(target, text(&state["value"]));
            } else if let Some(value) = some(&state["value"]) {
                module.settings.insert(name.clone(), value);
            }
            let choices = state["choices"]
                .is_array()
                .then(|| (texts(&state["choices"]), texts(&state["labels"])));
            let state = RowState {
                choices,
                badge: text(&state["badge"]),
                tone: tone(&state["tone"]),
                subtitle: some(&state["subtitle"]),
            };
            view.rows.insert((id(), name.clone()), state);
        }
        view.modules.push(module);
        let mut state = ready();
        state.set_modules(std::sync::Arc::new(view));
        state.open_module_page("module", scene["page"].as_u64().unwrap() as u8);
        // The row in focus, by what it is called or, for a list, its first
        // item.
        let focus = text(&scene["focus"]);
        let page = &scene["pages"][scene["page"].as_u64().unwrap() as usize];
        let n = page["rows"]
            .as_array()
            .unwrap()
            .iter()
            .position(|r| {
                [&r["key"], &r["id"], &r["action"]]
                    .iter()
                    .any(|v| **v == focus)
            })
            .unwrap() as u8;
        state.cursor = state
            .visible_rows()
            .iter()
            .position(|r| matches!(r.id, Id::ModuleRow(i) | Id::ModuleItem(i, 0) if i == n))
            .unwrap();
        if scene["press"] == 1 {
            state.handle(Button::A);
        }
        shots.push((
            file.file_stem().unwrap().to_string_lossy().into_owned(),
            state,
        ));
    }
    let ttf;
    let creator;
    let (width, height) = capture_size();
    let mut ui = Ui::new(width, height, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    for folder in ["default", "ellegance"] {
        let default = themes.join("default");
        let theme = Theme::load_over(&themes.join(folder), &Theme::load(&default));
        let theme = theme.fitted(width, height);
        ui.theme_dir = Some(themes.join(folder));
        ui.default_theme_dir = Some(default);
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        ui.shell.catalog = I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
        for (name, state) in &shots {
            for _ in 0..3 {
                ui.snap_animations();
                ui.canvas.set_draw_color(color(theme.background));
                ui.canvas.clear();
                ui.settings_page(state, &theme).unwrap();
                ui.tick();
            }
            let pixels = ui
                .canvas
                .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                .unwrap();
            let file = output.join(format!("{name}-{folder}.png"));
            image::save_buffer(file, &pixels, width, height, image::ColorType::Rgba8).unwrap();
        }
    }
}

/// Sound and screen › Refresh rate: the row, its list, the question and the
/// rate kept, as the approved mockups show them (an R36S clone's panel).
#[test]
#[ignore = "manual capture, ARCHR_SETTINGS_CAPTURE_DIR required"]
fn capture_refresh_rate() {
    use crate::settings::refresh::{Action, Rates};
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let output = std::path::PathBuf::from(
        std::env::var_os("ARCHR_SETTINGS_CAPTURE_DIR").expect("capture directory"),
    );
    let (ttf, creator);
    let (width, height) = capture_size();
    let mut ui = Ui::new(width, height, true).unwrap();
    ttf = sdl2::ttf::init().unwrap();
    creator = ui.canvas.texture_creator();
    let themes = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let screen = || {
        let mut state = ready();
        state.refresh.rates = Rates::parse(
            "58.5 preferred current\n120\n90\n75.47\n60.099\n60\n59.94\n59.728\n57.5\n50\n",
        );
        state.open(Page::Sound);
        state.cursor = state.row_of(Id::RefreshRate);
        state
    };
    let mut list = screen();
    list.handle(Button::A);
    let now = std::time::Instant::now();
    let asked = || {
        let mut state = screen();
        state.refresh_try("60");
        state.refresh_done(Action::Try("60".into()), Ok(()), now);
        state.refresh_tick(now + std::time::Duration::from_millis(2500));
        state
    };
    let mut kept = asked();
    kept.handle(Button::A);
    kept.refresh_done(Action::Keep, Ok(()), now);
    let shots = [
        ("1-row", screen()),
        ("2-list", list),
        ("3-question", asked()),
        ("4-kept", kept),
    ];
    for folder in ["default", "ellegance"] {
        let default = themes.join("default");
        let theme =
            Theme::load_over(&themes.join(folder), &Theme::load(&default)).fitted(width, height);
        ui.theme_dir = Some(themes.join(folder));
        ui.default_theme_dir = Some(default);
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        for language in ["pt_BR", "en", "es", "de", "ru", "zh_CN"] {
            ui.shell.catalog =
                I18n::load(std::path::Path::new("/nonexistent"), Some(language), None);
            let mut status = crate::status::Status::frozen("14:32");
            status.battery = Some(crate::status::Battery {
                percent: 87,
                charging: false,
            });
            status.wifi = crate::status::Radio::Connected;
            ui.set_status(status);
            for (name, state) in &shots {
                for _ in 0..3 {
                    ui.snap_animations();
                    ui.canvas.set_draw_color(color(theme.background));
                    ui.canvas.clear();
                    ui.settings_page(state, &theme).unwrap();
                    ui.tick();
                }
                let pixels = ui
                    .canvas
                    .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                    .unwrap();
                image::save_buffer(
                    output.join(format!("{name}-{folder}-{language}.png")),
                    &pixels,
                    width,
                    height,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
    }
}
