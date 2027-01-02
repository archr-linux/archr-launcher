//! The notice of new files on the games card.
use archr_launcher::{
    cardnews::{toast, News},
    paths::Paths,
    screenstore,
    themestore::Shop,
};
use archr_scraper::{Http, NetError, Response};
use archr_ui::{i18n::I18n, toast::Toasts};
use std::{fs, sync::atomic::AtomicBool};

struct NoNet;
impl Http for NoNet {
    fn get(&self, _: &str, _: u64, _: &AtomicBool) -> Result<Response, NetError> {
        Err(NetError::Failed)
    }
}
fn some(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn each_file_is_told_once_and_only_when_it_stopped_arriving() {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::new(Some(root.path().to_owned()));
    let mut news = News::new(&paths);
    let none = || [some(&[]), some(&[]), some(&[])];
    assert_eq!(news.look(none()), None);
    assert_eq!(news.look([some(&["a-1"]), some(&[]), some(&[])]), None);
    // It grew: still being copied.
    let all = || [some(&["a-2", "b-1"]), some(&["c-1"]), some(&[])];
    assert_eq!(news.look(all()), None);
    assert_eq!(news.look(all()), Some([2, 1, 0]));
    assert_eq!(news.look(all()), None);
    assert_eq!(news.look(none()), None);
    assert_eq!(news.look(all()), None, "the card came back");
    // The same name of another kind is another file; a restart forgets
    // nothing.
    let mut news = News::new(&paths);
    let more = || [some(&["a-2", "b-1"]), some(&["c-1"]), some(&["c-1"])];
    assert_eq!(news.look(more()), None);
    assert_eq!(news.look(more()), Some([0, 0, 1]));
}

#[test]
fn both_cards_count_and_what_is_installed_does_not() {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::new(Some(root.path().to_owned()));
    let first = paths.at("/storage/roms");
    let second = paths.at("/run/archr/roms2");
    for at in [&first, &second] {
        fs::create_dir_all(at.join("bootscreens")).unwrap();
    }
    fs::write(first.join("bootscreens/um.zip"), "x").unwrap();
    fs::write(second.join("bootscreens/dois.anim"), "x").unwrap();
    fs::write(second.join("bootscreens/um.zip"), "another").unwrap();
    let screens = screenstore::Shop::new(Box::new(NoNet), &paths);
    assert_eq!(screens.waiting().len(), 2);

    let themes = paths.at("/storage/.config/archr-launcher/themes");
    let home = first.join("themes/Neon");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("theme.toml"), "name = \"Neon\"\n").unwrap();
    fs::write(first.join("themes/leia.txt"), "x").unwrap();
    let shop = Shop::new(Box::new(NoNet), paths.cache.join("store"), themes).with_card(&paths);
    assert_eq!(shop.waiting().len(), 1);
}

#[test]
fn the_words_follow_what_there_is() {
    let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
    let said = |language: &str, counts| {
        let toast = toast(&I18n::load(&locales, Some(language), None), counts);
        let mut shown = Toasts::default();
        shown.push(toast.clone(), std::time::Instant::now());
        assert_eq!(shown.shown().len(), 1, "as the console comes");
        (toast.title, toast.detail)
    };
    let (title, detail) = said("pt_BR", [2, 1, 0]);
    assert_eq!(title, "3 itens novos no cartão");
    assert_eq!(detail, "2 temas e 1 módulo para instalar");
    let (title, detail) = said("pt_BR", [0, 0, 1]);
    assert_eq!(title, "1 item novo no cartão");
    assert_eq!(detail, "1 tela de boot para instalar");
    let (_, detail) = said("en", [1, 1, 2]);
    assert_eq!(detail, "1 theme, 1 module and 2 boot screens to install");
}

#[test]
fn what_the_files_are_is_read_only_while_the_folders_change() {
    let root = tempfile::tempdir().unwrap();
    let mut news = News::new(&Paths::new(Some(root.path().to_owned())));

    // Two looks tell a file that arrived from one still arriving.
    assert!(news.changed(some(&["a"])));
    assert!(news.changed(some(&["a"])));
    assert!(!news.changed(some(&["a"])));
    assert!(!news.changed(some(&["a"])));
    assert!(news.changed(some(&["a", "b"])));
    assert!(news.changed(some(&["a", "b"])));
    assert!(!news.changed(some(&["a", "b"])));
}
