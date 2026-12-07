//! Vibration and stick LEDs: archr-rumble and archr-stick-leds read their
//! system.cfg keys on `apply`. `supported` runs once per launcher; a missing
//! tool or a failing answer keeps both pages away (R36S, PC). npu-upscale
//! names the systems with AI upscaling the same way.
//! The power and battery LEDs (Battery and power): archr-leds saves and
//! applies each value itself; `archr-leds caps`, once per launcher, says
//! which rows the console shows (none without the tool).
use super::{Backend, Paths};
use archr_config::SystemCfg;
use archr_ui::settings::{Id, LedCaps, Settings};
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

impl Backend {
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
}
