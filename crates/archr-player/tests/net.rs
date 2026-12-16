//! The fetch layer (Task 3): a disk cache with a fixed bound, stale copies
//! when the network fails (F100), byte limits, timeouts and the bounded
//! worker queue. A fake `Http` stands for the network: nothing here goes
//! online.
use archr_player::net::{Jobs, Net, CACHE_ENTRIES, JOB_QUEUE, JOB_WORKERS};
use archr_scraper::{Http, NetError, Response};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Answers every GET with `reply` (None: the network is down), counting
/// the calls. It ignores `limit` on purpose: Net must hold it anyway.
#[derive(Default)]
struct Fake {
    calls: AtomicUsize,
    reply: Mutex<Option<(u16, Vec<u8>)>>,
    /// Blocks until cancelled (a server that never answers).
    hang: AtomicBool,
}

impl Fake {
    fn serving(body: &[u8]) -> Arc<Self> {
        let fake = Fake::default();
        fake.set(Some(body));
        Arc::new(fake)
    }
    fn set(&self, body: Option<&[u8]>) {
        *self.reply.lock().unwrap() = body.map(|b| (200, b.to_vec()));
    }
    fn calls(&self) -> usize {
        self.calls.load(SeqCst)
    }
}

impl Http for Fake {
    fn get(&self, url: &str, _limit: u64, cancel: &AtomicBool) -> Result<Response, NetError> {
        self.calls.fetch_add(1, SeqCst);
        if self.hang.load(SeqCst) {
            while !cancel.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            return Err(NetError::Cancelled);
        }
        match &*self.reply.lock().unwrap() {
            Some((status, body)) => {
                // Each URL its own body, so the cache can tell them apart.
                let mut body = body.clone();
                if body.is_empty() {
                    body = url.as_bytes().to_vec();
                }
                Ok(Response {
                    status: *status,
                    body,
                })
            }
            None => Err(NetError::Failed),
        }
    }
}

#[test]
fn user_agent_names_the_player_and_the_workspace_version() {
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml"))
            .unwrap();
    let version = manifest
        .lines()
        .skip_while(|l| l.trim() != "[workspace.package]")
        .find_map(|l| l.strip_prefix("version = "))
        .unwrap()
        .trim_matches('"');
    assert_eq!(
        archr_player::net::user_agent(),
        format!("ArcherPlayer/{version} (ArcherOS)")
    );
}

#[test]
fn only_user_urls_go_through_the_lan_client() {
    // The app gives remote data a client that refuses internal addresses
    // and the user's own lists one that may reach the LAN.
    let t = tempfile::tempdir().unwrap();
    let remote = Fake::serving(b"remote");
    let user = Fake::serving(b"user");
    let net = Net::new(remote.clone(), t.path().to_path_buf(), 1 << 20).user_http(user.clone());
    let never = AtomicBool::new(false);
    let got = net
        .get("http://list.test/a", HOUR, LIMIT, false, &never)
        .unwrap();
    assert_eq!(
        (got.body.as_slice(), remote.calls(), user.calls()),
        (&b"remote"[..], 1, 0)
    );
    let got = net
        .get_user("http://192.168.1.10/radio.m3u", HOUR, LIMIT, false, &never)
        .unwrap();
    assert_eq!(
        (got.body.as_slice(), remote.calls(), user.calls()),
        (&b"user"[..], 1, 1)
    );
    // Without a LAN client, user URLs take the remote one (no LAN).
    let plain = Net::new(remote.clone(), t.path().join("b"), 1 << 20);
    plain
        .get_user("http://x.test/u", HOUR, LIMIT, false, &never)
        .unwrap();
    assert_eq!((remote.calls(), user.calls()), (2, 1));
}

const HOUR: Duration = Duration::from_secs(3600);
const LIMIT: u64 = 1 << 20;

fn net(fake: &Arc<Fake>, dir: &Path, budget: u64) -> Net {
    Net::new(fake.clone(), dir.to_path_buf(), budget)
}

fn files(dir: &Path) -> Vec<(String, u64)> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                e.metadata().unwrap().len(),
            )
        })
        .collect()
}

#[test]
fn fresh_cache_is_used_without_network() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(b"[1,2,3]");
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    let a = net
        .get("https://x.test/a", HOUR, LIMIT, false, &never)
        .unwrap();
    let b = net
        .get("https://x.test/a", HOUR, LIMIT, false, &never)
        .unwrap();
    assert_eq!(fake.calls(), 1);
    assert_eq!((a.body.as_slice(), a.stale), (&b"[1,2,3]"[..], false));
    assert_eq!((b.body.as_slice(), b.stale), (&b"[1,2,3]"[..], false));
    assert!(b.age < HOUR);
    // Another URL is another entry.
    net.get("https://x.test/b", HOUR, LIMIT, false, &never)
        .unwrap();
    assert_eq!(fake.calls(), 2);
}

#[test]
fn stale_served_when_network_fails() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(b"good list");
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    net.get("https://x.test/l", HOUR, LIMIT, false, &never)
        .unwrap();
    fake.set(None);
    // Expired (ttl 0): the network is asked, fails, the old copy comes back.
    let got = net
        .get("https://x.test/l", Duration::ZERO, LIMIT, false, &never)
        .unwrap();
    assert_eq!(fake.calls(), 2);
    assert!(got.stale);
    assert_eq!(got.body, b"good list");
    // Nothing cached and no network: the error.
    assert_eq!(
        net.get("https://x.test/other", HOUR, LIMIT, false, &never)
            .err(),
        Some(NetError::Failed)
    );
}

#[test]
fn refresh_forces_network() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(b"v1");
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    net.get("https://x.test/r", HOUR, LIMIT, false, &never)
        .unwrap();
    fake.set(Some(b"v2"));
    let got = net
        .get("https://x.test/r", HOUR, LIMIT, true, &never)
        .unwrap();
    assert_eq!(fake.calls(), 2);
    assert_eq!((got.body.as_slice(), got.stale), (&b"v2"[..], false));
    // The new copy is the cached one.
    let again = net
        .get("https://x.test/r", HOUR, LIMIT, false, &never)
        .unwrap();
    assert_eq!((again.body.as_slice(), fake.calls()), (&b"v2"[..], 2));
}

#[test]
fn body_over_limit_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(&[7u8; 2000]);
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    assert_eq!(
        net.get("https://x.test/big", HOUR, 1000, false, &never)
            .err(),
        Some(NetError::Failed)
    );
    assert!(files(t.path()).is_empty(), "nothing over the limit is kept");
    // A cached copy is never read past the limit asked either.
    net.get("https://x.test/big", HOUR, 4000, false, &never)
        .unwrap();
    fake.set(None);
    assert!(net
        .get("https://x.test/big", HOUR, 1000, false, &never)
        .is_err());
}

#[test]
fn non_success_status_is_a_failure_and_keeps_the_copy() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(b"ok");
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    net.get("https://x.test/s", HOUR, LIMIT, false, &never)
        .unwrap();
    *fake.reply.lock().unwrap() = Some((503, b"busy".to_vec()));
    let got = net
        .get("https://x.test/s", HOUR, LIMIT, true, &never)
        .unwrap();
    assert_eq!((got.body.as_slice(), got.stale), (&b"ok"[..], true));
}

#[test]
fn invalid_body_keeps_the_cached_copy() {
    // A captive portal answers 200 with its own HTML page.
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(b"[\"station\"]");
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    let json = |b: &[u8]| b.starts_with(b"[");
    net.get_valid("https://x.test/j", HOUR, LIMIT, false, &never, &json)
        .unwrap();
    fake.set(Some(b"<html>login</html>"));
    let got = net
        .get_valid("https://x.test/j", HOUR, LIMIT, true, &never, &json)
        .unwrap();
    assert_eq!(
        (got.body.as_slice(), got.stale),
        (&b"[\"station\"]"[..], true)
    );
    let again = net
        .get_valid("https://x.test/j", HOUR, LIMIT, false, &never, &json)
        .unwrap();
    assert_eq!(
        again.body, b"[\"station\"]",
        "the portal's page was not cached"
    );
    // Nothing valid anywhere: a failure.
    assert!(net
        .get_valid("https://x.test/k", HOUR, LIMIT, false, &never, &json)
        .is_err());
}

#[test]
fn cache_never_exceeds_budget_oldest_out() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(&[1u8; 300 * 1024]);
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    for i in 0..5 {
        net.get(&format!("https://x.test/{i}"), HOUR, LIMIT, false, &never)
            .unwrap();
        let total: u64 = files(t.path()).iter().map(|f| f.1).sum();
        assert!(total <= 1 << 20, "after {i}: {total} bytes");
    }
    assert_eq!(fake.calls(), 5);
    // The newest is still there, the first is gone.
    net.get("https://x.test/4", HOUR, LIMIT, false, &never)
        .unwrap();
    assert_eq!(fake.calls(), 5);
    net.get("https://x.test/0", HOUR, LIMIT, false, &never)
        .unwrap();
    assert_eq!(fake.calls(), 6);
}

#[test]
fn cache_holds_a_fixed_number_of_entries() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(b"");
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    for i in 0..CACHE_ENTRIES + 3 {
        net.get(&format!("https://x.test/{i}"), HOUR, LIMIT, false, &never)
            .unwrap();
    }
    assert!(files(t.path()).len() <= CACHE_ENTRIES);
}

#[test]
fn cache_names_are_the_url_hash() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(b"x");
    let net = net(&fake, t.path(), 1 << 20);
    let never = AtomicBool::new(false);
    let url = "https://x.test/list?token=secret";
    net.get(url, HOUR, LIMIT, false, &never).unwrap();
    let hash = format!("{:x}", Sha256::digest(url.as_bytes()));
    let names: Vec<String> = files(t.path()).into_iter().map(|f| f.0).collect();
    assert_eq!(names, vec![hash]);
    // Read back without the network, as a screen does on start.
    fake.set(None);
    let cached = net.cached(url, LIMIT).unwrap();
    assert_eq!((cached.body.as_slice(), fake.calls()), (&b"x"[..], 1));
    assert!(net.cached("https://x.test/none", LIMIT).is_none());
}

#[test]
fn slow_server_times_out_and_cancel_stops_it() {
    let t = tempfile::tempdir().unwrap();
    let fake = Fake::serving(b"cached");
    let net = net(&fake, t.path(), 1 << 20).timeout(Duration::from_millis(200));
    let never = AtomicBool::new(false);
    net.get("https://x.test/t", HOUR, LIMIT, false, &never)
        .unwrap();
    fake.hang.store(true, SeqCst);
    let started = Instant::now();
    assert_eq!(
        net.get("https://x.test/u", HOUR, LIMIT, false, &never)
            .err(),
        Some(NetError::Timeout)
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    // With a copy, the copy (stale) instead.
    let got = net
        .get("https://x.test/t", HOUR, LIMIT, true, &never)
        .unwrap();
    assert!(got.stale);
    // Cancelled by the caller: Cancelled, no copy.
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        flag.store(true, SeqCst);
    });
    let slow = Net::new(fake.clone(), t.path().to_path_buf(), 1 << 20);
    assert_eq!(
        slow.get("https://x.test/t", HOUR, LIMIT, true, &cancel)
            .err(),
        Some(NetError::Cancelled)
    );
}

#[test]
fn jobs_queue_is_bounded() {
    let jobs: Jobs<usize> = Jobs::new();
    // Hold both workers.
    let (started, wait_started) = mpsc::channel();
    let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    for i in 0..JOB_WORKERS {
        let started = started.clone();
        let gate = gate.clone();
        assert!(jobs.spawn(i as u64, move || {
            started.send(()).unwrap();
            let (lock, cv) = &*gate;
            let mut open = lock.lock().unwrap();
            while !*open {
                open = cv.wait(open).unwrap();
            }
            i
        }));
    }
    for _ in 0..JOB_WORKERS {
        wait_started.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    for i in 0..JOB_QUEUE {
        assert!(jobs.spawn(100 + i as u64, move || 100 + i), "{i}");
    }
    // The 17th while 16 wait: dropped, and the caller is told.
    assert!(!jobs.spawn(999, || 999));
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    let mut got = Vec::new();
    let until = Instant::now() + Duration::from_secs(5);
    while got.len() < JOB_WORKERS + JOB_QUEUE && Instant::now() < until {
        got.extend(jobs.poll());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(got.len(), JOB_WORKERS + JOB_QUEUE);
    assert!(got.iter().all(|(k, v)| *k == *v as u64));
    assert!(jobs.idle());
}

#[test]
fn cancel_all_drops_waiting_and_late_results() {
    let jobs: Jobs<u32> = Jobs::new();
    let token = jobs.token();
    let (started, wait_started) = mpsc::channel();
    for k in 0..JOB_WORKERS as u64 {
        let started = started.clone();
        let token = token.clone();
        jobs.spawn(k, move || {
            started.send(()).unwrap();
            // A fetch that notices its cancel flag.
            while !token.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            1
        });
    }
    for _ in 0..JOB_WORKERS {
        wait_started.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    jobs.spawn(50, || 2);
    jobs.cancel_all();
    assert!(token.load(SeqCst), "running jobs see the cancel");
    assert!(
        !jobs.token().load(SeqCst),
        "a fresh token for what comes next"
    );
    jobs.spawn(60, || 3);
    let mut got = Vec::new();
    let until = Instant::now() + Duration::from_secs(5);
    while got.is_empty() && Instant::now() < until {
        got.extend(jobs.poll());
        std::thread::sleep(Duration::from_millis(2));
    }
    std::thread::sleep(Duration::from_millis(50));
    got.extend(jobs.poll());
    assert_eq!(got, vec![(60, 3)]);
}

#[test]
fn failed_hosts_are_remembered_for_their_time_and_bounded() {
    use archr_player::net::DOWN_HOSTS;
    let net = Net::offline();
    net.host_failed("a.example", Duration::from_secs(600));
    net.host_failed("gone.example", Duration::ZERO);
    assert!(net.host_down("a.example"));
    assert!(!net.host_down("gone.example"), "its time is over");
    assert!(!net.host_down("b.example"));
    for i in 0..DOWN_HOSTS {
        net.host_failed(&format!("h{i}.example"), Duration::from_secs(600));
    }
    assert!(!net.host_down("a.example"), "the oldest mark went first");
    assert!(net.host_down(&format!("h{}.example", DOWN_HOSTS - 1)));
}
