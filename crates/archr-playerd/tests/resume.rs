use archr_player_proto::{Item, Kind};
use archr_playerd::resume::{ResumeStore, VIDEO_HISTORY};
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("archr-resume-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d.join("arch-player").join("resume.json")
}

fn item(path: &str) -> Item {
    Item {
        path: path.into(),
        title: None,
        artist: None,
        album: None,
        headers: Vec::new(),
    }
}

#[test]
fn video_history_keeps_32() {
    let path = tmp("history");
    let mut s = ResumeStore::load(&path);
    for i in 0..40 {
        s.record(
            &item(&format!("/v/{i}.mp4")),
            Kind::Video,
            60.0,
            Some(600.0),
        );
    }
    s.save().unwrap();
    let s = ResumeStore::load(&path);
    let kept = (0..40)
        .filter(|i| s.video_at(&format!("/v/{i}.mp4")).is_some())
        .count();
    assert_eq!(kept, VIDEO_HISTORY);
    assert_eq!(s.video_at("/v/39.mp4"), Some(60.0));
    assert_eq!(s.video_at("/v/0.mp4"), None);
}

#[test]
fn video_resets_at_95_percent() {
    let mut s = ResumeStore::load(&tmp("95"));
    s.record(&item("/v/a.mp4"), Kind::Video, 300.0, Some(600.0));
    assert_eq!(s.video_at("/v/a.mp4"), Some(300.0));
    s.record(&item("/v/a.mp4"), Kind::Video, 570.0, Some(600.0));
    assert_eq!(s.video_at("/v/a.mp4"), None);
}

#[test]
fn video_below_5_s_not_resumed() {
    let mut s = ResumeStore::load(&tmp("5s"));
    s.record(&item("/v/a.mp4"), Kind::Video, 4.9, Some(600.0));
    assert_eq!(s.video_at("/v/a.mp4"), None);
}

#[test]
fn corrupt_file_loads_empty() {
    let path = tmp("corrupt");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{\"last\": [not json").unwrap();
    let mut s = ResumeStore::load(&path);
    assert!(s.last().is_none());
    s.record(&item("/m/a.flac"), Kind::Music, 42.0, Some(200.0));
    s.save().unwrap();
    let s = ResumeStore::load(&path);
    let (it, kind, pos) = s.last().unwrap();
    assert_eq!(
        (it.path.as_str(), kind, pos),
        ("/m/a.flac", Kind::Music, 42.0)
    );
}

#[test]
fn drop_missing_removes_deleted_paths() {
    let mut s = ResumeStore::load(&tmp("missing"));
    s.record(&item("/v/here.mp4"), Kind::Video, 60.0, Some(600.0));
    s.record(&item("/v/gone.mp4"), Kind::Video, 60.0, Some(600.0));
    s.record(&item("/m/gone.flac"), Kind::Music, 10.0, None);
    s.drop_missing(|p| p.contains("here"));
    assert_eq!(s.video_at("/v/here.mp4"), Some(60.0));
    assert_eq!(s.video_at("/v/gone.mp4"), None);
    assert!(s.last().is_none());
}
