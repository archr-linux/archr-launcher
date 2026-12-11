//! The app's log lines reach stderr (start_archplayer.sh's stderr is
//! /var/log/exec.log on the console): warnings and the info lines the
//! screens write when a lookup fails ("Arch Player: vod: ..."); debug
//! lines (a cover or a tag that could not be read) stay out.
use archr_player::logging::line;
use log::Level;

#[test]
fn info_and_warnings_are_written_debug_is_not() {
    assert_eq!(
        line(Level::Info, &format_args!("Arch Player: vod: timed out")).as_deref(),
        Some("archr-player: Arch Player: vod: timed out")
    );
    assert_eq!(
        line(Level::Warn, &format_args!("Arch Player: net queue full")).as_deref(),
        Some("archr-player: Arch Player: net queue full")
    );
    assert_eq!(line(Level::Debug, &format_args!("cover of x: y")), None);
    assert_eq!(line(Level::Trace, &format_args!("z")), None);
}
