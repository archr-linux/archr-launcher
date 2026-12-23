use archr_player::files::mounts::Fs;
use archr_player::files::valid_name_for;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

fn vfat(n: &str) -> bool {
    valid_name_for(OsStr::new(n), &Fs::Vfat.caps())
}
fn ext4(n: &str) -> bool {
    valid_name_for(OsStr::new(n), &Fs::Ext4.caps())
}

#[test]
fn fat_refuses_colon() {
    assert!(!vfat("a:b.sfc"));
    assert!(ext4("a:b.sfc"));
    assert!(!valid_name_for(OsStr::new("a:b"), &Fs::Exfat.caps()));
}

#[test]
fn fat_refuses_every_reserved_char() {
    for c in "<>:\"\\|?*".chars() {
        assert!(!vfat(&format!("a{c}b")), "{c}");
        assert!(ext4(&format!("a{c}b")), "{c}");
    }
}

#[test]
fn fat_refuses_control_chars() {
    assert!(!vfat("a\tb"));
    assert!(!vfat("a\nb"));
    assert!(!vfat("a\u{1f}b"));
    assert!(ext4("a\tb"));
}

#[test]
fn fat_refuses_trailing_dot() {
    assert!(!vfat("game."));
    assert!(!vfat("game "));
    assert!(vfat("game.sfc"));
    assert!(vfat(".hidden"));
    assert!(ext4("game."));
    assert!(ext4("game "));
}

#[test]
fn fat_counts_utf16_units() {
    // 128 x U+1F600 = 256 UTF-16 units but only 512 bytes: too long on FAT.
    let emoji: String = "\u{1F600}".repeat(128);
    assert!(!vfat(&emoji));
    // 255 ASCII units are fine on FAT.
    assert!(vfat(&"a".repeat(255)));
    assert!(!vfat(&"a".repeat(256)));
    // 100 x U+00E9 = 100 units, 200 bytes: fine.
    assert!(vfat(&"\u{e9}".repeat(100)));
    // 127 emoji = 254 units, 508 bytes: FAT ok, but valid_name's 255-byte cap refuses it.
    assert!(!vfat(&"\u{1F600}".repeat(127)));
}

#[test]
fn base_rules_apply_everywhere() {
    for caps in [Fs::Ext4.caps(), Fs::Vfat.caps()] {
        assert!(!valid_name_for(OsStr::new(""), &caps));
        assert!(!valid_name_for(OsStr::new("."), &caps));
        assert!(!valid_name_for(OsStr::new(".."), &caps));
        assert!(!valid_name_for(OsStr::new("a/b"), &caps));
        assert!(!valid_name_for(OsStr::from_bytes(b"a\0b"), &caps));
    }
    assert!(!ext4(&"a".repeat(256)));
    assert!(ext4(&"a".repeat(255)));
}

#[test]
fn non_utf8_name_valid_on_ext4() {
    let n = OsStr::from_bytes(b"caf\xe9.txt");
    assert!(valid_name_for(n, &Fs::Ext4.caps()));
    assert!(!valid_name_for(
        OsStr::from_bytes(b"caf\xe9/x"),
        &Fs::Ext4.caps()
    ));
    assert!(!valid_name_for(
        OsStr::from_bytes(&[b'a'; 256]),
        &Fs::Ext4.caps()
    ));
}

#[test]
fn non_utf8_name_refused_on_fat() {
    // FAT stores UTF-16; raw bytes that are not UTF-8 have no representation.
    let n = OsStr::from_bytes(b"caf\xe9.txt");
    assert!(!valid_name_for(n, &Fs::Vfat.caps()));
    assert!(!valid_name_for(n, &Fs::Exfat.caps()));
}
