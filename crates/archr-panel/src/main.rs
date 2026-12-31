use archr_panel::app::App;
use archr_panel::http::{serve, Limits, Site};
use archr_panel::play;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

const PORT: u16 = 80;

/// To the journal, through stderr.
struct Journal;

impl log::Log for Journal {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("{}: {}", r.level().as_str().to_lowercase(), r.args());
        }
    }
    fn flush(&self) {}
}

static STOP: OnceLock<Arc<AtomicBool>> = OnceLock::new();

extern "C" fn stop(_: libc::c_int) {
    // Only atomics: all a signal handler may touch.
    if let Some(s) = STOP.get() {
        s.store(true, Ordering::SeqCst);
    }
}

fn main() {
    let _ = log::set_logger(&Journal).map(|()| log::set_max_level(log::LevelFilter::Info));
    // `/`; a folder, to try the page on a computer.
    let root = std::env::var_os("ARCHR_PANEL_ROOT").map_or_else(|| "/".into(), PathBuf::from);
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => run(root),
        ["play", pid] => {
            if let Ok(pid) = pid.parse() {
                play::outlive_the_session();
                play::run(&root, pid);
            }
        }
        _ => {
            eprintln!("usage: archr-panel [play <pid>]");
            std::process::exit(2);
        }
    }
}

fn run(root: PathBuf) {
    let port = std::env::var("ARCHR_PANEL_PORT").ok();
    let port = port.and_then(|p| p.parse().ok()).unwrap_or(PORT);
    // IPv4 alone: a browser given both addresses of archr.local goes to the
    // one that answers, and only private addresses may talk to the panel.
    let listener = match TcpListener::bind(("0.0.0.0", port)) {
        Ok(l) => l,
        Err(e) => {
            log::error!("port {port}: {e}");
            std::process::exit(1);
        }
    };
    let app = Arc::new(App::new(&root));
    let _ = STOP.set(app.stop());
    for signal in [libc::SIGTERM, libc::SIGINT] {
        let handler = stop as extern "C" fn(libc::c_int);
        // SAFETY: the handler only stores to an atomic.
        unsafe { libc::signal(signal, handler as libc::sighandler_t) };
    }
    let site = Site {
        names: app.names(),
        limits: Limits::default(),
    };
    let answering = app.clone();
    serve(
        listener,
        site,
        Arc::new(move |r: &mut _| answering.answer(r)),
        app.stop(),
    );
    app.close();
}
