//! Spotify in the app (plan 4): `pair`, the console's key page, `webapi`
//! and `library`, the Spotify account's library (S33a-S33d), and what the
//! screens work through: the page, the installer and the Web API behind
//! seams ([`Env`]), so tests and captures run with fakes (no network, no
//! Soloist).
pub mod library;
pub mod pair;
pub mod webapi;

use archr_playerd::spotify::install::{self, InstallError};
use pair::{Form, PairServer, Received};
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Spotify Soloist's root, the daemon's `$HOME/.config/arch-player/spotify`
/// (`current/` the build, `data/` its key; api.md, "Spotify (plan 4)").
pub const ROOT_PATH: &str = "/storage/.config/arch-player/spotify";

/// Set up: a build in use and a key saved.
pub fn configured(root: &Path) -> bool {
    installed(root) && root.join("data/soloist.api_key").is_file()
}

/// A Soloist build is in use (`current/soloist`).
pub fn installed(root: &Path) -> bool {
    root.join("current/soloist").is_file()
}

/// The key page S31b shows ([`PairServer`] on the console).
pub trait Pairing: Send {
    fn poll(&mut self) -> Option<Received>;
    /// What the QR holds.
    fn url(&self) -> String;
    /// "192.168.3.14:8080".
    fn address(&self) -> String;
    /// "482 917".
    fn pin(&self) -> String;
    /// A new PIN (S31b's A); the PIN shown.
    fn change_pin(&mut self) -> String;
    /// False once the page expired or took its value.
    fn running(&self) -> bool;
}

impl Pairing for PairServer {
    fn poll(&mut self) -> Option<Received> {
        PairServer::poll(self)
    }
    fn url(&self) -> String {
        PairServer::url(self)
    }
    fn address(&self) -> String {
        self.addr.to_string()
    }
    fn pin(&self) -> String {
        self.pin.clone()
    }
    fn change_pin(&mut self) -> String {
        PairServer::change_pin(self)
    }
    fn running(&self) -> bool {
        PairServer::running(self)
    }
}

/// Downloads Soloist and saves the key (Task 4's `install`), off the
/// render thread.
pub trait Installer: Send + Sync {
    /// A build from Spotify's server into `root` (nothing half-installed
    /// stays on an error or a cancel).
    fn install(
        &self,
        root: &Path,
        progress: &mut dyn FnMut(u8),
        cancel: &AtomicBool,
    ) -> Result<(), InstallError>;
    /// `soloist setup-api-key`, the key on its stdin.
    fn set_key(&self, root: &Path, key: &str) -> Result<(), InstallError>;
}

/// The console's: the system curl to Spotify's CDN only.
pub struct Cdn;

impl Installer for Cdn {
    fn install(
        &self,
        root: &Path,
        progress: &mut dyn FnMut(u8),
        cancel: &AtomicBool,
    ) -> Result<(), InstallError> {
        let http = install::cdn_client(root);
        install::install(root, &http, progress, cancel).map(|_| ())
    }

    fn set_key(&self, root: &Path, key: &str) -> Result<(), InstallError> {
        install::set_key(root, key)
    }
}

/// Starts the key page for a form, in a language.
pub type StartPairing = Arc<dyn Fn(Form, &str) -> io::Result<Box<dyn Pairing>> + Send + Sync>;
/// Starts S33d's page (the Client ID) in a language; the accepted Client
/// ID's answer links the phone to `next` of it (Spotify's login).
pub type StartLinkPage =
    Arc<dyn Fn(&str, pair::Next) -> io::Result<Box<dyn Pairing>> + Send + Sync>;

/// What the Spotify screens reach the world through.
#[derive(Clone)]
pub struct Env {
    pub pair: StartPairing,
    pub installer: Arc<dyn Installer>,
    pub link_page: StartLinkPage,
    /// The account's library (Web API), shared by every screen.
    pub web: library::Web,
}

impl Env {
    /// The console's: the LAN page, Spotify's CDN, Spotify's Web API
    /// (curl's temporary files in `tmp`).
    pub fn system(tmp: &Path) -> Self {
        Env {
            pair: Arc::new(|form, lang| {
                PairServer::start(form, lang).map(|p| Box::new(p) as Box<dyn Pairing>)
            }),
            installer: Arc::new(Cdn),
            link_page: Arc::new(|lang, next| {
                pair::PairServer::start_with_next(
                    Form::ClientId,
                    lang,
                    PairServer::default_bind(pair::lan_ip()?),
                    Some(next),
                )
                .map(|p| Box::new(p) as Box<dyn Pairing>)
            }),
            web: library::Web::system(tmp.to_path_buf()),
        }
    }

    /// Nothing reachable (tests' default): no page, no download, no API.
    pub fn offline() -> Self {
        Env {
            pair: Arc::new(|_, _| Err(io::ErrorKind::NetworkUnreachable.into())),
            installer: Arc::new(Offline),
            link_page: Arc::new(|_, _| Err(io::ErrorKind::NetworkUnreachable.into())),
            web: library::Web::offline(),
        }
    }
}

impl fmt::Debug for Env {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("spotify::Env")
    }
}

struct Offline;

impl Installer for Offline {
    fn install(&self, _: &Path, _: &mut dyn FnMut(u8), _: &AtomicBool) -> Result<(), InstallError> {
        Err(InstallError::Network)
    }
    fn set_key(&self, _: &Path, _: &str) -> Result<(), InstallError> {
        Err(InstallError::WontRun)
    }
}

/// The key between the page (or keyboard) and `set_key`: zeroed when
/// dropped, never printed.
pub struct Secret(String);

impl Secret {
    pub fn new(value: String) -> Self {
        Secret(value)
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        // SAFETY: zero bytes are valid UTF-8.
        unsafe { self.0.as_bytes_mut() }.fill(0);
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<secret>)")
    }
}
