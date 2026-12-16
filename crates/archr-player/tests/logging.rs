//! The app's log lines reach stderr (start_archplayer.sh's stderr is
//! /var/log/exec.log on the console): warnings and the info lines the
//! screens write when a lookup fails ("Archer Player: vod: ..."); debug
//! lines (a cover or a tag that could not be read) stay out.
use archr_player::logging::line;
use log::Level;

#[test]
fn info_and_warnings_are_written_debug_is_not() {
    assert_eq!(
        line(Level::Info, &format_args!("Archer Player: vod: timed out")).as_deref(),
        Some("archr-player: Archer Player: vod: timed out")
    );
    assert_eq!(
        line(Level::Warn, &format_args!("Archer Player: net queue full")).as_deref(),
        Some("archr-player: Archer Player: net queue full")
    );
    assert_eq!(line(Level::Debug, &format_args!("cover of x: y")), None);
    assert_eq!(line(Level::Trace, &format_args!("z")), None);
}

#[test]
fn secret_values_never_logged() {
    use archr_player::keys::{Keys, Secret, Service};
    let value = "pub_0123456789abcdefghij0123456789";
    let mut keys = Keys::default();
    keys.set(Service::NewsData, Some(Secret::new(value.into())));
    let text = line(
        Level::Info,
        &format_args!("Archer Player: news: GET /api?apikey={value} failed"),
    )
    .unwrap();
    assert_eq!(
        text,
        "archr-player: Archer Player: news: GET /api?apikey=<removed> failed"
    );
    // A key that is replaced or cleared is no longer hidden (and the new
    // one is).
    let other = "0123456789abcdef0123456789abcdef";
    keys.set(Service::NewsData, Some(Secret::new(other.into())));
    let text = line(Level::Warn, &format_args!("{value} {other}")).unwrap();
    assert_eq!(text, format!("archr-player: {value} <removed>"));
    keys.set(Service::NewsData, None);
    assert_eq!(
        line(Level::Warn, &format_args!("{other}")).as_deref(),
        Some(format!("archr-player: {other}").as_str())
    );
}
