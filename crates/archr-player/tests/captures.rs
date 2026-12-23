//! Every registered screen, drawn off-screen with fixture data at the three
//! mock-up sizes (Arquivos' S40 screens at 480x320 too, owner's ruling): a
//! PNG per screen and size in target/arch-player-captures/
//! (tools/arch-player/compare.sh puts them beside the mock-ups), and every
//! text drawn inside the screen and whole (no ellipsis, no clipping).
use archr_player::app::{capture_all, Fixture, Job};
use archr_player::screens::REGISTERED;
use std::path::PathBuf;

const SIZES: [(u32, u32); 3] = [(640, 480), (720, 720), (1024, 768)];
/// The smallest screen the launcher supports: every S40 screen fits it.
const SMALL: (u32, u32) = (480, 320);

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/arch-player-captures")
}

#[test]
fn every_registered_screen_captures_at_three_sizes() {
    assert!(!REGISTERED.is_empty());
    let dir = out_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let mut jobs = Vec::new();
    for id in REGISTERED {
        let small = id.arquivos().then_some(SMALL);
        for (w, h) in SIZES.into_iter().chain(small) {
            let out = dir.join(format!("{}-{w}x{h}.png", id.slug()));
            let _ = std::fs::remove_file(&out);
            jobs.push(Job {
                id: *id,
                w,
                h,
                out,
                fixture: Fixture::Mockups,
            });
        }
    }
    let captures = capture_all(&jobs).unwrap();
    assert_eq!(captures.len(), jobs.len());
    for (job, boxes) in jobs.iter().zip(&captures) {
        let name = job.out.display();
        let meta = std::fs::metadata(&job.out).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(meta.len() > 1000, "{name}: PNG too small");
        assert!(!boxes.is_empty(), "{name}: no text drawn");
        for b in boxes {
            let r = b.rect;
            assert!(
                r.x() >= 0 && r.y() >= 0 && r.right() <= job.w as i32 && r.bottom() <= job.h as i32,
                "{name}: text box off screen: {:?} {r:?}",
                b.text
            );
            assert!(
                b.width <= r.width(),
                "{name}: text cut ({} px in {} px): {:?}",
                b.width,
                r.width(),
                b.text
            );
            assert!(
                u32::from(b.size) <= r.height(),
                "{name}: text taller than its box ({} px in {} px): {:?}",
                b.size,
                r.height(),
                b.text
            );
        }
    }
}
