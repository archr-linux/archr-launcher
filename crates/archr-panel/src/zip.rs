//! A zip written straight to the browser: stored, never compressed (games
//! already are, and the console's processor is for them), so nothing is
//! kept on the card or in memory. Sizes and CRCs follow each file (data
//! descriptors); zip64 where a file, an offset or the count needs it.
use std::io::{self, Read, Write};
use std::time::SystemTime;

const BIG: u64 = u32::MAX as u64;
/// A descriptor follows, the name is UTF-8.
const FLAGS: u16 = 0x0808;

struct Done {
    name: String,
    crc: u32,
    size: u64,
    at: u64,
    wide: bool,
    dir: bool,
    when: (u16, u16),
}

pub struct Zip<W: Write> {
    out: W,
    at: u64,
    done: Vec<Done>,
}

impl<W: Write> Zip<W> {
    pub fn new(out: W) -> Self {
        Zip {
            out,
            at: 0,
            done: Vec::new(),
        }
    }

    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.at += bytes.len() as u64;
        self.out.write_all(bytes)
    }

    fn open(
        &mut self,
        name: &str,
        wide: bool,
        dir: bool,
        modified: Option<SystemTime>,
    ) -> io::Result<Done> {
        // Longer than a path on the card can be.
        let len =
            u16::try_from(name.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let d = Done {
            name: name.to_owned(),
            crc: 0,
            size: 0,
            at: self.at,
            wide,
            dir,
            when: dos(modified),
        };
        let mut h = Vec::with_capacity(64 + name.len());
        h.extend(0x0403_4b50u32.to_le_bytes());
        h.extend((if wide { 45u16 } else { 20 }).to_le_bytes());
        h.extend((if dir { 0x0800 } else { FLAGS }).to_le_bytes());
        h.extend(0u16.to_le_bytes());
        h.extend(d.when.0.to_le_bytes());
        h.extend(d.when.1.to_le_bytes());
        h.extend(0u32.to_le_bytes());
        let size = if wide { u32::MAX } else { 0 };
        h.extend(size.to_le_bytes());
        h.extend(size.to_le_bytes());
        h.extend(len.to_le_bytes());
        h.extend((if wide { 20u16 } else { 0 }).to_le_bytes());
        h.extend(name.as_bytes());
        if wide {
            h.extend(1u16.to_le_bytes());
            h.extend(16u16.to_le_bytes());
            h.extend([0u8; 16]);
        }
        self.put(&h)?;
        Ok(d)
    }

    /// `name` ends in a slash.
    pub fn folder(&mut self, name: &str, modified: Option<SystemTime>) -> io::Result<()> {
        let d = self.open(name, false, true, modified)?;
        self.done.push(d);
        Ok(())
    }

    /// At most `size` bytes of `from` (the size it had when it was found).
    pub fn file(
        &mut self,
        name: &str,
        size: u64,
        modified: Option<SystemTime>,
        from: impl Read,
    ) -> io::Result<()> {
        let mut d = self.open(name, size >= BIG, false, modified)?;
        let mut crc = crc32fast::Hasher::new();
        let mut from = from.take(size);
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = match from.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            crc.update(&buf[..n]);
            self.put(&buf[..n])?;
            d.size += n as u64;
        }
        d.crc = crc.finalize();
        let mut t = Vec::with_capacity(24);
        t.extend(0x0807_4b50u32.to_le_bytes());
        t.extend(d.crc.to_le_bytes());
        for _ in 0..2 {
            if d.wide {
                t.extend(d.size.to_le_bytes());
            } else {
                t.extend((d.size as u32).to_le_bytes());
            }
        }
        self.put(&t)?;
        self.done.push(d);
        Ok(())
    }

    /// The directory at the end; without it the file is not a zip.
    pub fn finish(mut self) -> io::Result<W> {
        let start = self.at;
        for d in std::mem::take(&mut self.done).iter() {
            let far = d.at >= BIG;
            let mut extra = Vec::new();
            if d.wide {
                extra.extend(d.size.to_le_bytes());
                extra.extend(d.size.to_le_bytes());
            }
            if far {
                extra.extend(d.at.to_le_bytes());
            }
            let mut h = Vec::with_capacity(96 + d.name.len());
            h.extend(0x0201_4b50u32.to_le_bytes());
            // Made by Unix, so the names are read as UTF-8.
            h.extend(0x032du16.to_le_bytes());
            h.extend((if d.wide || far { 45u16 } else { 20 }).to_le_bytes());
            h.extend((if d.dir { 0x0800 } else { FLAGS }).to_le_bytes());
            h.extend(0u16.to_le_bytes());
            h.extend(d.when.0.to_le_bytes());
            h.extend(d.when.1.to_le_bytes());
            h.extend(d.crc.to_le_bytes());
            let size = if d.wide { u32::MAX } else { d.size as u32 };
            h.extend(size.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend((d.name.len() as u16).to_le_bytes());
            h.extend(
                (if extra.is_empty() {
                    0
                } else {
                    extra.len() as u16 + 4
                })
                .to_le_bytes(),
            );
            h.extend([0u8; 6]);
            let mode: u32 = if d.dir {
                0o040_755 << 16 | 0x10
            } else {
                0o100_644 << 16
            };
            h.extend(mode.to_le_bytes());
            h.extend((if far { u32::MAX } else { d.at as u32 }).to_le_bytes());
            h.extend(d.name.as_bytes());
            if !extra.is_empty() {
                h.extend(1u16.to_le_bytes());
                h.extend((extra.len() as u16).to_le_bytes());
                h.extend(&extra);
            }
            self.put(&h)?;
            self.done.push(Done {
                name: String::new(),
                ..*d
            });
        }
        let (count, end) = (self.done.len() as u64, self.at);
        let mut t = Vec::with_capacity(98);
        if count >= u64::from(u16::MAX) || end >= BIG {
            t.extend(0x0606_4b50u32.to_le_bytes());
            t.extend(44u64.to_le_bytes());
            t.extend(0x032du16.to_le_bytes());
            t.extend(45u16.to_le_bytes());
            t.extend([0u8; 8]);
            t.extend(count.to_le_bytes());
            t.extend(count.to_le_bytes());
            t.extend((end - start).to_le_bytes());
            t.extend(start.to_le_bytes());
            t.extend(0x0706_4b50u32.to_le_bytes());
            t.extend(0u32.to_le_bytes());
            t.extend(end.to_le_bytes());
            t.extend(1u32.to_le_bytes());
        }
        let short = count.min(u64::from(u16::MAX)) as u16;
        t.extend(0x0605_4b50u32.to_le_bytes());
        t.extend([0u8; 4]);
        t.extend(short.to_le_bytes());
        t.extend(short.to_le_bytes());
        t.extend(((end - start).min(BIG) as u32).to_le_bytes());
        t.extend((start.min(BIG) as u32).to_le_bytes());
        t.extend([0u8; 2]);
        self.put(&t)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// (time, date) as a zip keeps them, in the console's time zone.
fn dos(t: Option<SystemTime>) -> (u16, u16) {
    let secs = t
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs()) as libc::time_t;
    // SAFETY: localtime_r fills the zeroed tm it is given.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&secs, &mut tm);
        tm
    };
    if tm.tm_year < 80 {
        return (0, 0x21);
    }
    (
        ((tm.tm_hour << 11) | (tm.tm_min << 5) | (tm.tm_sec / 2)) as u16,
        (((tm.tm_year - 80) << 9) | ((tm.tm_mon + 1) << 5) | tm.tm_mday) as u16,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Counts what is written past the start instead of keeping it.
    struct Hole {
        head: Vec<u8>,
        tail: Vec<u8>,
        total: u64,
    }
    impl Write for Hole {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.total += b.len() as u64;
            if self.head.len() < 200 {
                self.head.extend(b);
            }
            self.tail.extend(b);
            let cut = self.tail.len().saturating_sub(400);
            self.tail.drain(..cut);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_file_over_four_gigabytes_uses_the_wide_records() {
        let size = BIG + 5;
        let mut z = Zip::new(Hole {
            head: vec![],
            tail: vec![],
            total: 0,
        });
        z.file("a.iso", size, None, io::repeat(0)).unwrap();
        z.file("b", 1, None, Cursor::new(b"x")).unwrap();
        let h = z.finish().unwrap();
        // The local header's zip64 field, then both sizes in the directory
        // and the end records.
        assert_eq!(&h.head[18..26], &[0xFF; 8]);
        let has = |sig: u32| h.tail.windows(4).any(|w| w == sig.to_le_bytes());
        assert!(has(0x0606_4b50) && has(0x0706_4b50) && has(0x0605_4b50));
        assert!(
            h.tail
                .windows(8)
                .filter(|w| *w == size.to_le_bytes())
                .count()
                >= 2
        );
        assert!(h.total > size);
    }

    #[test]
    fn seventy_thousand_files_are_all_listed() {
        let mut z = Zip::new(Vec::new());
        for i in 0..70_000 {
            z.file(&format!("{i}"), 0, None, io::empty()).unwrap();
        }
        let a = zip::ZipArchive::new(Cursor::new(z.finish().unwrap())).unwrap();
        assert_eq!(a.len(), 70_000);
    }
}
