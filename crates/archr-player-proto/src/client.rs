//! Blocking client for scripts, the app's daemon thread and archr-osd.

use crate::MAX_LINE;
use crate::{decode_event, decode_reply, encode, socket_path, Command, Event, Reply, Request};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(500);

pub struct Client {
    writer: UnixStream,
    reader: BufReader<UnixStream>,
    line: String,
    next_id: u64,
}

/// One line, at most MAX_LINE bytes; Ok(false) at end of stream.
fn read_line(reader: &mut BufReader<UnixStream>, line: &mut String) -> io::Result<bool> {
    line.clear();
    let n = reader.by_ref().take(MAX_LINE as u64 + 1).read_line(line)?;
    if n > MAX_LINE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
    }
    Ok(n > 0)
}

impl Client {
    pub fn connect() -> io::Result<Self> {
        let stream = UnixStream::connect(socket_path())?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        Ok(Client {
            reader: BufReader::new(stream.try_clone()?),
            writer: stream,
            line: String::new(),
            next_id: 1,
        })
    }

    /// Sends one command and waits for its reply; events in between are skipped.
    pub fn call(&mut self, cmd: Command) -> Result<Reply, String> {
        let id = self.next_id;
        self.next_id += 1;
        self.writer
            .write_all(encode(&Request { id, cmd }).as_bytes())
            .map_err(|e| e.to_string())?;
        loop {
            if !read_line(&mut self.reader, &mut self.line).map_err(|e| e.to_string())? {
                return Err("daemon closed the connection".into());
            }
            if let Ok(reply) = decode_reply(&self.line) {
                let rid = match &reply {
                    Reply::Ok { id } | Reply::Err { id, .. } | Reply::State { id, .. } => *id,
                };
                if rid == id {
                    return Ok(reply);
                }
            }
        }
    }

    /// Subscribes and turns the connection into a stream of events (blocking,
    /// no timeout); the iterator ends when the daemon goes away.
    pub fn subscribe(mut self) -> io::Result<Events> {
        match self.call(Command::Subscribe) {
            Ok(Reply::Ok { .. }) => {}
            Ok(other) => return Err(io::Error::other(format!("subscribe: {other:?}"))),
            Err(e) => return Err(io::Error::other(e)),
        }
        self.writer.set_read_timeout(None)?;
        Ok(Events {
            reader: self.reader,
            line: self.line,
            _writer: self.writer,
        })
    }
}

pub struct Events {
    reader: BufReader<UnixStream>,
    line: String,
    _writer: UnixStream,
}

impl Iterator for Events {
    type Item = Event;
    fn next(&mut self) -> Option<Event> {
        loop {
            if !read_line(&mut self.reader, &mut self.line).ok()? {
                return None;
            }
            if let Ok(e) = decode_event(&self.line) {
                return Some(e);
            }
        }
    }
}
