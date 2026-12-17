use archr_playerd::ending::Ending;
use archr_playerd::engine::EngineEvent;

fn eof() -> Option<EngineEvent> {
    Some(EngineEvent::EndOfFile { error: None })
}

/// mpv's end of file is reported once, and the idle that follows it is
/// not a second end.
#[test]
fn end_of_file_then_idle_is_one_end() {
    let mut e = Ending::default();
    e.opened();
    assert_eq!(e.end_file(None), eof());
    assert_eq!(e.idle(false), None);
}

/// mpv went idle with the file never reported over (a length that lies):
/// the idle is its end.
#[test]
fn idle_without_end_of_file_ends_the_file() {
    let mut e = Ending::default();
    e.opened();
    assert_eq!(e.idle(false), eof());
    assert_eq!(e.idle(false), None, "once");
}

/// The idle left by a stop is not the end of the file opened after it.
#[test]
fn idle_of_a_stop_is_not_the_next_file_end() {
    let mut e = Ending::default();
    e.opened();
    e.stopped();
    assert_eq!(e.idle(false), None);
    e.opened();
    // mpv already has the new entry.
    assert_eq!(e.idle(true), None);
    assert_eq!(
        e.end_file(Some("x".into())),
        Some(EngineEvent::EndOfFile {
            error: Some("x".into())
        })
    );
}
