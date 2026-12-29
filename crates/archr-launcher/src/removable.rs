//! What can be ejected now: the second card (automount, at
//! /storage/games-external) and the pendrives udevil mounted at
//! /var/media/<label>, read from /proc/mounts, /dev/disk/by-label and the
//! disks' sizes in /sys. Small files only, no statvfs: the START menu reads
//! this on the draw thread while it is open. archr-eject does the ejecting.
use crate::paths::Paths;
use archr_ui::settings::storage::{Removable, EXTERNAL};
use std::{fs, path::Path};

/// Where udevil mounts a pendrive, one folder each.
pub const MEDIA: &str = "/var/media";

/// (device, mount point, filesystem) of every mount, octal escapes decoded.
pub fn mounts(paths: &Paths) -> Vec<(String, String, String)> {
    let unescape = |field: &str| field.replace("\\040", " ").replace("\\134", "\\");
    archr_io::read_utf8(
        &paths.at("/proc/mounts"),
        256 * 1024,
        archr_io::Symlinks::Follow,
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|line| {
        let mut fields = line.split_whitespace();
        let device = unescape(fields.next()?);
        let mount = unescape(fields.next()?);
        Some((device, mount, fields.next()?.to_owned()))
    })
    .collect()
}

/// The partition label udev published for a device, if any. '|' is taken
/// out: catalog arguments are split on it.
pub fn label(paths: &Paths, device: &str) -> Option<String> {
    let name = Path::new(device).file_name()?.to_owned();
    fs::read_dir(paths.at("/dev/disk/by-label"))
        .ok()?
        .filter_map(Result::ok)
        .find(|entry| {
            fs::read_link(entry.path()).is_ok_and(|target| target.file_name() == Some(&name))
        })
        .map(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .replace("\\x20", " ")
                .replace('|', "")
        })
}

/// The whole disk of a partition: mmcblk0p1 -> mmcblk0, sda1 -> sda.
fn disk(name: &str) -> &str {
    match name.rsplit_once('p') {
        Some((disk, part))
            if (disk.starts_with("mmcblk") || disk.starts_with("nvme"))
                && part.parse::<u8>().is_ok() =>
        {
            disk
        }
        _ if name.starts_with("sd") => name.trim_end_matches(|c: char| c.is_ascii_digit()),
        _ => name,
    }
}

/// A disk's printed size in whole GB (16, 64, 128): its sectors rounded up
/// to a power of two, as cards and pendrives are sold.
pub fn nominal_gb(paths: &Paths, device: &str) -> Option<u64> {
    let name = Path::new(device).file_name()?.to_str()?;
    let size = paths.at(&format!("/sys/class/block/{}/size", disk(name)));
    let sectors: u64 = archr_io::read_utf8(&size, 64, archr_io::Symlinks::Follow)
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let gb = (sectors * 512).div_ceil(1_000_000_000);
    (gb > 0).then(|| gb.next_power_of_two())
}

fn removable(
    paths: &Paths,
    (device, mount, fs): &(String, String, String),
    usb: bool,
) -> Removable {
    Removable {
        usb,
        mount: mount.clone(),
        label: label(paths, device).unwrap_or_default(),
        fs: fs.clone(),
        gb: nominal_gb(paths, device).unwrap_or(0),
    }
}

/// A pendrive's folder: /var/media/<one name>.
fn is_media(mount: &str) -> bool {
    mount
        .strip_prefix(MEDIA)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|name| !name.is_empty() && !name.contains('/'))
}

/// The pendrives, in mount order.
pub fn usb(paths: &Paths, mounts: &[(String, String, String)]) -> Vec<Removable> {
    let mut seen = Vec::new();
    mounts
        .iter()
        .filter(|(_, mount, _)| is_media(mount))
        .filter(|(_, mount, _)| {
            let new = !seen.contains(mount);
            seen.push(mount.clone());
            new
        })
        .map(|entry| removable(paths, entry, true))
        .collect()
}

/// The second card, while automount has it mounted.
pub fn second(paths: &Paths, mounts: &[(String, String, String)]) -> Option<Removable> {
    mounts
        .iter()
        .rev()
        .find(|(_, mount, _)| mount == EXTERNAL)
        .map(|entry| removable(paths, entry, false))
}

/// Everything that can be ejected now: the pendrives, then the second card
/// (the order of the START menu's "Eject which?").
pub fn list(paths: &Paths) -> Vec<Removable> {
    let mounts = mounts(paths);
    let mut all = usb(paths, &mounts);
    all.extend(second(paths, &mounts));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(mounts: &str) -> (tempfile::TempDir, Paths) {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(root.path().to_owned()));
        fs::create_dir_all(paths.at("/proc")).unwrap();
        fs::write(paths.at("/proc/mounts"), mounts).unwrap();
        (root, paths)
    }

    #[test]
    fn pendrives_then_the_second_card_with_labels_and_printed_sizes() {
        let (_root, paths) = root(
            "/dev/mmcblk1p3 /storage ext4 rw 0 0\n\
             /dev/mmcblk0p1 /storage/games-external exfat rw 0 0\n\
             /dev/sda1 /var/media/KINGSTON vfat rw 0 0\n\
             /dev/sdb1 /var/media/MY\\040STICK exfat rw 0 0\n\
             /dev/sdc1 /var/media/a/b vfat rw 0 0\n\
             /dev/mmcblk1p4 /storage/roms exfat rw 0 0\n",
        );
        fs::create_dir_all(paths.at("/dev/disk/by-label")).unwrap();
        std::os::unix::fs::symlink("../../sda1", paths.at("/dev/disk/by-label/KINGSTON")).unwrap();
        std::os::unix::fs::symlink("../../mmcblk0p1", paths.at("/dev/disk/by-label/ROMS")).unwrap();
        for (disk, sectors) in [("sda", 30_031_872u64), ("mmcblk0", 249_737_216)] {
            fs::create_dir_all(paths.at(&format!("/sys/class/block/{disk}"))).unwrap();
            fs::write(
                paths.at(&format!("/sys/class/block/{disk}/size")),
                sectors.to_string(),
            )
            .unwrap();
        }
        let all = list(&paths);
        assert_eq!(
            all.iter().map(|r| r.mount.as_str()).collect::<Vec<_>>(),
            ["/var/media/KINGSTON", "/var/media/MY STICK", EXTERNAL],
            "a nested folder under /var/media is not a pendrive's own"
        );
        let (usb, card) = (&all[0], &all[2]);
        assert!(usb.usb && !card.usb);
        assert_eq!(
            (usb.label.as_str(), usb.fs.as_str(), usb.gb),
            ("KINGSTON", "vfat", 16)
        );
        assert_eq!(usb.summary(), "KINGSTON · @16 GB");
        assert_eq!(usb.kind_size(), "vfat · @16 GB");
        assert_eq!(usb.name(), "settings.card_usb|label=KINGSTON");
        assert_eq!((card.label.as_str(), card.gb), ("ROMS", 128));
        assert_eq!(card.name(), "settings.card_external|label=ROMS");
        // No label, no size: the plain names.
        assert_eq!(all[1].name(), "arquivos.storage_usb");
        assert_eq!(all[1].summary(), "");
    }

    #[test]
    fn nothing_removable_on_the_system_card_alone() {
        let (_root, paths) = root("/dev/mmcblk1p3 /storage ext4 rw 0 0\n");
        assert!(list(&paths).is_empty());
        assert_eq!(disk("mmcblk0p12"), "mmcblk0");
        assert_eq!(disk("sdb3"), "sdb");
        assert_eq!(disk("nvme0n1p1"), "nvme0n1");
    }
}
