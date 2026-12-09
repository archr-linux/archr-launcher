//! The mini-player's line to archr-playerd: one blocking call at a time
//! (each bounded by the client's 500 ms timeout), made only while the card
//! is open. Any failure means the daemon is gone and the card closes.
use archr_player_proto::{Client, Command, Reply, Snapshot};

pub trait Link {
    fn call(&mut self, cmd: Command) -> Result<Reply, String>;

    /// The daemon's state now.
    fn state(&mut self) -> Result<Snapshot, String> {
        match self.call(Command::GetState)? {
            Reply::State { state, .. } => Ok(state),
            other => Err(format!("get_state: {other:?}")),
        }
    }
}

impl Link for Client {
    fn call(&mut self, cmd: Command) -> Result<Reply, String> {
        Client::call(self, cmd)
    }
}

/// A new connection to the daemon's socket.
pub fn connect() -> Result<Client, String> {
    Client::connect().map_err(|e| format!("{}: {e}", archr_player_proto::socket_path().display()))
}
