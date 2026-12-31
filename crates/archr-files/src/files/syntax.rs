//! Line tokenizer for the editor's and the script output's colours (F131,
//! S40h/S40n). One line at a time, no state across lines; only the spans
//! that are not plain text are returned, ordered and disjoint, as byte ranges
//! on char boundaries.
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Sh,
    Ini,
    M3u,
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tok {
    Text,
    Comment,
    String,
    Keyword,
    Variable,
    Key,
    Section,
    Number,
}

const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "ash", "dash", "ksh"];

/// The language of a file: a shell shebang wins over the name.
pub fn lang_of(name: &str, first_line: &str) -> Lang {
    if let Some(rest) = first_line.trim_start().strip_prefix("#!") {
        let mut words = rest.split_whitespace();
        let base = |w: &str| w.rsplit('/').next().unwrap_or("").to_owned();
        let mut prog = words.next().map(base).unwrap_or_default();
        if prog == "env" {
            prog = words
                .find(|w| !w.starts_with('-') && !w.contains('='))
                .map(base)
                .unwrap_or_default();
        }
        if SHELLS.contains(&prog.as_str()) {
            return Lang::Sh;
        }
    }
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("sh" | "bash") => Lang::Sh,
        Some("ini" | "cfg" | "conf" | "desktop" | "service" | "pls") => Lang::Ini,
        Some("m3u" | "m3u8") => Lang::M3u,
        _ => Lang::Plain,
    }
}

const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
    "in", "function", "select", "return", "exit", "break", "continue", "local", "export",
    "readonly", "echo", "printf", "read", "cd", "source", "eval", "exec", "set", "unset", "shift",
    "trap", "test", "true", "false",
];

pub fn tokens(lang: Lang, line: &str) -> Vec<(Tok, Range<usize>)> {
    match lang {
        Lang::Sh => sh(line),
        Lang::Ini => ini(line),
        Lang::M3u => {
            if line.trim_start().starts_with('#') {
                let s = line.len() - line.trim_start().len();
                vec![(Tok::Comment, s..line.len())]
            } else {
                Vec::new()
            }
        }
        Lang::Plain => Vec::new(),
    }
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn sh(line: &str) -> Vec<(Tok, Range<usize>)> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b'#' if i == 0 || b[i - 1].is_ascii_whitespace() || b";|&(".contains(&b[i - 1]) => {
                out.push((Tok::Comment, i..b.len()));
                break;
            }
            b'"' | b'\'' => {
                let start = i;
                i += 1;
                while i < b.len() && b[i] != c {
                    if c == b'"' && b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i = (i + 1).min(b.len());
                out.push((Tok::String, start..i));
            }
            b'$' => {
                let start = i;
                i += 1;
                if i < b.len() && b[i] == b'{' {
                    while i < b.len() && b[i] != b'}' {
                        i += 1;
                    }
                    i = (i + 1).min(b.len());
                } else if i < b.len() && b[i] == b'(' {
                    // command substitution: only the "$(" marks it
                    i += 1;
                } else if i < b.len() && (is_word(b[i]) || b"?!#@*$-".contains(&b[i])) {
                    if is_word(b[i]) {
                        while i < b.len() && is_word(b[i]) {
                            i += 1;
                        }
                    } else {
                        i += 1;
                    }
                } else {
                    continue;
                }
                out.push((Tok::Variable, start..i));
            }
            c if is_word(c) => {
                let start = i;
                while i < b.len() && (is_word(b[i]) || b[i] == b'-' || b[i] == b'.') {
                    i += 1;
                }
                let w = &line[start..i];
                // `name=` is an assignment, not a command word
                let assign = i < b.len() && b[i] == b'=';
                if !assign && KEYWORDS.contains(&w) {
                    out.push((Tok::Keyword, start..i));
                } else if !w.is_empty() && w.bytes().all(|d| d.is_ascii_digit()) {
                    out.push((Tok::Number, start..i));
                }
            }
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    out.retain(|(_, r)| r.end <= line.len());
    out
}

fn is_number(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().any(|d| d.is_ascii_digit())
        && s.bytes()
            .all(|d| d.is_ascii_digit() || d == b'.' || d == b'-')
}

fn ini(line: &str) -> Vec<(Tok, Range<usize>)> {
    let t = line.trim_start();
    let s = line.len() - t.len();
    let mut out = Vec::new();
    if t.starts_with(';') || t.starts_with('#') {
        out.push((Tok::Comment, s..line.len()));
    } else if t.starts_with('[') {
        let end = t.find(']').map_or(line.len(), |p| s + p + 1);
        out.push((Tok::Section, s..end));
    } else if let Some(eq) = t.find('=') {
        let key = t[..eq].trim_end();
        if !key.is_empty() {
            out.push((Tok::Key, s..s + key.len()));
        }
        let rest = &line[s + eq + 1..];
        let v = rest.trim();
        let vs = s + eq + 1 + (rest.len() - rest.trim_start().len());
        if is_number(v) {
            out.push((Tok::Number, vs..vs + v.len()));
        } else if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
            out.push((Tok::String, vs..vs + v.len()));
        }
    }
    out
}
