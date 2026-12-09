use archr_playerd::gpu::{detect, hwdec_for, GpuDriver};
use std::path::PathBuf;

fn sys(name: &str, panfrost: bool) -> PathBuf {
    let d = std::env::temp_dir().join(format!("archr-gpu-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("module/mali_kbase")).unwrap();
    if panfrost {
        std::fs::create_dir_all(d.join("module/panfrost")).unwrap();
    }
    d
}

const RK3326: &str = "gameconsole,soysauce\0gameconsole,r36s\0rockchip,rk3326\0";
const RK3562: &str = "aislpc,rg43v-pro\0rockchip,rk3562\0";

#[test]
fn panfrost_module_means_panfrost() {
    assert_eq!(detect(&sys("pan", true), RK3326), GpuDriver::Panfrost);
    assert_eq!(
        detect(&sys("mali", false), RK3326),
        GpuDriver::LibmaliRk3326
    );
}

#[test]
fn rk3562_compatible_means_rk3562() {
    assert_eq!(detect(&sys("rk3562", false), RK3562), GpuDriver::Rk3562);
}

#[test]
fn hwdec_values_match_spike_doc() {
    let doc = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/arch-player/spike-video.md"),
    )
    .unwrap();
    let value = |key: &str| {
        doc.lines()
            .find_map(|l| l.strip_prefix(&format!("hwdec.{key} = ")))
            .unwrap_or_else(|| panic!("hwdec.{key} missing in spike-video.md"))
            .trim()
            .to_string()
    };
    assert_eq!(hwdec_for(GpuDriver::LibmaliRk3326), value("libmali"));
    assert_eq!(hwdec_for(GpuDriver::Panfrost), value("panfrost"));
    assert_eq!(hwdec_for(GpuDriver::Rk3562), value("rk3562"));
}
