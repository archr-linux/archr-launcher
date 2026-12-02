//! Ports-panfrost: PortMaster ports that need desktop OpenGL run only on
//! panfrost (Mesa); libmali has OpenGL ES alone. Read at a port's launch,
//! never during the library scan. Vulkan, which the Games page's renderer
//! row asks for, comes from PanVK on panfrost or from libmali-next.
use std::{fs, io::Read, path::Path};

/// Where the kernel lists the devices bound to panfrost (`ff400000.gpu`).
pub const BOUND: &str = "/sys/bus/platform/drivers/panfrost";

/// Whether panfrost drives the GPU now: `bound` holds a `*.gpu` device.
/// The configured driver only takes effect after a restart.
pub fn active(bound: &Path) -> bool {
    fs::read_dir(bound).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().ends_with(".gpu"))
    })
}

/// Where the kernel keeps mali_kbase while it is loaded.
pub const MALI_MODULE: &str = "/sys/module/mali_kbase";
/// The libmali-next Vulkan driver and the WSI layer that gives it Wayland
/// surfaces; an older libmali has neither.
pub const MALI_ICD: &str = "/usr/share/vulkan/icd.d/mali.json";
pub const MALI_WSI: &str =
    "/usr/share/vulkan/implicit_layer.d/VkLayer_window_system_integration.json";

/// libmali-next's Vulkan driver: present whichever GPU driver runs now.
pub const MALI_VULKAN: &str = "/usr/lib/mali/libMaliVulkan.so.1";

/// Whether the GPU driver in use has Vulkan: PanVK with panfrost bound, or
/// libmali-next with mali_kbase loaded. `at` maps a system path (tests).
pub fn vulkan(at: impl Fn(&str) -> std::path::PathBuf) -> bool {
    let present = |p: &str| fs::metadata(at(p)).is_ok_and(|m| m.len() > 0);
    active(&at(BOUND)) || (at(MALI_MODULE).is_dir() && present(MALI_ICD) && present(MALI_WSI))
}

/// Arch R's PortMaster packages that need panfrost, one per line.
pub const LIST: &str = "/usr/share/archr/portmaster/panfrost.txt";

/// Ports-libmali: the packages that run only on libmali, one per line
/// (built for gl4es on OpenGL ES, which fails on panfrost).
pub const LIBMALI: &str = "/usr/share/archr/portmaster/libmali.txt";

/// Whether the port `script` needs libmali: its package is on `list`.
pub fn needs_libmali(script: &Path, list: &Path) -> bool {
    let mut head = Vec::new();
    if fs::File::open(script)
        .and_then(|file| file.take(4096).read_to_end(&mut head))
        .is_err()
    {
        return false;
    }
    package(&String::from_utf8_lossy(&head))
        .is_some_and(|package| listed(&fs::read_to_string(list).unwrap_or_default(), package))
}

/// Whether the port `script` needs panfrost: its package is on `list`, or
/// its PortMaster `port.json` requires OpenGL. A script without the
/// PortMaster header never does.
pub fn needed(script: &Path, list: &Path) -> bool {
    let mut head = Vec::new();
    if fs::File::open(script)
        .and_then(|file| file.take(4096).read_to_end(&mut head))
        .is_err()
    {
        return false;
    }
    let head = String::from_utf8_lossy(&head);
    let Some(package) = package(&head) else {
        return false;
    };
    if listed(&fs::read_to_string(list).unwrap_or_default(), package) {
        return true;
    }
    // PortMaster installs `<folder>/port.json` next to the script; the first
    // one naming the package answers.
    let Some(entries) = script.parent().and_then(|dir| fs::read_dir(dir).ok()) else {
        return false;
    };
    entries
        .flatten()
        .filter_map(|entry| fs::read_to_string(entry.path().join("port.json")).ok())
        .find_map(|json| opengl(&json, package))
        .unwrap_or(false)
}

/// `bugdom.zip` of `# PORTMASTER: bugdom.zip, Bugdom.sh`, in the first lines.
fn package(head: &str) -> Option<&str> {
    head.lines()
        .take(10)
        .find_map(|line| {
            line.strip_prefix('#')?
                .trim_start()
                .strip_prefix("PORTMASTER:")
        })
        .and_then(|rest| rest.split(',').next())
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

/// The list's names, `#` starting a comment.
fn listed(list: &str, package: &str) -> bool {
    list.lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .any(|name| name.eq_ignore_ascii_case(package))
}

/// For the port.json of `package`, whether it requires OpenGL; None for
/// another port's or an unreadable one.
fn opengl(json: &str, package: &str) -> Option<bool> {
    let port: serde_json::Value = serde_json::from_str(json).ok()?;
    port["name"]
        .as_str()
        .filter(|name| name.eq_ignore_ascii_case(package))?;
    let reqs = port["attr"]["reqs"].as_array();
    Some(reqs.is_some_and(|reqs| {
        reqs.iter().any(|req| {
            req.as_str()
                .is_some_and(|r| r.eq_ignore_ascii_case("opengl"))
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "#!/bin/bash\n# PORTMASTER: bugdom.zip, Bugdom.sh\n\nexec true\n";

    #[test]
    fn the_header_names_the_package() {
        assert_eq!(package(SCRIPT), Some("bugdom.zip"));
        assert_eq!(package("#!/bin/bash\n#PORTMASTER: A.zip\n"), Some("A.zip"));
        assert_eq!(package("#!/bin/bash\nexec true\n"), None);
        assert_eq!(package("# PORTMASTER: , A.sh\n"), None);
        let late = format!("{}# PORTMASTER: late.zip, Late.sh\n", "#\n".repeat(10));
        assert_eq!(package(&late), None, "only the first lines");
    }
    #[test]
    fn the_list_has_one_name_per_line_and_comments() {
        let list = "# needs desktop GL\nBZFlag.zip\n  Bugdom.zip  # crashes in libmali\n";
        assert!(listed(list, "bugdom.zip"));
        assert!(listed(list, "BZFlag.zip"));
        assert!(!listed(list, "needs"));
        assert!(!listed("", "bugdom.zip"));
    }
    #[test]
    fn port_json_requires_opengl_for_its_own_package() {
        let json = r#"{"name": "bugdom.zip", "items": ["Bugdom.sh", "bugdom"],
            "attr": {"reqs": ["OpenGL", "power"]}}"#;
        assert_eq!(opengl(json, "bugdom.zip"), Some(true));
        assert_eq!(opengl(json, "Other.zip"), None);
        let plain = r#"{"name": "A.zip", "attr": {"reqs": []}}"#;
        assert_eq!(opengl(plain, "A.zip"), Some(false));
        assert_eq!(opengl(r#"{"name": "A.zip"}"#, "A.zip"), Some(false));
        assert_eq!(opengl("not json", "A.zip"), None);
    }
    #[test]
    fn libmali_is_needed_only_by_a_listed_package() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("Billy Frontier.sh");
        let list = dir.path().join("libmali.txt");
        assert!(!needs_libmali(&script, &list), "no script");
        fs::write(
            &script,
            "#!/bin/bash\n# PORTMASTER: billyfrontier.zip, Billy Frontier.sh\n",
        )
        .unwrap();
        assert!(!needs_libmali(&script, &list), "no list");
        fs::write(&list, "# gl4es on GLES\nBillyFrontier.zip\n").unwrap();
        assert!(needs_libmali(&script, &list));
        fs::write(&list, "a7xpg.zip\n").unwrap();
        assert!(!needs_libmali(&script, &list), "another package");
    }
    #[test]
    fn panfrost_is_active_with_a_bound_gpu() {
        let dir = tempfile::tempdir().unwrap();
        let bound = dir.path().join("panfrost");
        assert!(!active(&bound), "no driver directory");
        fs::create_dir_all(bound.join("module")).unwrap();
        fs::write(bound.join("bind"), "").unwrap();
        assert!(!active(&bound), "driver loaded, no GPU bound");
        fs::create_dir_all(bound.join("ff400000.gpu")).unwrap();
        assert!(active(&bound));
    }
    #[test]
    fn launch_reads_the_script_the_list_and_the_ports_folders() {
        let dir = tempfile::tempdir().unwrap();
        let ports = dir.path().join("ports");
        fs::create_dir_all(ports.join("bugdom")).unwrap();
        fs::create_dir_all(ports.join("other")).unwrap();
        let script = ports.join("Bugdom.sh");
        let list = dir.path().join("panfrost.txt");
        assert!(!needed(&script, &list), "no script");
        fs::write(&script, SCRIPT).unwrap();
        assert!(!needed(&script, &list), "no list, no port.json");
        fs::write(&list, "Bugdom.zip\n").unwrap();
        assert!(needed(&script, &list), "listed");
        fs::remove_file(&list).unwrap();
        fs::write(
            ports.join("other/port.json"),
            r#"{"name": "Other.zip", "attr": {"reqs": ["opengl"]}}"#,
        )
        .unwrap();
        assert!(!needed(&script, &list), "another port's requirement");
        fs::write(
            ports.join("bugdom/port.json"),
            r#"{"name": "bugdom.zip", "attr": {"reqs": ["opengl"]}}"#,
        )
        .unwrap();
        assert!(needed(&script, &list), "its own port.json");
        let plain = ports.join("Plain.sh");
        fs::write(&plain, "#!/bin/bash\nexec true\n").unwrap();
        fs::write(&list, "Bugdom.zip\n").unwrap();
        assert!(!needed(&plain, &list), "no header, never");
    }
}
