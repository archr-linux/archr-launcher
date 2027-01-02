//! What the person put in the games card's folders, in the three shapes it
//! comes: a .zip, a .tar.gz and a folder.
use archr_launcher::{
    card::{folders, items, Item},
    github::Rules,
    paths::Paths,
};
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
};

const SHA: &str = "8667cb54ce906b39f1abdd0e51728fca6a06b0cb";
const THEME: &[u8] = b"name = \"Solo\"\n";

fn zip(comment: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    out.set_comment(comment);
    for (name, body) in files {
        let options = zip::write::SimpleFileOptions::default();
        if name.ends_with('/') {
            out.add_directory(*name, options).unwrap();
            continue;
        }
        out.start_file(*name, options).unwrap();
        out.write_all(body).unwrap();
    }
    out.finish().unwrap().into_inner()
}
fn tarball(comment: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut out = tar::Builder::new(gz);
    let mut add = |name: &str, kind, body: &[u8]| {
        let mut header = tar::Header::new_ustar();
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_entry_type(kind);
        header.set_mode(0o644);
        header.set_size(body.len() as u64);
        header.set_cksum();
        out.append(&header, body).unwrap();
    };
    if !comment.is_empty() {
        let line = format!("52 comment={comment}\n");
        assert_eq!(line.len(), 52);
        let kind = tar::EntryType::XGlobalHeader;
        add("pax_global_header", kind, line.as_bytes());
    }
    for (name, body) in files {
        add(name, tar::EntryType::Regular, body);
    }
    out.into_inner().unwrap().finish().unwrap()
}
fn rules() -> Rules<'static> {
    Rules {
        top: None,
        keep: &|path, _| !path.ends_with(".sh"),
        strict: false,
        entries: 50,
        bytes: 1 << 20,
        depth: 8,
        executable: None,
    }
}
fn only(dir: &Path) -> Item {
    let mut found = items(&[dir.to_owned()], "theme.toml");
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}
fn names(dir: &Path) -> Vec<String> {
    items(&[dir.to_owned()], "theme.toml")
        .into_iter()
        .map(|i| i.name)
        .collect()
}

#[test]
fn both_cards_are_looked_at() {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::new(Some(root.path().to_owned()));
    let first = root.path().join("storage/roms/themes");
    assert_eq!(folders(&paths, "themes"), [first.clone()]);
    let second = root.path().join("media/roms");
    fs::create_dir_all(&second).unwrap();
    fs::create_dir_all(root.path().join("run/archr")).unwrap();
    std::os::unix::fs::symlink(&second, root.path().join("run/archr/roms2")).unwrap();
    let card = fs::canonicalize(&second).unwrap().join("themes");
    assert_eq!(folders(&paths, "themes"), [first, card]);
}

#[test]
fn archives_and_whole_folders_are_listed_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    for name in [
        "b.zip",
        "A.TAR.GZ",
        "c.tgz",
        "._b.zip",
        ".hidden.zip",
        "notes.txt",
        "theme.toml",
    ] {
        fs::write(at(name), "x").unwrap();
    }
    // A theme, one unpacked inside a folder of its name, and another
    // system's theme.
    for name in [
        "Neon/theme.toml",
        "Solo/solo-main/theme.toml",
        "es-carbon/theme.xml",
    ] {
        fs::create_dir_all(at(name).parent().unwrap()).unwrap();
        fs::write(at(name), THEME).unwrap();
    }
    fs::create_dir_all(at(".store-x")).unwrap();
    fs::write(at(".store-x/theme.toml"), THEME).unwrap();
    assert_eq!(
        names(dir.path()),
        ["A.TAR.GZ", "b.zip", "c.tgz", "Neon", "Solo"]
    );
    assert!(names(&at("missing")).is_empty());
}

#[test]
fn the_same_name_on_both_cards_counts_once() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    fs::write(one.path().join("Solo.zip"), "1").unwrap();
    fs::write(two.path().join("solo.zip"), "22").unwrap();
    fs::write(two.path().join("Neon.zip"), "3").unwrap();
    let both = [one.path().to_owned(), two.path().to_owned()];
    let found = items(&both, "theme.toml");
    let names: Vec<_> = found.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Neon.zip", "Solo.zip"]);
}

/// GitHub's own archives: one folder on top and the commit as the comment.
#[test]
fn the_three_shapes_say_the_same() {
    let files: [(&str, &[u8]); 4] = [
        ("solo-main/theme.toml", THEME),
        ("solo-main/preview.png", b"png"),
        ("solo-main/fonts/A b.ttf", b"font"),
        ("solo-main/install.sh", b"rm"),
    ];
    let dir = tempfile::tempdir().unwrap();
    for shape in ["zip", "tar", "folder"] {
        let at = dir.path().join(shape);
        fs::create_dir_all(&at).unwrap();
        match shape {
            "zip" => fs::write(at.join("solo-main (1).zip"), zip(SHA, &files)).unwrap(),
            "tar" => fs::write(at.join("solo.tar.gz"), tarball(SHA, &files)).unwrap(),
            _ => {
                for (name, body) in files {
                    let path = at.join(name);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, body).unwrap();
                }
            }
        }
        let item = only(&at);
        let look = item
            .look("theme.toml", &[("theme.toml", 1024), ("preview.png", 1024)])
            .unwrap();
        assert_eq!(look.bodies["theme.toml"], THEME, "{shape}");
        assert_eq!(look.bodies["preview.png"], b"png", "{shape}");
        let mut listed = look.files.clone();
        listed.sort();
        let wanted = [
            ("fonts/A b.ttf", 4),
            ("install.sh", 2),
            ("preview.png", 3),
            ("theme.toml", 14),
        ];
        assert_eq!(listed, wanted.map(|(n, s)| (n.to_owned(), s)), "{shape}");
        // A folder has no comment: GitHub's commit is not known.
        assert_eq!(look.commit, if shape == "folder" { "" } else { SHA });
        assert_eq!(look.top, "solo-main", "{shape}");
        let into = tempfile::tempdir().unwrap();
        item.unpack(&look.root, into.path(), &rules()).unwrap();
        assert_eq!(fs::read(into.path().join("theme.toml")).unwrap(), THEME);
        assert_eq!(
            fs::read(into.path().join("fonts/A b.ttf")).unwrap(),
            b"font"
        );
        assert!(!into.path().join("install.sh").exists(), "{shape}");
    }
}

#[test]
fn what_other_systems_leave_in_a_zip_is_passed_over() {
    let dir = tempfile::tempdir().unwrap();
    let files: [(&str, &[u8]); 5] = [
        ("__MACOSX/Solo/._theme.toml", b"junk"),
        ("__MACOSX/theme.toml", b"junk"),
        ("Solo/", b""),
        // Windows' own zips may use backslashes.
        ("Solo\\theme.toml", THEME),
        ("Solo\\view\\a.toml", b"a"),
    ];
    fs::write(dir.path().join("Solo.zip"), zip("", &files)).unwrap();
    let item = only(dir.path());
    let look = item.look("theme.toml", &[("theme.toml", 1024)]).unwrap();
    assert_eq!(look.bodies["theme.toml"], THEME);
    assert_eq!((look.root.as_str(), look.commit.as_str()), ("Solo", ""));
    let into = tempfile::tempdir().unwrap();
    item.unpack(&look.root, into.path(), &rules()).unwrap();
    assert!(into.path().join("view/a.toml").is_file());
}

#[test]
fn files_without_a_folder_on_top_are_read_too() {
    let dir = tempfile::tempdir().unwrap();
    let files: [(&str, &[u8]); 2] = [("theme.toml", THEME), ("a/theme.toml", b"no")];
    fs::write(dir.path().join("Bare.zip"), zip("", &files)).unwrap();
    let look = only(dir.path())
        .look("theme.toml", &[("theme.toml", 1024)])
        .unwrap();
    assert_eq!((look.root.as_str(), look.top.as_str()), ("", ""));
    assert_eq!(look.bodies["theme.toml"], THEME);
}

#[test]
fn a_cut_short_or_wrong_file_says_what_is_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let noise: Vec<u8> = (0..40_000u32)
        .flat_map(|n| n.wrapping_mul(2_654_435_761).to_le_bytes())
        .collect();
    let files: [(&str, &[u8]); 2] = [("s/theme.toml", THEME), ("s/big.png", &noise)];
    let look = |name: &str, body: &[u8]| {
        let at = dir.path().join(name);
        fs::write(&at, body).unwrap();
        let item = only(dir.path());
        let into = tempfile::tempdir().unwrap();
        let result = item
            .look("theme.toml", &[("theme.toml", 1024)])
            .and_then(|l| item.unpack(&l.root, into.path(), &rules()));
        fs::remove_file(at).unwrap();
        result
    };
    let (whole_zip, whole_tar) = (zip("", &files), tarball("", &files));
    assert_eq!(look("a.zip", &whole_zip), Ok(()));
    assert_eq!(look("a.tar.gz", &whole_tar), Ok(()));
    let damaged = Err("store.damaged");
    assert_eq!(look("a.zip", &whole_zip[..whole_zip.len() / 2]), damaged);
    assert_eq!(look("a.tar.gz", &whole_tar[..whole_tar.len() / 2]), damaged);
    let mut changed = whole_zip.clone();
    let at = changed.len() / 2;
    changed[at] ^= 0xff;
    assert_eq!(look("a.zip", &changed), damaged, "checksum");
    assert_eq!(look("a.zip", b"not a zip"), damaged);
    let other = zip("", &[("s/theme.xml", b"x")]);
    assert_eq!(look("a.zip", &other), Err("store.invalid"), "no theme");
}

#[test]
fn a_path_leaving_the_archive_refuses_it_all_and_links_are_never_made() {
    let dir = tempfile::tempdir().unwrap();
    for evil in ["s/../../etc/x.toml", "/etc/x.toml", "s\\..\\..\\x.toml"] {
        let files: [(&str, &[u8]); 2] = [("s/theme.toml", THEME), (evil, b"x")];
        fs::write(dir.path().join("e.zip"), zip("", &files)).unwrap();
        let refused = only(dir.path()).look("theme.toml", &[]).err();
        assert_eq!(refused, Some("store.invalid"), "{evil}");
    }
    fs::remove_file(dir.path().join("e.zip")).unwrap();
    let theme = dir.path().join("Solo");
    fs::create_dir_all(&theme).unwrap();
    fs::write(theme.join("theme.toml"), THEME).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", theme.join("link.toml")).unwrap();
    let item = only(dir.path());
    let into = tempfile::tempdir().unwrap();
    item.unpack("", into.path(), &rules()).unwrap();
    assert!(!into.path().join("link.toml").exists());
    let strict = Rules {
        strict: true,
        ..rules()
    };
    let into = tempfile::tempdir().unwrap();
    assert_eq!(item.unpack("", into.path(), &strict), Err("store.invalid"));
}

#[test]
fn the_limits_hold_in_every_shape() {
    let dir = tempfile::tempdir().unwrap();
    let big = vec![b'a'; 2 << 20];
    let files: [(&str, &[u8]); 2] = [("s/theme.toml", THEME), ("s/big.png", &big)];
    let too_big = Err("store.too_big");
    let check = |item: Item| {
        let root = item.look("theme.toml", &[]).unwrap().root;
        let into = tempfile::tempdir().unwrap();
        assert_eq!(item.unpack(&root, into.path(), &rules()), too_big);
        let few = Rules {
            entries: 1,
            bytes: 8 << 20,
            ..rules()
        };
        let into = tempfile::tempdir().unwrap();
        assert_eq!(item.unpack(&root, into.path(), &few), too_big);
    };
    fs::write(dir.path().join("s.zip"), zip("", &files)).unwrap();
    check(only(dir.path()));
    fs::remove_file(dir.path().join("s.zip")).unwrap();
    fs::write(dir.path().join("s.tar.gz"), tarball("", &files)).unwrap();
    check(only(dir.path()));
    fs::remove_file(dir.path().join("s.tar.gz")).unwrap();
    for (name, body) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    check(only(dir.path()));
}

#[test]
fn a_changed_file_has_another_stamp_and_a_missing_one_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("Solo.zip");
    fs::write(&at, zip("", &[("theme.toml", THEME)])).unwrap();
    let item = only(dir.path());
    let before = item.stamp();
    assert_eq!(before, only(dir.path()).stamp());
    fs::write(&at, zip("", &[("theme.toml", b"name = \"Solo 2\"\n")])).unwrap();
    assert_ne!(before, only(dir.path()).stamp());
    fs::remove_file(&at).unwrap();
    let gone = item.look("theme.toml", &[]).err();
    assert_eq!(gone, Some("screens.card_gone"));
}

#[test]
fn the_digest_is_the_file_s() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.tar.gz"), "abc").unwrap();
    assert_eq!(
        only(dir.path()).digest().unwrap(),
        "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    fs::remove_file(dir.path().join("a.tar.gz")).unwrap();
    fs::create_dir(dir.path().join("t")).unwrap();
    fs::write(dir.path().join("t/theme.toml"), THEME).unwrap();
    assert_eq!(only(dir.path()).digest().unwrap(), "", "a folder has none");
}
