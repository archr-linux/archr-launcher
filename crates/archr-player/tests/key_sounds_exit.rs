//! Leaving the app with the key sounds' output open: SDL_Quit (the app's
//! `Sdl` dropped last) closes every audio device still open. When the
//! mixer thread was still closing the same device, both joined its thread
//! and the app hung on a black screen (RG43V Pro, 0.16.2, gdb: main in
//! SDL_AudioQuit > close_audio_device > SDL_WaitThread). Dropping the
//! [`Mixer`] must leave the output closed before it returns.
use archr_player::clicks::{ClickOut, Mixer};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn sound() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes/default/sounds/back.ogg")
}

#[test]
fn dropping_the_mixer_closes_the_output_before_it_returns() {
    std::env::set_var("SDL_AUDIODRIVER", "dummy");
    let file = sound();
    assert!(file.is_file(), "{}", file.display());
    for round in 0..5 {
        let mut mixer = Mixer::new();
        mixer.play(&file, 50);
        let deadline = Instant::now() + Duration::from_secs(5);
        while sdl2::mixer::query_spec().is_err() {
            assert!(Instant::now() < deadline, "round {round}: never opened");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(mixer);
        assert!(
            sdl2::mixer::query_spec().is_err(),
            "round {round}: the output is still open after the Mixer is dropped"
        );
    }
}
