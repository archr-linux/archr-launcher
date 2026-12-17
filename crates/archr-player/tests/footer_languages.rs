//! The footer's hints at 640x480 in the six languages: every registered
//! screen drawn with each catalog, and every text of its footer band inside
//! the screen ("Pause" left the screen in German on the music player, on
//! the .10). The now-playing chip's title is not held to its whole width:
//! the chip gives way to the hints by design.
use archr_player::app::{capture_all_in, Fixture, Job};
use archr_player::screens::REGISTERED;

const LANGUAGES: [&str; 6] = ["pt_BR", "en", "es", "de", "ru", "zh_CN"];
const W: u32 = 640;
const H: u32 = 480;

#[test]
fn every_footer_fits_640_in_every_language() {
    let dir = std::env::temp_dir().join(format!("arch-player-footers-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let m = archr_player::layout::metrics(W, H);
    let band = H as i32 - m.foot_h;
    let mut bad = Vec::new();
    for lang in LANGUAGES {
        let jobs: Vec<Job> = REGISTERED
            .iter()
            .map(|id| Job {
                id: *id,
                w: W,
                h: H,
                out: dir.join(format!("{lang}-{}.png", id.slug())),
                fixture: Fixture::Mockups,
            })
            .collect();
        let captures = capture_all_in(&jobs, lang).unwrap();
        for (job, boxes) in jobs.iter().zip(&captures) {
            for b in boxes.iter().filter(|b| b.rect.y() >= band) {
                let r = b.rect;
                let inside = r.x() >= 0 && r.right() <= W as i32 && r.bottom() <= H as i32;
                if !inside {
                    bad.push(format!(
                        "{lang} {}: {:?} at {r:?} ({} px)",
                        job.id.slug(),
                        b.text,
                        b.width
                    ));
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        bad.is_empty(),
        "{} footer texts off or cut:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
