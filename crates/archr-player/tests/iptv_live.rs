//! IPTV against the real network (Task 11, step 6): ignored, run by hand
//! on a console or the PC (`--ignored`), never in the suite. Reads the
//! built-in list (`ARCH_PLAYER_BUILTIN`, else the package's source file)
//! and iptv-org's Brazilian lists through the player's own fetch layer,
//! then the guide of their channels from `ARCH_PLAYER_EPG` (a list's
//! `url-tvg`, comma-separated) and KPlayer's two files, and prints how
//! long each part took and the process's peak RSS (VmHWM) before and
//! after the guide: the memory the app's worker uses for it.
use archr_player::iptv::{epg, merge, sources};
use archr_player::net::Net;
use archr_scraper::Curl;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

/// The process's resident set now and at its peak, in KiB.
fn rss_kib() -> (u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    (field("VmRSS:"), field("VmHWM:"))
}

#[test]
#[ignore = "network: run by hand on the console"]
fn real_lists_and_guide() {
    let dir = std::env::temp_dir().join(format!("ap-iptv-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let curl = |hosts| {
        Arc::new(Curl {
            tmp: dir.join(".curl"),
            user_agent: archr_player::net::user_agent(),
            hosts,
        })
    };
    let net = Net::new(curl(archr_scraper::ANY_HOST), dir.join("cache"), 32 << 20)
        .user_http(curl(archr_scraper::ANY_HOST_LAN));
    let cancel = AtomicBool::new(false);
    let builtin = std::env::var_os("ARCH_PLAYER_BUILTIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/iptv/oficiais.m3u")
        });
    let (rss0, hwm0) = rss_kib();
    let t = Instant::now();
    let official = sources::builtin(&builtin);
    let public = sources::fetch_public(&net, "br", "por", true, &cancel).unwrap_or_default();
    let lists_ms = t.elapsed().as_millis();
    let all = merge(vec![official.clone(), public.channels.clone()]);
    let shown: Vec<_> = all.iter().filter(|c| !c.adult).cloned().collect();
    let wanted = epg::wanted(&shown);
    let (_, hwm_lists) = rss_kib();
    let user: Vec<String> = std::env::var("ARCH_PLAYER_EPG")
        .unwrap_or_default()
        .split(',')
        .filter(|u| !u.is_empty())
        .map(str::to_owned)
        .collect();
    let remote = epg::sources(&public.epg_urls);
    let t = Instant::now();
    let loaded = epg::load(
        &net,
        &user,
        &remote,
        &wanted,
        SystemTime::now(),
        true,
        &cancel,
    );
    let guide_ms = t.elapsed().as_millis();
    let (rss1, hwm1) = rss_kib();
    let (programmes, matched) = match &loaded {
        Ok(l) => (
            l.guide.programmes(),
            shown
                .iter()
                .filter(|c| l.guide.now_next(c, SystemTime::now()).0.is_some())
                .count(),
        ),
        Err(_) => (0, 0),
    };
    println!(
        "lists: {} official + {} iptv-org = {} channels in {lists_ms} ms",
        official.len(),
        public.channels.len(),
        all.len()
    );
    println!(
        "guide: {:?} from {} user + {} remote sources in {guide_ms} ms, {programmes} programmes, {matched} channels with a programme now",
        loaded.as_ref().map(|_| "ok").map_err(|e| e.clone()),
        user.len(),
        remote.len()
    );
    println!(
        "rss: start {rss0} KiB (peak {hwm0}), after lists peak {hwm_lists} KiB, after guide {rss1} KiB (peak {hwm1}): guide peak +{} KiB",
        hwm1.saturating_sub(hwm_lists)
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(loaded.is_ok(), "no guide answered");
}
