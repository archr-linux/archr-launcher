//! What the servers that take files from the LAN share: who may talk to
//! them, the name a file is stored under, the rename that never replaces.
use crate::files::free_name;
use std::ffi::CString;
use std::fs;
use std::io::{self, ErrorKind};
use std::net::IpAddr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// Whether a peer may talk to the server: the LAN, never a public address.
pub fn lan_peer(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            let s = v6.segments();
            v6.is_loopback() || (s[0] & 0xFE00) == 0xFC00 || (s[0] & 0xFFC0) == 0xFE80
        }
    }
}

/// Characters that read the other way round or hide (bidirectional
/// controls, zero-width marks, the BOM).
fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// The base name of `raw` (everything up to the last `/` or `\` is
/// dropped) made safe for any card: controls and invisible marks removed,
/// characters exFAT refuses made `_`, trailing dots and blanks cut. None
/// for an empty or hidden (leading dot) name.
pub fn safe_name(raw: &str) -> Option<String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = base
        .chars()
        .filter(|c| !c.is_control() && !invisible(*c))
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let end = name.trim_end_matches(['.', ' ']).len();
    name.truncate(end);
    let start = name.len() - name.trim_start().len();
    name.drain(..start);
    if name.is_empty() || name.starts_with('.') {
        return None;
    }
    Some(name)
}

/// `part` renamed to a free name in `dir`, never over a file: where the
/// file system has `RENAME_NOREPLACE` the kernel refuses an existing
/// name; elsewhere (exFAT) the free name just chosen is renamed to.
pub fn place(part: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    for _ in 0..1000 {
        let target = free_name(dir, name);
        match rename_noreplace(part, &target) {
            Ok(()) => return Ok(target),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e)
                if matches!(
                    e.raw_os_error(),
                    Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP)
                ) =>
            {
                if fs::symlink_metadata(&target).is_ok() {
                    continue;
                }
                fs::rename(part, &target)?;
                return Ok(target);
            }
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    const RENAME_NOREPLACE: libc::c_uint = 1;
    let from = CString::new(from.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    let to = CString::new(to.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    // SAFETY: both are valid NUL-terminated paths for the call's duration.
    let r = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
