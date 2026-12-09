//! Which GPU driver runs, and the hwdec value measured best for it
//! (docs/arch-player/spike-video.md, "Path B with an overlay").

use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpuDriver {
    /// RK3326 with Mesa panfrost.
    Panfrost,
    /// RK3326 with the Mali blob.
    LibmaliRk3326,
    Rk3562,
}

/// `sys` is /sys; `dt_compatible` is /proc/device-tree/compatible.
pub fn detect(sys: &Path, dt_compatible: &str) -> GpuDriver {
    if dt_compatible
        .split('\0')
        .any(|c| c.trim() == "rockchip,rk3562")
    {
        GpuDriver::Rk3562
    } else if sys.join("module/panfrost").exists() {
        GpuDriver::Panfrost
    } else {
        GpuDriver::LibmaliRk3326
    }
}

pub fn hwdec_for(driver: GpuDriver) -> &'static str {
    match driver {
        GpuDriver::Panfrost => HWDEC_PANFROST,
        GpuDriver::LibmaliRk3326 => HWDEC_LIBMALI,
        GpuDriver::Rk3562 => HWDEC_RK3562,
    }
}

// docs/arch-player/spike-video.md, "Path B with an overlay" (08/12/2026).
const HWDEC_LIBMALI: &str = "no";
const HWDEC_PANFROST: &str = "auto-safe";
const HWDEC_RK3562: &str = "auto-safe";
