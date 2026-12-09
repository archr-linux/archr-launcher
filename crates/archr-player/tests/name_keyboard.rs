//! S21c, the name keyboard of "Salvar fila como playlist" asking
//! "Substituir a playlist?" over S10c, captured with the mock-ups' data (a
//! test binary of its own: SDL starts once per process).
use archr_player::app::{capture_all, Fixture, Job};
use std::path::PathBuf;

const SIZES: [(u32, u32); 3] = [(640, 480), (720, 720), (1024, 768)];

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/arch-player-captures")
}

/// Follow-up (m): the name keyboard covers S10c whole (s21c, approved
/// 09/12): over the background, dimmed, only the keyboard and the question
/// are drawn; nothing of S10c (its title "Opções", crumb, sections, rows)
/// shows through to mix with "Nome da playlist".
#[test]
fn name_keyboard_covers_the_options_screen() {
    use archr_player::nav::ScreenId;
    let dir = out_dir().join("follow-up-m");
    std::fs::create_dir_all(&dir).unwrap();
    let jobs: Vec<Job> = SIZES
        .iter()
        .map(|&(w, h)| Job {
            id: ScreenId::S21c,
            w,
            h,
            out: dir.join(format!("s21c-{w}x{h}.png")),
            fixture: Fixture::Mockups,
        })
        .collect();
    let captures = capture_all(&jobs).unwrap();
    for (job, boxes) in jobs.iter().zip(&captures) {
        let size = format!("{}x{}", job.w, job.h);
        let texts: Vec<&str> = boxes.iter().map(|b| b.text.as_str()).collect();
        assert!(texts.contains(&"Nome da playlist"), "{size}: {texts:?}");
        assert!(
            texts.contains(&"Substituir a playlist?"),
            "{size}: {texts:?}"
        );
        for behind in [
            "Opções",
            "Tocando",
            "Música",
            "Vídeo",
            "Salvar fila como playlist",
        ] {
            assert!(
                !texts.contains(&behind),
                "{size}: S10c's {behind:?} drawn under the keyboard: {texts:?}"
            );
        }
    }
}
