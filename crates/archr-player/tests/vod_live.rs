//! Movies and Series against the real archive (Task 12, step 6): ignored,
//! run by hand on a console or the PC (`--ignored`), never in the suite.
//! Reads the catalogue (`ARCH_PLAYER_VOD`, else the package's source
//! file), asks the archive for its items through the player's own fetch
//! layer as the Filmes/Séries worker does, then the files of the first
//! movie and series, and prints the time of each part, what was kept,
//! and the file each would play at 720 and 1080 lines.
use archr_player::iptv::vod::{self, Catalog, VodKind};
use archr_player::net::Net;
use archr_scraper::Curl;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

#[test]
#[ignore = "network: run by hand on the console"]
fn real_catalogue_and_files() {
    let dir = std::env::temp_dir().join(format!("ap-vod-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let curl = Arc::new(Curl {
        tmp: dir.join(".curl"),
        user_agent: archr_player::net::user_agent(),
        hosts: archr_scraper::ANY_HOST,
    });
    let net = Net::new(curl, dir.join("cache"), 32 << 20);
    let cancel = AtomicBool::new(false);
    let file = std::env::var_os("ARCH_PLAYER_VOD")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/vod/dominio-publico.toml")
        });
    let catalog = Catalog::load(&file);
    for kind in [VodKind::Movies, VodKind::Series] {
        let t = Instant::now();
        let got = vod::fetch(&net, &catalog, kind, true, &cancel).expect("the archive answers");
        println!(
            "{kind:?}: {} of {} confirmed public domain in {} ms",
            got.titles.len(),
            catalog.entries(kind).len(),
            t.elapsed().as_millis()
        );
        assert_eq!(got.titles.len(), catalog.entries(kind).len());
        let first = &got.titles[0];
        let t = Instant::now();
        let meta = vod::fetch_meta(&net, &first.id, true, &cancel).expect("its files");
        println!(
            "  {}: files read in {} ms ({} bytes)",
            first.title,
            t.elapsed().as_millis(),
            meta.len()
        );
        match kind {
            VodKind::Movies => {
                println!("  720:  {:?}", vod::best_file(&meta, 720));
                println!("  1080: {:?}", vod::best_file(&meta, 1080));
            }
            VodKind::Series => {
                let eps = vod::episodes(&meta, 720);
                println!("  {} episodes, first {:?}", eps.len(), eps.first());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
