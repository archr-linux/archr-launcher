//! System › Remote support: archr-remote-support opens and ends the session
//! (a transient unit), and writes the state the status worker reads; the
//! page only asks it to start or stop.
use super::*;
use archr_ui::settings::remote::Action;

/// Checking the network and the relay's name, then starting the unit.
const START_TIME: Duration = Duration::from_secs(30);

/// The command is in the image: System › Remote support shows.
pub fn supported(paths: &Paths) -> bool {
    paths.at(archr_ui::support::TOOL).is_file()
}

impl Backend {
    /// `start` or `stop`; a start without internet (exit 3) is "offline".
    pub(super) fn remote(&self, action: Action) -> Reply {
        let argument = match action {
            Action::Start => "start",
            Action::Stop => "stop",
        };
        let mut command = self.tool("archr-remote-support");
        command
            .arg(argument)
            .env("ARCHR_LAUNCHER_VERSION", env!("CARGO_PKG_VERSION"));
        let result = match crate::process::capture_with_input(
            &mut command,
            None,
            START_TIME,
            &AtomicBool::new(false),
            64 * 1024,
        ) {
            Ok(output) if output.status.success() => Ok(()),
            Ok(output) if output.status.code() == Some(3) => Err("offline"),
            Ok(output) => {
                log::warn!(
                    "archr-remote-support {argument}: {}; {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr).trim()
                );
                Err("failed")
            }
            Err(error) => {
                log::warn!("archr-remote-support {argument}: {error}");
                Err("failed")
            }
        };
        Reply::Remote(action, result)
    }
}
