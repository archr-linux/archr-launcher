use archr_player::files::search::{fold, search_job, search_job_cancelled, SearchJob, MAX_HITS};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

fn wait(job: &SearchJob) {
    let t = Instant::now();
    while !job.done() {
        assert!(
            t.elapsed() < Duration::from_secs(20),
            "search never finished"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn touch(p: &Path) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, b"x").unwrap();
}

#[test]
fn finds_nested_case_and_accent_insensitive() {
    let d = tempfile::tempdir().unwrap();
    touch(&d.path().join("gba/Pokémon Emerald.gba"));
    touch(&d.path().join("a/b/c/POKEMON red.gb"));
    touch(&d.path().join("a/other.txt"));
    let job = search_job(d.path().to_path_buf(), "pokemon".into(), false);
    wait(&job);
    let mut names: Vec<String> = job.hits().into_iter().map(|e| e.name).collect();
    names.sort();
    assert_eq!(names, ["POKEMON red.gb", "Pokémon Emerald.gba"]);
    assert!(!job.truncated());
    // the needle folds too
    let job = search_job(d.path().to_path_buf(), "POKÉMON em".into(), false);
    wait(&job);
    assert_eq!(job.hits().len(), 1);
}

#[test]
fn fold_table() {
    assert_eq!(
        fold("ÁàâãäÉèêëÍìîïÓòôõöÚùûüÇñÑ"),
        "aaaaaeeeeiiiiooooouuuucnn"
    );
}

#[test]
fn does_not_follow_links() {
    let d = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    touch(&outside.path().join("secret-hit.txt"));
    std::os::unix::fs::symlink(outside.path(), d.path().join("link")).unwrap();
    touch(&d.path().join("real/hit.txt"));
    let job = search_job(d.path().to_path_buf(), "hit".into(), false);
    wait(&job);
    let names: Vec<String> = job.hits().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["hit.txt"]);
}

#[test]
fn hidden_and_trash() {
    let d = tempfile::tempdir().unwrap();
    touch(&d.path().join(".hid/needle1"));
    touch(&d.path().join(".Trash-0/needle2"));
    touch(&d.path().join("vis/needle3"));
    let job = search_job(d.path().to_path_buf(), "needle".into(), false);
    wait(&job);
    assert_eq!(job.hits().len(), 1);
    let job = search_job(d.path().to_path_buf(), "needle".into(), true);
    wait(&job);
    let mut n: Vec<String> = job.hits().into_iter().map(|e| e.name).collect();
    n.sort();
    assert_eq!(n, ["needle1", "needle3"]);
}

#[test]
fn stops_at_cap() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..(MAX_HITS + 100) {
        touch(&d.path().join(format!("d{}/match{i}.txt", i % 7)));
    }
    let job = search_job(d.path().to_path_buf(), "match".into(), false);
    wait(&job);
    assert_eq!(job.hits().len(), MAX_HITS);
    assert!(job.truncated());
    assert_eq!(job.hits_since(MAX_HITS - 3).len(), 3);
}

#[test]
fn cancel_stops_walk() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..300 {
        touch(&d.path().join(format!("d{i}/match.txt")));
    }
    let job = search_job_cancelled(d.path().to_path_buf(), "match".into(), false);
    wait(&job);
    assert!(job.hits().len() < 300);
    assert_eq!(job.hits().len(), 0);
    // cancelling a running job also ends it
    let job = search_job(d.path().to_path_buf(), "match".into(), false);
    job.cancel();
    wait(&job);
}
