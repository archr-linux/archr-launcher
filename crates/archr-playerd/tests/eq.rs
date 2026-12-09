use archr_playerd::eq::{filter, PRESETS};

#[test]
fn eighteen_presets_with_unique_ids() {
    let mut ids: Vec<&str> = PRESETS.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), 18);
    assert_eq!(&ids[..3], ["flat", "classical", "club"]);
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 18);
}

#[test]
fn flat_means_no_filter() {
    assert_eq!(filter("flat"), Some(None));
}

#[test]
fn rock_filter_has_ten_bands_and_preamp() {
    let rock = PRESETS.iter().find(|p| p.id == "rock").unwrap();
    // VLC 3 equalizer_presets.h, verbatim.
    assert_eq!(rock.preamp, 5.0);
    assert_eq!(
        rock.gains,
        [8.0, 4.8, -5.6, -8.0, -3.2, 4.0, 8.8, 11.2, 11.2, 11.2]
    );
    let f = filter("rock").unwrap().unwrap();
    assert!(f.starts_with("lavfi=["), "{f}");
    for band in [
        "f=31:", "f=63:", "f=125:", "f=250:", "f=500:", "f=1000:", "f=2000:", "f=4000:", "f=8000:",
        "f=16000:",
    ] {
        assert!(f.contains(band), "{band} missing in {f}");
    }
    assert_eq!(f.matches("equalizer=").count(), 10);
    assert!(f.contains("f=31:t=o:w=1:g=8.0"), "{f}");
    // VLC's output is x0.25 (-12 dB) against its preamp: 5 dB there is -7 dB here.
    assert!(f.contains("volume=-7.0dB"), "{f}");
}

#[test]
fn unknown_preset_is_none() {
    assert_eq!(filter("loudness-war"), None);
}
