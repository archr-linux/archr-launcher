//! Storage page effects. The system scripts own every change: backuptool,
//! setrootpass, factoryreset and automount (which also ejects the card).
use super::info::{bytes, filesystem_usage, percent};
use super::*;
use archr_ui::settings::storage::{
    root_password_valid, Action, Card, Drive, Holder, Removable, Storage,
};
use std::time::UNIX_EPOCH;

/// backuptool zips settings and saves; factoryreset deletes all of /storage.
const LONG: Duration = Duration::from_secs(15 * 60);
const EXTERNAL: &str = "/storage/games-external";
const ROMS: &str = "/storage/roms";
/// automount binds the system card's roms here under unified storage.
const SD1_ROMS: &str = "/run/archr/sd1-roms";
const BACKUPS: &str = "/storage/roms/backup";

/// The newest backup's time as a catalog reference: "today, 14:42" or a date.
fn when(then: &libc::tm, today: &libc::tm, clock: String) -> String {
    if (then.tm_year, then.tm_yday) == (today.tm_year, today.tm_yday) {
        format!("settings.backup_today|time={clock}")
    } else {
        format!(
            "settings.backup_date|day={:02}|month={:02}|year={}|time={clock}",
            then.tm_mday,
            then.tm_mon + 1,
            then.tm_year + 1900
        )
    }
}

impl Backend {
    /// (device, mount point, filesystem) of every mount, octal escapes decoded.
    fn mounts(&self) -> Vec<(String, String, String)> {
        crate::removable::mounts(&self.paths)
    }
    /// The partition label udev published for a device, if any.
    fn label(&self, device: &str) -> Option<String> {
        crate::removable::label(&self.paths, device)
    }
    /// The ROMs partition (exFAT) of the system card: on /storage/roms, or
    /// under unified storage the branch bound from it.
    fn roms_partition(&self, mounts: &[(String, String, String)]) -> Option<(u64, u64)> {
        mounts
            .iter()
            .find(|(_, mount, fs)| fs == "exfat" && (mount == ROMS || mount == SD1_ROMS))
            .and_then(|(_, mount, _)| filesystem_usage(&self.paths.at(mount)))
    }
    /// The card mounted at `path` (the system card at /storage, the second
    /// card at games-external), with its usage. The system card with a ROMs
    /// partition shows what is free on each: neither can use the other's.
    fn card(&self, mounts: &[(String, String, String)], path: &str) -> Option<Card> {
        let (device, _, fs) = mounts.iter().rev().find(|(_, mount, _)| mount == path)?;
        let (used, total) = filesystem_usage(&self.paths.at(path))?;
        if let Some((roms_used, roms_total)) =
            self.roms_partition(mounts).filter(|_| path == "/storage")
        {
            return Some(Card {
                name: "settings.card_internal".into(),
                detail: format!(
                    "settings.card_parts|system={}|roms={}",
                    bytes(total.saturating_sub(used)),
                    bytes(roms_total.saturating_sub(roms_used))
                ),
                percent: percent(used + roms_used, total + roms_total).unwrap_or(0),
            });
        }
        let name = match (path == EXTERNAL, self.label(device)) {
            (true, Some(label)) => format!("settings.card_external|label={label}"),
            (true, None) => "settings.card_microsd".into(),
            (false, _) => "settings.card_internal".into(),
        };
        // automount found errors on the second card: say so instead of usage.
        let errors = format!("{}.errors", crate::worker::SECOND_CARD);
        let detail = if path == EXTERNAL && self.paths.at(&errors).exists() {
            "settings.card_errors".into()
        } else {
            format!(
                "settings.card_detail|fs={fs}|used={}|total={}",
                bytes(used),
                bytes(total)
            )
        };
        Some(Card {
            name,
            detail,
            percent: percent(used, total).unwrap_or(0),
        })
    }
    /// backuptool's current file is `<OS>_BACKUP.zip`; older ones are ARCHIVED_*.
    fn latest_backup(&self, clock_12: bool) -> Option<String> {
        let newest = fs::read_dir(self.paths.at(BACKUPS))
            .ok()?
            .filter_map(Result::ok)
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.ends_with("_BACKUP.zip")
                    && !name.starts_with('.')
                    && !name.starts_with("ARCHIVED_")
            })
            .filter_map(|entry| entry.metadata().ok()?.modified().ok())
            .max()?;
        let unix = |time: std::time::SystemTime| {
            time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
        };
        let then = archr_ui::status::local_time(unix(newest))?;
        let today = archr_ui::status::local_time(unix(std::time::SystemTime::now()))?;
        let clock = archr_ui::status::local_clock(unix(newest), clock_12);
        Some(when(&then, &today, clock))
    }
    /// A card's printed size in whole GB (64, 128).
    fn nominal_gb(&self, mounts: &[(String, String, String)], path: &str) -> Option<u64> {
        let (device, _, _) = mounts.iter().rev().find(|(_, mount, _)| mount == path)?;
        crate::removable::nominal_gb(&self.paths, device)
    }
    /// The pendrives' rows: name, filesystem and usage.
    fn usb_drives(&self, mounts: &[(String, String, String)]) -> Vec<Drive> {
        crate::removable::usb(&self.paths, mounts)
            .into_iter()
            .map(|drive| {
                let (used, total) =
                    filesystem_usage(&self.paths.at(&drive.mount)).unwrap_or_default();
                let card = Card {
                    name: drive.name(),
                    detail: format!(
                        "settings.card_detail|fs={}|used={}|total={}",
                        drive.fs,
                        bytes(used),
                        bytes(total)
                    ),
                    percent: percent(used, total).unwrap_or(0),
                };
                Drive { drive, card }
            })
            .collect()
    }
    /// Both cards behind one /storage/roms: printed sizes and usage summed.
    fn unified(&self, mounts: &[(String, String, String)]) -> Option<Card> {
        mounts
            .iter()
            .rev()
            .find(|(_, mount, _)| mount == ROMS)
            .filter(|(_, _, fs)| fs == "fuse.mergerfs")?;
        let (first, second) = (
            self.nominal_gb(mounts, "/storage")?,
            self.nominal_gb(mounts, EXTERNAL)?,
        );
        let (used_first, total_first) = filesystem_usage(&self.paths.at("/storage"))?;
        let (used_roms, total_roms) = self.roms_partition(mounts).unwrap_or_default();
        let (used_first, total_first) = (used_first + used_roms, total_first + total_roms);
        let (used_second, total_second) = filesystem_usage(&self.paths.at(EXTERNAL))?;
        let (used, total) = (used_first + used_second, total_first + total_second);
        Some(Card {
            name: format!(
                "settings.card_unified|first=@{first}|second=@{second} GB|total=@{} GB",
                first + second
            ),
            detail: format!(
                "settings.used_total|used={}|total={}",
                bytes(used),
                bytes(total)
            ),
            percent: percent(used, total).unwrap_or(0),
        })
    }
    pub(super) fn storage(&self) -> Storage {
        let cfg = self.cfg().ok();
        let setting = |key| cfg.as_ref().and_then(|c| c.get_setting(key, None, None));
        let mounts = self.mounts();
        Storage {
            card: self.card(&mounts, "/storage"),
            second: self.card(&mounts, EXTERNAL),
            second_drive: crate::removable::second(&self.paths, &mounts),
            usb: self.usb_drives(&mounts),
            unified: self.unified(&mounts),
            backup: self.latest_backup(setting(Id::ClockFormat.key()).as_deref() == Some("12")),
            password: setting("root.password").unwrap_or_else(|| "archr".into()),
            roms: self.roms_status(),
            ..Storage::default()
        }
    }
    /// automount owns the switch: it saves it and joins or separates the
    /// cards at once. Separating never deletes or moves a file.
    pub(super) fn unify(&self, value: &str) -> Result<String, String> {
        self.command_with_timeout("automount", &["unify", value], LONG)
            .map(|_| value.into())
            .map_err(|error| {
                log::warn!("Unified storage: {error}");
                "settings.merged_failed".into()
            })
    }
    pub(super) fn load_storage(&self, cfg: &SystemCfg, state: &mut Settings) {
        for row in Page::Storage.rows() {
            if let Some(value) = cfg.get_setting(row.id.key(), None, None) {
                state.values.insert(row.id, value);
            }
        }
        state.storage = self.storage();
    }
    /// Runs one confirmed action: a message key (or reboot question) on
    /// success. The library follows an ejected card by itself.
    pub(super) fn run_storage(&self, action: &Action) -> Result<&'static str, String> {
        let flag = |wifi: bool| if wifi { &["--with-wifi"][..] } else { &[][..] };
        let script = |args: &[&str], failure: &'static str| {
            self.command_with_timeout("backuptool", args, LONG)
                .map_err(|error| {
                    log::warn!("{error}");
                    failure.to_owned()
                })
        };
        match action {
            // Answered apart, by `eject` (Work::Storage).
            Action::Eject { .. } => Err("settings.failed".into()),
            Action::RomsStart { .. } | Action::RomsCancel | Action::RomsRetry => {
                self.run_roms(action)
            }
            Action::Backup { wifi } => {
                script(
                    &[&["backup"], flag(*wifi)].concat(),
                    "settings.backup_failed",
                )?;
                Ok("settings.backup_done")
            }
            Action::Restore { wifi } => {
                script(
                    &[&["restore"], flag(*wifi)].concat(),
                    "settings.restore_failed",
                )?;
                Ok("settings.restore_reboot_question")
            }
            Action::RootPassword(password) => {
                self.root_password(password)?;
                Ok("settings.password_done")
            }
            // The script reboots when it is done.
            Action::FactoryReset => self
                .command_with_timeout("factoryreset", &["ALL"], LONG)
                .map(|_| "settings.resetting")
                .map_err(|error| {
                    log::warn!("{error}");
                    "settings.reset_failed".into()
                }),
        }
    }
    /// setrootpass reads the password on stdin, out of every process's argv.
    /// It never reaches a log: errors are scrubbed, and success is read back
    /// from system.cfg.
    fn root_password(&self, password: &str) -> Result<(), String> {
        if !root_password_valid(password) {
            return Err("settings.root_invalid".into());
        }
        let failed = |error: String| {
            log::warn!("{}", error.replace(password, "<hidden>"));
            "settings.password_failed".to_owned()
        };
        let line = format!("{password}\n");
        self.command_with_input(
            "setrootpass",
            &["-"],
            Some(line.as_bytes()),
            Duration::from_secs(60),
        )
        .map_err(failed)?;
        let stored = self
            .cfg()
            .map_err(failed)?
            .get_setting("root.password", None, None);
        if stored.as_deref() == Some(password) {
            Ok(())
        } else {
            Err(failed(
                "setrootpass: exited without saving root.password".into(),
            ))
        }
    }
    /// archr-eject syncs and unmounts the card or pendrive (automount's
    /// own path for the second card), and says who keeps it busy; nothing
    /// is ever closed for it. One already gone counts as ejected. A system
    /// without archr-eject (the launcher updated first) ejects the second
    /// card as before and the pendrive with udevil.
    ///
    /// "You can remove it" is said only once the mount table has neither
    /// the mount point nor the device anywhere: a FAT still mounted (twice
    /// at that folder, or also at another) keeps its dirty flag, and pulled
    /// then it comes back "not properly unmounted". Still there after the
    /// script's success, it counts as in use by something else.
    pub(super) fn eject(&self, drive: &Removable) -> Result<(), Holder> {
        let Some(device) = self
            .mounts()
            .into_iter()
            .rev()
            .find(|(_, mount, _)| *mount == drive.mount)
            .map(|(device, _, _)| device)
        else {
            return Ok(());
        };
        let (name, args): (&str, Vec<&str>) = if self.paths.at("/usr/bin/archr-eject").exists() {
            ("archr-eject", vec!["eject", &drive.mount])
        } else if drive.usb {
            ("udevil", vec!["umount", &drive.mount])
        } else {
            ("automount", vec!["eject"])
        };
        let mut command = self.tool(name);
        command.args(&args);
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let output = crate::process::capture_with_input(&mut command, None, LONG, &cancel, 4096)
            .map_err(|error| {
                log::warn!("Eject {}: {name}: {error}", drive.mount);
                Holder::Other
            })?;
        match output.status.code() {
            Some(0 | 2) if name == "archr-eject" => self.unmounted(drive, &device),
            Some(0) => self.unmounted(drive, &device),
            Some(1) if name == "archr-eject" => {
                let holders = String::from_utf8_lossy(&output.stdout);
                log::info!(
                    "Eject {}: in use by {}",
                    drive.mount,
                    holders.trim().replace('\n', ", ")
                );
                Err(Holder::parse(&holders))
            }
            _ => {
                log::warn!(
                    "Eject {}: {name}: {}; {}",
                    drive.mount,
                    output.status,
                    String::from_utf8_lossy(&output.stderr).trim()
                );
                Err(Holder::Other)
            }
        }
    }
    /// Out for good: neither the folder nor the device left in the table.
    fn unmounted(&self, drive: &Removable, device: &str) -> Result<(), Holder> {
        let left: Vec<String> = self
            .mounts()
            .into_iter()
            .filter(|(dev, mount, _)| *mount == drive.mount || dev == device)
            .map(|(_, mount, _)| mount)
            .collect();
        if left.is_empty() {
            return Ok(());
        }
        log::warn!(
            "Eject {}: {device} is still mounted at {}",
            drive.mount,
            left.join(", ")
        );
        Err(Holder::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    /// A root with recording scripts and a given /proc/mounts.
    fn fixture(config: &str, mounts: &str) -> (tempfile::TempDir, Paths) {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(root.path().to_owned()));
        for dir in ["/usr/bin", "/proc", "/storage/games-external"] {
            fs::create_dir_all(paths.at(dir)).unwrap();
        }
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        fs::create_dir_all(paths.lock.parent().unwrap()).unwrap();
        fs::write(&paths.config, config).unwrap();
        fs::write(paths.at("/proc/mounts"), mounts).unwrap();
        (root, paths)
    }
    fn script(root: &tempfile::TempDir, paths: &Paths, name: &str, body: &str) {
        let file = paths.at(&format!("/usr/bin/{name}"));
        fs::write(
            &file,
            format!(
                "#!/bin/sh\necho \"{name} $*\" >> {}\n{body}\n",
                root.path().join("calls").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn calls(root: &tempfile::TempDir) -> String {
        fs::read_to_string(root.path().join("calls")).unwrap_or_default()
    }
    const CARD: &str = "/dev/mmcblk1p3 /storage ext4 rw 0 0\n\
        /dev/mmcblk0p1 /storage/games-external exfat rw 0 0\n";
    fn card2() -> Removable {
        Removable {
            mount: EXTERNAL.into(),
            fs: "exfat".into(),
            ..Removable::default()
        }
    }
    /// A fake tool's body that takes `mount` (a shell word) out of the
    /// fixture's mount table, as a real unmount does.
    fn unmounts(paths: &Paths, mount: &str) -> String {
        let table = paths.at("/proc/mounts").display().to_string();
        format!("m={mount}; /usr/bin/awk -v m=\"$m\" '$2 != m' {table} > {table}.new && /usr/bin/mv {table}.new {table}")
    }
    #[test]
    fn eject_asks_archr_eject_and_says_who_keeps_it_busy() {
        let usb = "/dev/sda1 /var/media/KINGSTON vfat rw 0 0\n";
        let (root, paths) = fixture("", &format!("{CARD}{usb}"));
        script(&root, &paths, "archr-eject", &unmounts(&paths, "\"$2\""));
        let backend = Backend::new(paths.clone());
        let storage = backend.storage();
        let drive = storage.usb[0].drive.clone();
        assert_eq!(drive.mount, "/var/media/KINGSTON");
        assert_eq!(storage.usb[0].card.name, "arquivos.storage_usb");
        assert!(storage.usb[0]
            .card
            .detail
            .starts_with("settings.card_detail|fs=vfat|used=@"));
        assert_eq!(storage.second_drive, Some(card2()));
        assert_eq!(backend.eject(&drive), Ok(()));
        assert_eq!(backend.eject(&card2()), Ok(()));
        assert_eq!(
            calls(&root),
            "archr-eject eject /var/media/KINGSTON\narchr-eject eject /storage/games-external\n"
        );
        assert_eq!(
            fs::read_to_string(paths.at("/proc/mounts")).unwrap(),
            "/dev/mmcblk1p3 /storage ext4 rw 0 0\n"
        );
        // Busy: the first holder it names; nothing it does not know.
        fs::write(paths.at("/proc/mounts"), format!("{CARD}{usb}")).unwrap();
        script(
            &root,
            &paths,
            "archr-eject",
            "printf 'player\\nshare\\n'; exit 1",
        );
        assert_eq!(backend.eject(&drive), Err(Holder::Player));
        script(&root, &paths, "archr-eject", "echo smb; exit 1");
        assert_eq!(backend.eject(&drive), Err(Holder::Other));
        script(&root, &paths, "archr-eject", "exit 3");
        assert_eq!(backend.eject(&drive), Err(Holder::Other));
        // Gone already (2, or not in the mount table): out.
        let gone = format!("{}; exit 2", unmounts(&paths, "\"$2\""));
        script(&root, &paths, "archr-eject", &gone);
        assert_eq!(backend.eject(&drive), Ok(()));
        fs::write(paths.at("/proc/mounts"), CARD).unwrap();
        fs::remove_file(root.path().join("calls")).unwrap();
        assert_eq!(backend.eject(&drive), Ok(()));
        assert_eq!(calls(&root), "", "nothing to run for a pendrive pulled out");
    }
    /// Bug 3 (0.21.25): "You can remove it" while the FAT was still
    /// mounted. Pulled then, it came back "not properly unmounted".
    #[test]
    fn can_remove_only_once_the_mount_and_the_device_are_gone() {
        let usb = "/dev/sda1 /var/media/16GIB vfat rw 0 0\n";
        // Mounted twice at the folder: one unmount leaves the other.
        let (root, paths) = fixture("", &format!("{CARD}{usb}{usb}"));
        let table = paths.at("/proc/mounts").display().to_string();
        let one = format!("/usr/bin/sed -i '0,/16GIB/{{/16GIB/d}}' {table}");
        script(&root, &paths, "archr-eject", &one);
        let backend = Backend::new(paths.clone());
        let drive = backend.storage().usb[0].drive.clone();
        assert_eq!(backend.storage().usb.len(), 1, "one row for one folder");
        assert_eq!(backend.eject(&drive), Err(Holder::Other));
        assert!(fs::read_to_string(&table).unwrap().contains("16GIB"));
        // Exit 0 with nothing unmounted at all is no success either.
        script(&root, &paths, "archr-eject", "");
        assert_eq!(backend.eject(&drive), Err(Holder::Other));
        // The same device also mounted elsewhere: still in use.
        fs::write(
            &table,
            format!("{CARD}{usb}/dev/sda1 /var/media/16GIB-1 vfat rw 0 0\n"),
        )
        .unwrap();
        script(&root, &paths, "archr-eject", &unmounts(&paths, "\"$2\""));
        assert_eq!(backend.eject(&drive), Err(Holder::Other));
        // Each mount taken down: out, and only now.
        let other = Removable {
            mount: "/var/media/16GIB-1".into(),
            ..drive.clone()
        };
        assert_eq!(backend.eject(&other), Ok(()));
        assert_eq!(fs::read_to_string(&table).unwrap(), CARD);
        // The second card too: a success with the card still in the table
        // is not "you can remove it".
        script(&root, &paths, "archr-eject", "exit 2");
        assert_eq!(backend.eject(&card2()), Err(Holder::Other));
    }
    #[test]
    fn without_archr_eject_the_old_paths_eject() {
        let usb = "/dev/sda1 /var/media/STICK vfat rw 0 0\n";
        let (root, paths) = fixture("", &format!("{CARD}{usb}"));
        script(&root, &paths, "automount", &unmounts(&paths, EXTERNAL));
        script(&root, &paths, "udevil", &unmounts(&paths, "\"$2\""));
        let backend = Backend::new(paths.clone());
        let drive = backend.storage().usb[0].drive.clone();
        assert_eq!(backend.eject(&card2()), Ok(()));
        assert_eq!(backend.eject(&drive), Ok(()));
        assert_eq!(
            calls(&root),
            "automount eject\nudevil umount /var/media/STICK\n"
        );
        fs::write(paths.at("/proc/mounts"), CARD).unwrap();
        script(&root, &paths, "automount", "exit 1");
        assert_eq!(backend.eject(&card2()), Err(Holder::Other));
    }
    #[test]
    fn the_system_card_shows_what_is_free_on_each_partition() {
        let mounts = format!("{CARD}/dev/mmcblk1p4 /storage/roms exfat rw 0 0\n");
        let (_root, paths) = fixture("", &mounts);
        fs::create_dir_all(paths.at(ROMS)).unwrap();
        let card = Backend::new(paths.clone()).storage().card.unwrap();
        assert_eq!(card.name, "settings.card_internal");
        assert!(card.detail.starts_with("settings.card_parts|system=@"));
        assert!(card.detail.contains("|roms=@"));
        // Under unified storage the partition is the union's branch.
        let union = format!(
            "{CARD}/dev/mmcblk1p4 /run/archr/sd1-roms exfat rw 0 0\n\
             archr-roms /storage/roms fuse.mergerfs rw 0 0\n"
        );
        fs::write(paths.at("/proc/mounts"), union).unwrap();
        fs::create_dir_all(paths.at(SD1_ROMS)).unwrap();
        let storage = Backend::new(paths).storage();
        assert!(storage.card.unwrap().detail.contains("|roms=@"));
    }
    #[test]
    fn a_card_with_errors_shows_the_warning() {
        let (_root, paths) = fixture("", CARD);
        let backend = Backend::new(paths.clone());
        assert!(backend
            .storage()
            .second
            .unwrap()
            .detail
            .starts_with("settings.card_detail|"));
        let errors = paths.at("/run/archr/roms2.errors");
        fs::create_dir_all(errors.parent().unwrap()).unwrap();
        fs::write(&errors, "").unwrap();
        let storage = backend.storage();
        assert_eq!(storage.second.unwrap().detail, "settings.card_errors");
        assert!(storage
            .card
            .unwrap()
            .detail
            .starts_with("settings.card_detail|"));
    }
    #[test]
    fn backup_passes_with_wifi_only_when_chosen() {
        let (root, paths) = fixture("", CARD);
        script(&root, &paths, "backuptool", "");
        let backend = Backend::new(paths);
        backend
            .run_storage(&Action::Backup { wifi: false })
            .unwrap();
        backend.run_storage(&Action::Backup { wifi: true }).unwrap();
        assert_eq!(
            backend.run_storage(&Action::Restore { wifi: false }),
            Ok("settings.restore_reboot_question")
        );
        assert_eq!(
            calls(&root),
            "backuptool backup\nbackuptool backup --with-wifi\nbackuptool restore\n"
        );
    }
    #[test]
    fn root_password_counts_only_once_system_cfg_holds_it() {
        const SECRET: &str = "S3cret-pass";
        let (root, paths) = fixture("root.password=archr\n", CARD);
        // A failing script that echoes its argument to stderr.
        let file = paths.at("/usr/bin/setrootpass");
        fs::write(&file, "#!/bin/sh\necho \"bad $1\" >&2\nexit 1\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        let backend = Backend::new(paths.clone());
        let error = backend
            .run_storage(&Action::RootPassword(SECRET.into()))
            .unwrap_err();
        assert_eq!(error, "settings.password_failed");
        // A script that exits 0 without saving is not a success either.
        script(&root, &paths, "setrootpass", "");
        assert_eq!(
            backend.run_storage(&Action::RootPassword(SECRET.into())),
            Err("settings.password_failed".into())
        );
        let save = format!(
            "[ \"$1\" = - ] && read -r pw && printf 'root.password=%s\\n' \"$pw\" > {}",
            paths.config.display()
        );
        script(&root, &paths, "setrootpass", &save);
        assert_eq!(
            backend.run_storage(&Action::RootPassword(SECRET.into())),
            Ok("settings.password_done")
        );
        assert_eq!(backend.storage().password, SECRET);
        assert_eq!(
            backend.run_storage(&Action::RootPassword("a b".into())),
            Err("settings.root_invalid".into())
        );
    }
    #[test]
    fn both_cards_report_their_name_usage_and_the_newest_backup() {
        let (_root, paths) = fixture("", CARD);
        fs::create_dir_all(paths.at("/dev/disk/by-label")).unwrap();
        std::os::unix::fs::symlink("../../mmcblk0p1", paths.at("/dev/disk/by-label/ROMS\\x20A"))
            .unwrap();
        fs::create_dir_all(paths.at(BACKUPS)).unwrap();
        fs::write(
            paths.at(&format!("{BACKUPS}/ARCHIVED_ArchR_BACKUP-1.zip")),
            "",
        )
        .unwrap();
        let backend = Backend::new(paths.clone());
        assert_eq!(backend.storage().backup, None);
        fs::write(paths.at(&format!("{BACKUPS}/ArchR_BACKUP.zip")), "").unwrap();
        let storage = backend.storage();
        let card = storage.card.unwrap();
        assert_eq!(card.name, "settings.card_internal");
        assert!(card
            .detail
            .starts_with("settings.card_detail|fs=ext4|used=@"));
        let second = storage.second.unwrap();
        assert_eq!(second.name, "settings.card_external|label=ROMS A");
        assert!(second
            .detail
            .starts_with("settings.card_detail|fs=exfat|used=@"));
        assert!(storage
            .backup
            .is_some_and(|b| b.starts_with("settings.backup_today|time=")));
        assert!(storage.password == "archr" && storage.unified.is_none());
    }
    #[test]
    fn unified_storage_sums_both_cards_and_asks_automount() {
        let union = format!("{CARD}archr-roms /storage/roms fuse.mergerfs rw 0 0\n");
        let (root, paths) = fixture("", &union);
        fs::create_dir_all(paths.at("/storage/roms")).unwrap();
        for (disk, sectors) in [("mmcblk1", 124_735_488u64), ("mmcblk0", 249_737_216)] {
            fs::create_dir_all(paths.at(&format!("/sys/class/block/{disk}"))).unwrap();
            fs::write(
                paths.at(&format!("/sys/class/block/{disk}/size")),
                sectors.to_string(),
            )
            .unwrap();
        }
        let backend = Backend::new(paths.clone());
        let storage = backend.storage();
        let unified = storage.unified.unwrap();
        assert_eq!(
            unified.name,
            "settings.card_unified|first=@64|second=@128 GB|total=@192 GB"
        );
        assert!(unified.detail.starts_with("settings.used_total|used=@"));
        // Each card is still listed under it.
        assert!(storage.card.is_some() && storage.second.is_some());
        // Not joined: no union row.
        fs::write(paths.at("/proc/mounts"), CARD).unwrap();
        assert_eq!(backend.storage().unified, None);
        script(&root, &paths, "automount", "");
        assert_eq!(backend.unify("0"), Ok("0".into()));
        script(&root, &paths, "automount", "exit 1");
        assert_eq!(backend.unify("1"), Err("settings.merged_failed".into()));
        assert_eq!(calls(&root), "automount unify 0\nautomount unify 1\n");
    }
    #[test]
    fn older_backups_show_their_date() {
        let mut then: libc::tm = unsafe { std::mem::zeroed() };
        let mut today = then;
        (then.tm_year, then.tm_yday, then.tm_mon, then.tm_mday) = (126, 290, 9, 18);
        (today.tm_year, today.tm_yday) = (126, 300);
        assert_eq!(
            when(&then, &today, "09:05".into()),
            "settings.backup_date|day=18|month=10|year=2026|time=09:05"
        );
    }
}
