use archr_player_proto::{Item, Repeat, MAX_QUEUE};
use archr_playerd::queue::Queue;

fn items(n: usize) -> Vec<Item> {
    (0..n)
        .map(|i| Item {
            path: format!("/m/{i}.flac"),
            title: None,
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        })
        .collect()
}

fn cur(q: &Queue) -> Option<usize> {
    q.current().map(|(i, _)| i)
}

#[test]
fn repeat_off_stops_at_end() {
    let mut q = Queue::new(items(3), 2, 1);
    assert_eq!(q.advance(Repeat::Off, false, false), None);
}

#[test]
fn repeat_all_wraps() {
    let mut q = Queue::new(items(3), 2, 1);
    assert_eq!(q.advance(Repeat::All, false, false), Some(0));
    assert_eq!(cur(&q), Some(0));
}

#[test]
fn repeat_one_stays_unless_user() {
    let mut q = Queue::new(items(3), 1, 1);
    assert_eq!(q.advance(Repeat::One, false, false), Some(1));
    assert_eq!(q.advance(Repeat::One, false, true), Some(2));
}

#[test]
fn shuffle_plays_each_once_per_cycle() {
    let mut q = Queue::new(items(10), 0, 7);
    let mut seen = vec![cur(&q).unwrap()];
    for _ in 0..9 {
        seen.push(q.advance(Repeat::All, true, false).unwrap());
    }
    let mut sorted = seen.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 10, "{seen:?}");
    // The 11th starts a new cycle.
    assert!(q.advance(Repeat::All, true, false).is_some());
    // Without repeat, a finished cycle ends the queue.
    let mut q = Queue::new(items(4), 0, 3);
    for _ in 0..3 {
        assert!(q.advance(Repeat::Off, true, false).is_some());
    }
    assert_eq!(q.advance(Repeat::Off, true, false), None);
}

#[test]
fn remove_current_keeps_next_playable() {
    let mut q = Queue::new(items(3), 1, 1);
    assert!(q.remove(1));
    assert_eq!(q.items().len(), 2);
    assert_eq!(q.current().unwrap().1.path, "/m/2.flac");
}

#[test]
fn remove_last_item_empties() {
    let mut q = Queue::new(items(1), 0, 1);
    assert!(q.remove(0));
    assert!(q.current().is_none());
    assert!(!q.remove(0));
    assert_eq!(q.advance(Repeat::All, false, false), None);
}

#[test]
fn move_item_keeps_current_pointing_at_same_item() {
    let mut q = Queue::new(items(5), 2, 1);
    assert!(q.move_item(2, 0));
    assert_eq!(q.current().unwrap().1.path, "/m/2.flac");
    assert_eq!(cur(&q), Some(0));
    assert!(q.move_item(4, 0));
    assert_eq!(q.current().unwrap().1.path, "/m/2.flac");
    assert_eq!(cur(&q), Some(1));
    assert!(!q.move_item(9, 0));
}

#[test]
fn missing_items_are_skipped() {
    let mut q = Queue::new(items(3), 0, 1);
    q.mark_missing(1);
    assert_eq!(q.advance(Repeat::Off, false, false), Some(2));
    assert_eq!(q.back(false), Some(0));
}

#[test]
fn all_missing_returns_none() {
    let mut q = Queue::new(items(3), 0, 1);
    for i in 0..3 {
        q.mark_missing(i);
    }
    assert_eq!(q.advance(Repeat::All, false, false), None);
    assert_eq!(q.advance(Repeat::All, true, false), None);
    assert_eq!(q.advance(Repeat::One, false, false), None);
    assert_eq!(q.back(false), None);
}

#[test]
fn new_truncates_at_max_queue() {
    let q = Queue::new(items(5000), 0, 1);
    assert_eq!(q.items().len(), MAX_QUEUE);
    let mut q = Queue::new(items(MAX_QUEUE - 2), 0, 1);
    assert_eq!(q.add(items(5)), 2);
    assert_eq!(q.items().len(), MAX_QUEUE);
}
