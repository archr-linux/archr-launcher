//! Vibration and stick LEDs: archr-rumble and archr-stick-leds read their
//! system.cfg keys on `apply`. `supported` runs once per launcher; a missing
//! tool or a failing answer keeps both pages away (R36S, PC). npu-upscale
//! names the systems with AI upscaling the same way.
//! The power and battery LEDs (Battery and power): archr-leds saves and
//! applies each value itself; `archr-leds caps`, once per launcher, says
//! which rows the console shows (none without the tool).
use super::{Backend, Paths};
use archr_config::SystemCfg;
use archr_ui::settings::{
    refresh::{self, Rates},
    Id, LedCaps, Settings,
};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(5);
const NPU_TIMEOUT: Duration = Duration::from_secs(2);

/// The tool that owns a row's key.
fn owner(id: Id) -> Option<&'static str> {
    match id {
        Id::Rumble | Id::RumbleStrength | Id::RumbleTest => Some("archr-rumble"),
        Id::LedsMode | Id::LedsColor | Id::LedsBrightness => Some("archr-stick-leds"),
        _ => None,
    }
}

/// Systems with AI upscaling on the NPU, asked once per launcher run: none
/// unless `npu-upscale supported` succeeds (AISLPC RK3562 today).
pub fn npu_systems(paths: &Paths) -> Vec<String> {
    let backend = Backend::new(paths.clone());
    let ask = |what| backend.command_with_timeout("npu-upscale", &[what], NPU_TIMEOUT);
    if ask("supported").is_err() {
        return Vec::new();
    }
    ask("systems")
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The output scale, asked once per launcher run: None unless
/// `archr-output-scale systems` succeeds (a screen big enough to halve);
/// else the systems that start at half.
pub fn output_scale_systems(paths: &Paths) -> Option<Vec<String>> {
    let backend = Backend::new(paths.clone());
    let out = backend
        .command_with_timeout("archr-output-scale", &["systems"], NPU_TIMEOUT)
        .ok()?;
    Some(
        out.lines()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// The screen's refresh rates, asked once per launcher run.
pub fn refresh_rates(paths: &Paths) -> Rates {
    Backend::new(paths.clone())
        .command_with_timeout("archr-refresh-rate", &["list"], NPU_TIMEOUT)
        .map(|out| Rates::parse(&out))
        .unwrap_or_default()
}

impl Backend {
    /// `archr-refresh-rate`: it checks the rate again and goes back by
    /// itself unless the answer comes in time.
    pub(super) fn refresh(&self, action: &refresh::Action) -> Result<(), String> {
        let args: &[&str] = match action {
            refresh::Action::Try(rate) => &["try", rate],
            refresh::Action::Keep => &["keep"],
            refresh::Action::Undo => &["undo"],
        };
        self.command("archr-refresh-rate", args)
            .map(|_| ())
            .map_err(|_| "error.operation".into())
    }
    /// `archr-battery-reset --available | --charging | --run`: its exit
    /// code. `--run` turns the console off when it succeeds.
    pub(super) fn battery(
        &self,
        action: archr_ui::settings::battery::Action,
    ) -> Result<i32, String> {
        use archr_ui::settings::battery::{Action, TOOL};
        let time = match action {
            Action::Run => Duration::from_secs(60),
            _ => TIMEOUT,
        };
        let mut command = self.tool(TOOL);
        command.arg(action.arg());
        let output = crate::process::capture_with_input(
            &mut command,
            None,
            time,
            &std::sync::atomic::AtomicBool::new(false),
            64 * 1024,
        )
        .map_err(|e| format!("{TOOL}: {e}"))?;
        match output.status.code() {
            Some(code) => {
                if code != 0 && action == Action::Run {
                    log::warn!(
                        "{TOOL} --run: {}; {}",
                        output.status,
                        String::from_utf8_lossy(&output.stderr).trim()
                    );
                }
                Ok(code)
            }
            None => Err(format!("{TOOL}: {}", output.status)),
        }
    }
    pub(super) fn load_hardware(&self, cfg: &SystemCfg, state: &mut Settings) {
        let supported = |name| {
            self.command_with_timeout(name, &["supported"], TIMEOUT)
                .is_ok()
        };
        (state.rumble_supported, state.leds_supported) = *self
            .hardware
            .get_or_init(|| (supported("archr-rumble"), supported("archr-stick-leds")));
        state.power_leds = *self.power_leds.get_or_init(|| {
            self.command_with_timeout("archr-leds", &["caps"], TIMEOUT)
                .map(|text| LedCaps::parse(&text))
                .unwrap_or_default()
        });
        state.values.insert(
            Id::PowerLed,
            power_led(cfg.get_setting("powerled.disabled", None, None)),
        );
    }
    /// archr-leds saves the LED rows' keys and applies them.
    fn apply_power_leds(&self, id: Id, value: &str) -> Option<Result<String, String>> {
        let (what, arg) = match (id, value) {
            (Id::PowerLed, "1") => ("power", "on"),
            (Id::PowerLed, "0") => ("power", "off"),
            (Id::BatteryLed, "1") => ("blink", "on"),
            (Id::BatteryLed, "0") => ("blink", "off"),
            (Id::PowerLedColor, "green" | "red") => ("color", value),
            (Id::PowerLed | Id::BatteryLed | Id::PowerLedColor, _) => {
                return Some(Err("Invalid setting value".into()))
            }
            _ => return None,
        };
        Some(
            self.command_with_timeout("archr-leds", &[what, arg], TIMEOUT)
                .map(|_| value.to_owned())
                .map_err(|error| {
                    log::warn!("archr-leds {what} {arg} failed: {error}");
                    "controls.apply_failed".to_owned()
                }),
        )
    }
    pub(super) fn apply_hardware(&self, id: Id, value: &str) -> Option<Result<String, String>> {
        if let Some(result) = self.apply_power_leds(id, value) {
            return Some(result);
        }
        let name = owner(id)?;
        if id == Id::RumbleTest {
            return Some(
                self.command_with_timeout(name, &["test"], TIMEOUT)
                    .map(|_| String::new())
                    .map_err(|error| {
                        log::warn!("Vibration test failed: {error}");
                        "rumble.test_failed".to_owned()
                    }),
            );
        }
        let valid = match id {
            Id::RumbleStrength => value.parse::<u8>().is_ok_and(|n| n <= 100),
            _ => id.choices().contains(&value),
        };
        if !valid {
            return Some(Err("Invalid setting value".into()));
        }
        let old = match self.cfg() {
            Ok(cfg) => cfg.get_setting(id.key(), None, None),
            Err(error) => return Some(Err(error)),
        };
        if let Err(error) = self.save(id, value) {
            return Some(Err(error));
        }
        // What is saved is what the console does: a failed apply puts back
        // the value it had.
        Some(match self.command_with_timeout(name, &["apply"], TIMEOUT) {
            Ok(_) => Ok(value.into()),
            Err(error) => {
                log::warn!("{name} apply failed: {error}");
                let restored = self.save(id, old.as_deref().unwrap_or(id.default_value()));
                if let Err(error) = restored {
                    log::warn!("Cannot restore {}: {error}", id.key());
                }
                Err("controls.apply_failed".into())
            }
        })
    }
}

/// The power LED row: lit ("1") unless powerled.disabled is 1.
fn power_led(disabled: Option<String>) -> String {
    if disabled.as_deref().map(str::trim) == Some("1") {
        "0".into()
    } else {
        "1".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_power_led_row_reads_powerled_disabled_the_other_way_round() {
        assert_eq!(power_led(None), "1");
        assert_eq!(power_led(Some("0".into())), "1");
        assert_eq!(power_led(Some("1".into())), "0");
        assert_eq!(power_led(Some(String::new())), "1");
    }

    mod battery_reset {
        use super::super::*;
        use archr_ui::settings::battery::{Action, TOOL};
        use archr_ui::settings::{Effect, Page};
        use archr_ui::state::Button;
        use std::{fs, os::unix::fs::PermissionsExt};

        /// A fake tool that writes each argument it gets to `calls` and
        /// exits with the code `codes/<argument>` holds (1 without one).
        fn fake(codes: &[(&str, i32)]) -> (tempfile::TempDir, Backend) {
            let root = tempfile::tempdir().unwrap();
            let bin = root.path().join("usr/bin");
            fs::create_dir_all(&bin).unwrap();
            fs::create_dir_all(root.path().join("codes")).unwrap();
            for (arg, code) in codes {
                fs::write(root.path().join("codes").join(arg), code.to_string()).unwrap();
            }
            let tool = bin.join(TOOL);
            fs::write(
                &tool,
                "#!/bin/sh\nR=\"$ARCHR_LAUNCHER_ROOT\"\necho \"$1\" >>\"$R/calls\"\n\
                 [ -f \"$R/codes/$1\" ] || exit 1\nread code <\"$R/codes/$1\"\nexit $code\n",
            )
            .unwrap();
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
            let backend = Backend::new(Paths::new(Some(root.path().to_owned())));
            (root, backend)
        }
        fn calls(root: &tempfile::TempDir) -> Vec<String> {
            fs::read_to_string(root.path().join("calls"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }
        /// The page opened, its look answered by the tool, as the runtime does.
        fn opened(backend: &Backend) -> Settings {
            let mut state = Settings::default();
            state.loading = false;
            state.open(Page::Power);
            assert!(state.battery_wants_look());
            state.battery.looking = true;
            let code = backend.battery(Action::Available);
            state.battery_done(Action::Available, code);
            state
        }
        /// A press; an effect for the tool is run and answered.
        fn press(state: &mut Settings, backend: &Backend, button: Button) {
            if let Effect::Battery(action) = state.handle(button) {
                let code = backend.battery(action);
                state.battery_done(action, code);
            }
        }
        fn to_row(state: &mut Settings) {
            state.cursor = state
                .visible_rows()
                .iter()
                .position(|r| r.id == Id::BatteryReset)
                .expect("the row");
        }

        #[test]
        fn hidden_when_available_fails() {
            let (root, backend) = fake(&[("--available", 3)]);
            let state = opened(&backend);
            assert!(!state
                .visible_rows()
                .iter()
                .any(|r| r.id == Id::BatteryReset));
            assert_eq!(calls(&root), ["--available"]);
            // No tool at all (an older system package): hidden too.
            let empty = tempfile::tempdir().unwrap();
            let missing = Backend::new(Paths::new(Some(empty.path().to_owned())));
            let state = opened(&missing);
            assert!(!state
                .visible_rows()
                .iter()
                .any(|r| r.id == Id::BatteryReset));
        }

        #[test]
        fn charging_shows_the_notice_and_never_runs() {
            let (root, backend) = fake(&[("--available", 0), ("--charging", 0), ("--run", 0)]);
            let mut state = opened(&backend);
            to_row(&mut state);
            press(&mut state, &backend, Button::A);
            let (question, _, _) = state.dialog(&archr_ui::i18n::I18n::default()).unwrap();
            assert_eq!(
                question,
                archr_ui::i18n::I18n::default().text("power.reset_unplug")
            );
            for button in [Button::R, Button::A, Button::A, Button::B] {
                press(&mut state, &backend, button);
            }
            assert!(
                !calls(&root).iter().any(|c| c == "--run"),
                "{:?}",
                calls(&root)
            );
        }

        #[test]
        fn confirm_runs_exactly_once_and_cancel_runs_nothing() {
            let (root, backend) = fake(&[("--available", 0), ("--charging", 1), ("--run", 0)]);
            let mut state = opened(&backend);
            to_row(&mut state);
            // Cancel in focus: A, then B, call nothing past --charging.
            press(&mut state, &backend, Button::A);
            press(&mut state, &backend, Button::A);
            press(&mut state, &backend, Button::A);
            press(&mut state, &backend, Button::B);
            assert_eq!(calls(&root), ["--available", "--charging", "--charging"]);
            // To Reset, A: --run once; the console turns off meanwhile.
            press(&mut state, &backend, Button::A);
            press(&mut state, &backend, Button::R);
            press(&mut state, &backend, Button::A);
            for button in [Button::A, Button::A, Button::B] {
                press(&mut state, &backend, button);
            }
            let runs = calls(&root).iter().filter(|c| *c == "--run").count();
            assert_eq!(runs, 1, "{:?}", calls(&root));
            let (question, _, hints) = state.dialog(&archr_ui::i18n::I18n::default()).unwrap();
            let off = archr_ui::i18n::I18n::default().text("power.reset_off");
            assert_eq!((question, hints), (off, None));
        }

        #[test]
        fn run_refused_with_a_charger_says_unplug_and_other_codes_fail() {
            let (_root, backend) = fake(&[("--available", 0), ("--charging", 1), ("--run", 2)]);
            let mut state = opened(&backend);
            to_row(&mut state);
            for button in [Button::A, Button::R, Button::A] {
                press(&mut state, &backend, button);
            }
            let (question, _, _) = state.dialog(&archr_ui::i18n::I18n::default()).unwrap();
            assert_eq!(
                question,
                archr_ui::i18n::I18n::default().text("power.reset_unplug")
            );
            let (_root, backend) = fake(&[("--available", 0), ("--charging", 1), ("--run", 7)]);
            let mut state = opened(&backend);
            to_row(&mut state);
            for button in [Button::A, Button::R, Button::A] {
                press(&mut state, &backend, button);
            }
            assert!(state.dialog(&archr_ui::i18n::I18n::default()).is_none());
            assert_eq!(
                state.error.as_ref().map(|e| e.1.as_str()),
                Some("power.reset_failed|code=7")
            );
        }
    }
}
