//! The library scan, the tag reader and the index (F032-F035): the bounds
//! KPlayer keeps (depth 8, 50 KB, 4096 items), hostile names and tags, the
//! reuse of unchanged entries and the groupings the library screens use.
use archr_player::library::{
    kind_of, read_tags, scan, scan_with, Entry, Index, MediaKind, Tags, AUDIO, MAX_DEPTH,
    MAX_ITEMS, MIN_BYTES, VIDEO,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// A file of `size` bytes that takes no disk (sparse).
fn sparse(path: &Path, size: u64) {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).unwrap();
    }
    fs::File::create(path).unwrap().set_len(size).unwrap();
}

/// A tag reader that never opens the file: the bounds tests do not need
/// tags, and 4096 lofty probes of zeros would only slow them down.
fn no_tags(path: &Path) -> Tags {
    Tags::from_name(path)
}

fn scan_fast(roots: &[PathBuf]) -> Index {
    scan_with(
        roots,
        &Index::default(),
        &AtomicBool::new(false),
        &mut no_tags,
    )
}

fn names(index: &Index) -> Vec<String> {
    let mut v: Vec<String> = index
        .entries
        .iter()
        .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn extensions_are_kplayer_list() {
    assert_eq!(AUDIO, ["mp3", "flac", "ogg", "wav", "m4a", "aac", "opus"]);
    assert_eq!(
        VIDEO,
        ["mp4", "mkv", "avi", "mov", "webm", "m4v", "mpg", "mpeg", "ts", "flv", "wmv"]
    );
    assert_eq!(kind_of(Path::new("/a/b.MP3")), Some(MediaKind::Audio));
    assert_eq!(kind_of(Path::new("/a/b.Opus")), Some(MediaKind::Audio));
    assert_eq!(kind_of(Path::new("/a/b.mkv")), Some(MediaKind::Video));
    assert_eq!(kind_of(Path::new("/a/b.wmv")), Some(MediaKind::Video));
    assert_eq!(kind_of(Path::new("/a/b.m3u8")), Some(MediaKind::Playlist));
    assert_eq!(kind_of(Path::new("/a/b.txt")), None);
    assert_eq!(kind_of(Path::new("/a/mp3")), None);
    assert_eq!(MAX_DEPTH, 8);
    assert_eq!(MIN_BYTES, 50 * 1024);
    assert_eq!(MAX_ITEMS, 4096);
}

#[test]
fn skips_files_under_50_kb() {
    let t = tempfile::tempdir().unwrap();
    sparse(&t.path().join("small.mp3"), MIN_BYTES - 1);
    sparse(&t.path().join("big.mp3"), MIN_BYTES);
    sparse(&t.path().join("notes.txt"), MIN_BYTES * 2);
    sparse(&t.path().join(".hidden.mp3"), MIN_BYTES * 2);
    let index = scan_fast(&[t.path().to_path_buf()]);
    assert_eq!(names(&index), ["big.mp3"]);
    assert_eq!(index.entries[0].size, MIN_BYTES);
}

#[test]
fn stops_at_depth_8() {
    let t = tempfile::tempdir().unwrap();
    // A file at every depth, from the root (0) down to 11.
    let mut dir = t.path().to_path_buf();
    for depth in 0..12 {
        sparse(&dir.join(format!("d{depth:02}.mp3")), MIN_BYTES);
        dir = dir.join(format!("level{}", depth + 1));
    }
    let index = scan_fast(&[t.path().to_path_buf()]);
    let want: Vec<String> = (0..=MAX_DEPTH).map(|d| format!("d{d:02}.mp3")).collect();
    assert_eq!(names(&index), want);
}

#[test]
fn stops_at_4096_items() {
    let t = tempfile::tempdir().unwrap();
    for i in 0..MAX_ITEMS + 50 {
        sparse(&t.path().join(format!("f{i:05}.mp3")), MIN_BYTES);
    }
    let roots = [t.path().to_path_buf()];
    let index = scan_fast(&roots);
    assert_eq!(index.entries.len(), MAX_ITEMS);

    // A scan stopped from outside hands back what it was given, untouched.
    let previous = Index {
        entries: index.entries[..3].to_vec(),
    };
    let stopped = scan_with(&roots, &previous, &AtomicBool::new(true), &mut no_tags);
    assert_eq!(stopped, previous);
}

#[test]
fn does_not_follow_symlink_loops() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a");
    sparse(&a.join("song.mp3"), MIN_BYTES);
    sparse(&a.join("deep/clip.mkv"), MIN_BYTES);
    std::os::unix::fs::symlink(t.path(), a.join("deep/up")).unwrap();
    std::os::unix::fs::symlink(&a, t.path().join("b")).unwrap();
    std::os::unix::fs::symlink(a.join("deep/self"), a.join("deep/self")).unwrap();
    // The same tree given twice, once through the link, is still one tree.
    let index = scan_fast(&[t.path().to_path_buf(), t.path().join("b")]);
    assert_eq!(names(&index), ["clip.mkv", "song.mp3"]);
}

#[test]
fn non_utf8_name_is_kept_and_shown_lossy() {
    use std::os::unix::ffi::OsStrExt;
    let t = tempfile::tempdir().unwrap();
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9 \xff.mp3");
    let path = t.path().join(name);
    sparse(&path, MIN_BYTES);
    let index = scan_fast(&[t.path().to_path_buf()]);
    assert_eq!(index.entries.len(), 1);
    assert_eq!(index.entries[0].path, path);
    assert_eq!(index.entries[0].title, "caf\u{fffd} \u{fffd}");

    // The name survives the index file byte for byte.
    let file = t.path().join("cfg/library.json");
    index.save(&file).unwrap();
    let back = Index::load(&file);
    assert_eq!(back, index);
    assert_eq!(back.entries[0].path, path);
}

#[test]
fn id3v1_only_file_has_title() {
    let tags = read_tags(&fixtures().join("id3v1.mp3"));
    assert_eq!(tags.title, "V1 Title");
    assert_eq!(tags.artist.as_deref(), Some("V1 Artist"));
    assert_eq!(tags.album.as_deref(), Some("V1 Album"));
    assert_eq!(tags.track, Some(7));
    assert_eq!(tags.duration, Some(8));

    let tags = read_tags(&fixtures().join("id3v23.mp3"));
    assert_eq!(tags.title, "V23 Title");
    assert_eq!(tags.artist.as_deref(), Some("V23 Artist"));
    assert_eq!(tags.track, Some(1));
    // The APIC frame is seen without being read.
    assert!(tags.has_picture);
    assert!(!read_tags(&fixtures().join("id3v1.mp3")).has_picture);

    // A 20 MB picture before the title: skipped, the title still read.
    let t = tempfile::tempdir().unwrap();
    let synchsafe = |n: usize| {
        [
            (n >> 21) as u8 & 0x7f,
            (n >> 14) as u8 & 0x7f,
            (n >> 7) as u8 & 0x7f,
            n as u8 & 0x7f,
        ]
    };
    let mut apic = b"\0image/png\0\x03\0".to_vec();
    apic.resize(20 * 1024 * 1024, 0x89);
    let title = b"\0Big Picture";
    let mut frames = Vec::new();
    frames.extend_from_slice(b"APIC");
    frames.extend_from_slice(&(apic.len() as u32).to_be_bytes());
    frames.extend_from_slice(&[0, 0]);
    frames.extend_from_slice(&apic);
    frames.extend_from_slice(b"TIT2");
    frames.extend_from_slice(&(title.len() as u32).to_be_bytes());
    frames.extend_from_slice(&[0, 0]);
    frames.extend_from_slice(title);
    let mut file = b"ID3\x03\x00\x00".to_vec();
    file.extend_from_slice(&synchsafe(frames.len()));
    file.extend_from_slice(&frames);
    file.extend_from_slice(&fs::read(fixtures().join("id3v1.mp3")).unwrap());
    let path = t.path().join("cover.mp3");
    fs::write(&path, file).unwrap();
    let tags = read_tags(&path);
    assert_eq!(tags.title, "Big Picture");
    assert!(tags.has_picture);
}

#[test]
fn flac_ogg_m4a_opus_tags_read() {
    for name in [
        "tagged.flac",
        "tagged.ogg",
        "tagged.m4a",
        "tagged.opus",
        "tagged.wav",
    ] {
        let tags = read_tags(&fixtures().join(name));
        assert_eq!(tags.title, "Fixture Title", "{name}");
        assert_eq!(tags.artist.as_deref(), Some("Fixture Artist"), "{name}");
        assert_eq!(tags.album.as_deref(), Some("Fixture Album"), "{name}");
        assert!(
            tags.duration.is_some_and(|d| d >= 1),
            "{name}: {:?}",
            tags.duration
        );
        if name != "tagged.wav" {
            assert_eq!(tags.track, Some(3), "{name}");
        }
    }
    assert!(read_tags(&fixtures().join("tagged.flac")).has_picture);
    assert!(!read_tags(&fixtures().join("tagged.ogg")).has_picture);
    // A silent clip: lofty wants an audio track for the properties, the
    // title is read all the same.
    assert_eq!(read_tags(&fixtures().join("clip.mp4")).title, "Video Title");
    // Matroska has no lofty reader: the file name stands in.
    assert_eq!(read_tags(&fixtures().join("clip.mkv")).title, "clip");
}

#[test]
fn broken_tag_falls_back_to_file_name() {
    let t = tempfile::tempdir().unwrap();
    // An ID3v2 header that claims a 256 MB tag, then junk.
    let mut bytes = b"ID3\x04\x00\x00\x7f\x7f\x7f\x7fTIT2\xff\xff\xff\xff\x00\x00".to_vec();
    bytes.resize(MIN_BYTES as usize + 10, 0xA5);
    let path = t.path().join("Broken Song.mp3");
    fs::write(&path, &bytes).unwrap();
    let tags = read_tags(&path);
    assert_eq!(tags.title, "Broken Song");
    assert_eq!(tags.artist, None);

    // An empty file and a missing one: the name, no panic.
    let empty = t.path().join("Empty One.flac");
    fs::write(&empty, b"").unwrap();
    assert_eq!(read_tags(&empty).title, "Empty One");
    assert_eq!(read_tags(&t.path().join("Gone.ogg")).title, "Gone");
}

#[test]
fn rescan_reuses_unchanged_entries() {
    let t = tempfile::tempdir().unwrap();
    for f in fs::read_dir(fixtures()).unwrap() {
        let f = f.unwrap().path();
        if f.extension().is_some_and(|e| e != "sh") {
            fs::copy(&f, t.path().join(f.file_name().unwrap())).unwrap();
        }
    }
    let roots = [t.path().to_path_buf()];
    let stop = AtomicBool::new(false);
    let mut calls = 0;
    let mut counting = |p: &Path| {
        calls += 1;
        read_tags(p)
    };
    let first = scan_with(&roots, &Index::default(), &stop, &mut counting);
    assert_eq!(first.entries.len(), 9);
    assert_eq!(calls, 9);
    let kinds = |i: &Index, k: MediaKind| i.entries.iter().filter(|e| e.kind == k).count();
    assert_eq!(kinds(&first, MediaKind::Video), 2);
    assert_eq!(kinds(&first, MediaKind::Audio), 7);

    calls = 0;
    let mut counting = |p: &Path| {
        calls += 1;
        read_tags(p)
    };
    let second = scan_with(&roots, &first, &stop, &mut counting);
    assert_eq!(calls, 0, "unchanged files must not be read again");
    assert_eq!(second, first);

    // One file grows, one is deleted: one read, one entry gone.
    let mut grown = fs::read(t.path().join("tagged.ogg")).unwrap();
    grown.extend_from_slice(&[0; 16]);
    fs::write(t.path().join("tagged.ogg"), grown).unwrap();
    fs::remove_file(t.path().join("clip.mkv")).unwrap();
    calls = 0;
    let mut counting = |p: &Path| {
        calls += 1;
        read_tags(p)
    };
    let third = scan_with(&roots, &second, &stop, &mut counting);
    assert_eq!(calls, 1);
    assert_eq!(third.entries.len(), 8);

    // The real entry point reads the same thing.
    assert_eq!(scan(&roots, &Index::default(), &stop), third);
}

fn entry(name: &str, artist: &str, album: &str, track: u16, title: &str) -> Entry {
    Entry {
        path: PathBuf::from(format!("/m/{name}")),
        kind: MediaKind::Audio,
        size: MIN_BYTES,
        mtime: 0,
        title: title.into(),
        artist: Some(artist.into()),
        album: Some(album.into()),
        track: Some(track),
        genre: None,
        year: None,
        duration: Some(60),
        has_picture: false,
        has_lyrics: false,
    }
}

fn sample() -> Index {
    let mut untagged = entry("loose.mp3", "", "", 0, "loose");
    untagged.artist = None;
    untagged.album = None;
    untagged.track = None;
    Index {
        entries: vec![
            entry("3.mp3", "The Band", "One", 3, "Song Three"),
            entry("1.mp3", "the band", "ONE", 1, "Song One"),
            entry("2.mp3", "THE BAND", "one", 2, "Song Two"),
            entry("x.mp3", "Other", "Solo", 1, "Alone"),
            untagged,
        ],
    }
}

#[test]
fn artists_and_albums_group_case_insensitively() {
    let index = sample();
    assert_eq!(index.artists(), [("Other", 1), ("The Band", 3)]);
    let albums = index.albums();
    assert_eq!(albums.len(), 2);
    assert_eq!(
        (albums[0].artist, albums[0].album, albums[0].tracks),
        ("The Band", "One", 3)
    );
    assert_eq!(
        (albums[1].artist, albums[1].album, albums[1].tracks),
        ("Other", "Solo", 1)
    );
    // Ordered by track number, whatever the case the caller writes.
    assert_eq!(index.album_tracks("the BAND", "one"), [1, 2, 0]);
    assert_eq!(index.album_tracks("Other", "Solo"), [3]);
    assert!(index.album_tracks("Nobody", "None").is_empty());
}

#[test]
fn search_matches_artist_and_title() {
    let index = sample();
    assert_eq!(index.search("BAND"), [0, 1, 2]);
    assert_eq!(index.search("song two"), [2]);
    assert_eq!(index.search("solo"), [3]);
    assert_eq!(index.search("loose.MP3"), [4]);
    assert_eq!(index.search(""), [0, 1, 2, 3, 4]);
    assert!(index.search("zzz").is_empty());
}

#[test]
fn m3u_listed_as_playlist() {
    let t = tempfile::tempdir().unwrap();
    // A playlist is a few lines of text: the 50 KB floor is for media.
    fs::write(t.path().join("mix.m3u"), "#EXTM3U\nsong.mp3\n").unwrap();
    fs::write(t.path().join("mix2.M3U8"), "#EXTM3U\n").unwrap();
    sparse(&t.path().join("song.mp3"), MIN_BYTES);
    let index = scan_fast(&[t.path().to_path_buf()]);
    assert_eq!(names(&index), ["mix.m3u", "mix2.M3U8", "song.mp3"]);
    let kind = |n: &str| {
        index
            .entries
            .iter()
            .find(|e| e.path.ends_with(n))
            .map(|e| e.kind)
    };
    assert_eq!(kind("mix.m3u"), Some(MediaKind::Playlist));
    assert_eq!(kind("mix2.M3U8"), Some(MediaKind::Playlist));
    assert_eq!(kind("song.mp3"), Some(MediaKind::Audio));
}

#[test]
fn genre_and_year_read_from_tags() {
    use lofty::config::WriteOptions;
    use lofty::prelude::*;
    use lofty::tag::Tag;
    // ID3v1's year field ("2026"; its genre byte 255 is none).
    let v1 = read_tags(&fixtures().join("id3v1.mp3"));
    assert_eq!(v1.year, Some(2026));
    assert_eq!(v1.genre, None);
    let t = tempfile::tempdir().unwrap();
    for name in ["tagged.flac", "id3v23.mp3", "tagged.ogg", "tagged.m4a"] {
        let path = t.path().join(name);
        fs::copy(fixtures().join(name), &path).unwrap();
        let mut file = lofty::read_from_path(&path).unwrap();
        if file.primary_tag().is_none() {
            file.insert_tag(Tag::new(file.primary_tag_type()));
        }
        let tag = file.primary_tag_mut().unwrap();
        tag.set_genre(" MPB ".into());
        tag.set_year(1974);
        tag.save_to_path(&path, WriteOptions::default()).unwrap();
        let tags = read_tags(&path);
        assert_eq!(tags.genre.as_deref(), Some("MPB"), "{name}");
        assert_eq!(tags.year, Some(1974), "{name}");
        let title = if name == "id3v23.mp3" {
            "V23 Title"
        } else {
            "Fixture Title"
        };
        assert_eq!(tags.title, title, "{name}");
    }
}

#[test]
fn old_index_format_shows_at_once_then_rereads_tags() {
    let t = tempfile::tempdir().unwrap();
    let music = t.path().join("music");
    fs::create_dir_all(&music).unwrap();
    let song = music.join("tagged.flac");
    fs::copy(fixtures().join("tagged.flac"), &song).unwrap();
    let meta = fs::metadata(&song).unwrap();
    use std::os::unix::fs::MetadataExt;
    let mtime = meta.mtime() * 1_000_000_000 + meta.mtime_nsec();
    // An index written before genre and year were kept (format 1).
    let file = t.path().join("library.json");
    let old = serde_json::json!({
        "format": 1,
        "entries": [{
            "path": song, "kind": "audio", "size": meta.len(), "mtime": mtime,
            "title": "Old Title", "artist": "Old Artist"
        }]
    });
    fs::write(&file, old.to_string()).unwrap();
    let loaded = Index::load(&file);
    assert_eq!(loaded.entries.len(), 1, "the old library shows at once");
    assert_eq!(loaded.entries[0].title, "Old Title");

    // The next scan reads the tags of every old entry again.
    let mut calls = 0;
    let mut reader = |p: &Path| {
        calls += 1;
        Tags {
            genre: Some("MPB".into()),
            year: Some(1974),
            ..read_tags(p)
        }
    };
    let fresh = scan_with(&[music], &loaded, &AtomicBool::new(false), &mut reader);
    assert_eq!(calls, 1);
    assert_eq!(fresh.entries[0].title, "Fixture Title");
    assert_ne!(fresh, loaded);

    // Saved in the new format, genre and year come back.
    fresh.save(&file).unwrap();
    let back = Index::load(&file);
    assert_eq!(back, fresh);
    assert_eq!(back.entries[0].genre.as_deref(), Some("MPB"));
    assert_eq!(back.entries[0].year, Some(1974));
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"format\":2"), "{text}");
}

#[test]
fn bit_depth_is_the_files() {
    use archr_player::fixture::flac_header;
    use archr_player::library::tags::bit_depth;
    // The fixtures: a 16-bit FLAC and WAV; lossy files have no depth.
    assert_eq!(bit_depth(&fixtures().join("tagged.flac")), Some(16));
    assert_eq!(bit_depth(&fixtures().join("tagged.wav")), Some(16));
    for lossy in ["id3v23.mp3", "tagged.ogg", "tagged.opus"] {
        assert_eq!(bit_depth(&fixtures().join(lossy)), None, "{lossy}");
    }
    // A 24-bit FLAC (what FFmpeg decodes as s32) reads 24.
    let dir = tempfile::tempdir().unwrap();
    let flac24 = dir.path().join("hi-res.flac");
    let mut bytes = flac_header(96_000, 2, 24, 96_000 * 60);
    bytes.resize(bytes.len() + 4096, 0);
    fs::write(&flac24, bytes).unwrap();
    assert_eq!(bit_depth(&flac24), Some(24));
    // Missing or not audio: none, and no panic.
    assert_eq!(bit_depth(&dir.path().join("missing.flac")), None);
    let junk = dir.path().join("junk.flac");
    fs::write(&junk, b"not a flac at all").unwrap();
    assert_eq!(bit_depth(&junk), None);
}
