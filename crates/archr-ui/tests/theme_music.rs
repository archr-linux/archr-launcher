//! A theme's background music (`music`) and sounds (`[sounds]`) as a theme
//! and its options choose them (docs/temas.md, Sons; Música do tema): the
//! file each event asks for, and the music of each choice and view.
use archr_ui::{
    sounds::{Event, Sounds},
    Theme,
};
use std::path::Path;

const THEME: &str = r#"
music = "$musica"
collections = "last"

[vars]
musica = "music/bgm.ogg"
anda = "sounds/a/scroll.ogg"

[sounds]
move = "$anda"
select = "sounds/a/select.ogg"
favorite = ""

[options.som]
name = { en = "Sounds", pt_BR = "Sons" }
default = "a"
choices.a = { name = { en = "A" } }
choices.b = { name = { en = "B" }, vars = { anda = "sounds/b/scroll.ogg", musica = "" } }

[view.quieta]
name = "Quieta"
music = ""
"#;

fn theme(dir: &Path) -> Theme {
    for f in [
        "music/bgm.ogg",
        "sounds/a/scroll.ogg",
        "sounds/a/select.ogg",
        "sounds/b/scroll.ogg",
    ] {
        let path = dir.join(f);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"OggS").unwrap();
    }
    std::fs::write(dir.join("theme.toml"), THEME).unwrap();
    Theme::load(dir)
}

#[test]
fn each_event_asks_for_the_file_its_choice_names() {
    let dir = tempfile::tempdir().unwrap();
    let theme = theme(dir.path());
    let base = Sounds::default();
    let sounds = Sounds::from_table(dir.path(), &theme.sounds, &base);
    let at = |s: &Sounds, e| {
        s.event(e)
            .map(|p| p.strip_prefix(dir.path().canonicalize().unwrap()).unwrap().to_owned())
    };
    assert_eq!(at(&sounds, Event::Move), Some("sounds/a/scroll.ogg".into()));
    assert_eq!(at(&sounds, Event::Select), Some("sounds/a/select.ogg".into()));
    assert_eq!(at(&sounds, Event::Favorite), None, "\"\" silences it");
    let b = theme.with_options(&[("som".into(), "b".into())]);
    let sounds = Sounds::from_table(dir.path(), &b.sounds, &base);
    assert_eq!(at(&sounds, Event::Move), Some("sounds/b/scroll.ogg".into()));
}

#[test]
fn the_music_follows_the_choice_and_the_view() {
    let dir = tempfile::tempdir().unwrap();
    let mut theme = theme(dir.path());
    assert!(theme.collections_last);
    theme.active_view = "lista".into();
    assert_eq!(theme.music(), Some("music/bgm.ogg"), "the theme's");
    let file = archr_ui::sounds::music_file(dir.path(), theme.music().unwrap());
    assert!(file.is_some_and(|f| f.ends_with("music/bgm.ogg")));
    let mut quiet = theme.clone();
    quiet.active_view = "quieta".into();
    assert_eq!(quiet.music(), None, "the view's own: none");
    let b = theme.with_options(&[("som".into(), "b".into())]);
    assert_eq!(b.music(), None, "the choice without music");
    assert!(archr_ui::sounds::music_file(dir.path(), "../outside.ogg").is_none());
}
