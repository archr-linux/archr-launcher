//! What the pages the app serves on the LAN share (the key page of
//! `spotify::pair`, Wi-Fi Transfer): the address of the default route, the
//! first free port, a random six-digit PIN, the form helpers. std only.
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::ops::RangeInclusive;

/// The address the default route leaves from: a UDP socket "connected"
/// to a documentation address (RFC 5737; nothing is sent) reads it from
/// the routing table.
pub fn lan_ip() -> io::Result<IpAddr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
    let ip = s.local_addr()?.ip();
    if ip.is_unspecified() || ip.is_loopback() {
        return Err(ErrorKind::NetworkUnreachable.into());
    }
    Ok(ip)
}

/// The first port of `ports` free on `ip`.
pub fn listen(ip: IpAddr, ports: RangeInclusive<u16>) -> io::Result<TcpListener> {
    let mut last = io::Error::from(ErrorKind::AddrInUse);
    for port in ports {
        match TcpListener::bind((ip, port)) {
            Ok(l) => return Ok(l),
            Err(e) if e.kind() == ErrorKind::AddrInUse => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Six random digits (getrandom, no modulo bias).
pub fn draw_pin() -> io::Result<String> {
    loop {
        let salt = crate::prefs::new_salt()?;
        let n = u32::from_le_bytes([salt[0], salt[1], salt[2], salt[3]]);
        // 4_294_000_000 is a multiple of a million.
        if n < 4_294_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

pub fn spaced(pin: &str) -> String {
    format!("{} {}", &pin[..3], &pin[3..])
}

/// Same length, every byte compared.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// `name`'s value in an `application/x-www-form-urlencoded` text.
pub fn form_value(text: &str, name: &str) -> Option<String> {
    text.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(k)? == name).then(|| decode(v)).flatten()
    })
}

/// `+` is a space, `%XX` a byte; None for broken escapes or bad UTF-8.
pub fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let h = s.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(h, 16).ok()?);
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}
