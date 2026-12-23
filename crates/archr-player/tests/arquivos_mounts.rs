use archr_player::files::mounts::*;
use std::path::{Path, PathBuf};

fn fixture() -> Vec<Mount> {
    parse_mountinfo(include_str!("fixtures/arquivos/mountinfo.txt"))
}

#[test]
fn parses_octal_escapes() {
    let m = fixture();
    assert!(m.iter().any(|x| x.root == PathBuf::from("/media/My Card")));
}

#[test]
fn vfat_caps() {
    let c = Fs::Vfat.caps();
    assert!(!c.perms && !c.owner && !c.exec_bit && !c.symlinks);
    assert!(c.case_insensitive && c.fat_names);
    assert_eq!(c.max_file, Some(4_294_967_295));
}

#[test]
fn exfat_caps() {
    let c = Fs::Exfat.caps();
    assert!(!c.perms && !c.owner && !c.exec_bit && !c.symlinks);
    assert!(c.case_insensitive && c.fat_names);
    assert_eq!(c.max_file, None);
}

#[test]
fn ext4_caps() {
    let c = Fs::Ext4.caps();
    assert!(c.perms && c.owner && c.exec_bit && c.symlinks);
    assert!(!c.case_insensitive && !c.fat_names);
    assert_eq!(c.max_file, None);
}

#[test]
fn ro_flag() {
    let m = fixture();
    let card = m
        .iter()
        .find(|x| x.root == Path::new("/media/My Card"))
        .unwrap();
    assert!(card.read_only);
    assert_eq!(card.fs, Fs::Vfat);
    assert_eq!(card.source, "/dev/sda1");
    let st = m.iter().find(|x| x.root == Path::new("/storage")).unwrap();
    assert!(!st.read_only);
    assert_eq!(st.dev, libc::makedev(179, 3));
}

#[test]
fn longest_prefix() {
    let m = fixture();
    let hit = mount_of(Path::new("/storage/roms/snes/a.sfc"), &m).unwrap();
    assert_eq!(hit.root, PathBuf::from("/storage/roms"));
    let hit = mount_of(Path::new("/storage/romsx/a"), &m).unwrap();
    assert_eq!(hit.root, PathBuf::from("/storage"));
}

#[test]
fn fs_names_and_free_total() {
    assert_eq!(Fs::from_name("fuseblk"), Fs::Ntfs);
    assert_eq!(Fs::from_name("ext3"), Fs::Other("ext3".into()));
    let (free, total) = free_total(Path::new("/")).unwrap();
    assert!(total > 0 && free <= total);
}

#[test]
fn non_utf8_root_keeps_its_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let m = parse_mountinfo_bytes(b"40 22 8:1 / /media/a\\377b rw - vfat /dev/sdb1 rw\n");
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].root.as_os_str().as_bytes(), b"/media/a\xffb");
    let p = PathBuf::from(std::ffi::OsStr::from_bytes(b"/media/a\xffb/x"));
    assert!(mount_of(&p, &m).is_some());
}

#[test]
fn raw_non_utf8_byte_does_not_drop_the_table() {
    let mut d = b"22 1 179:2 / / rw - ext4 /dev/mmcblk0p2 rw\n".to_vec();
    d.extend_from_slice(b"41 22 8:2 / /media/\xff rw - vfat /dev/sdc1 rw\n");
    d.extend_from_slice(b"30 22 179:3 / /storage rw - ext4 /dev/mmcblk0p3 rw\n");
    let m = parse_mountinfo_bytes(&d);
    assert_eq!(m.len(), 3);
}
