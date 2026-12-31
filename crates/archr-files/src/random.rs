//! Random bytes from the kernel.
use std::io;

/// Sixteen random bytes (the kernel's `getrandom`).
pub fn bytes16() -> io::Result<[u8; 16]> {
    let mut salt = [0u8; 16];
    let mut got = 0;
    while got < salt.len() {
        // SAFETY: the pointer and length are those of `salt`'s rest.
        let n = unsafe { libc::getrandom(salt[got..].as_mut_ptr().cast(), salt.len() - got, 0) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        got += n as usize;
    }
    Ok(salt)
}
