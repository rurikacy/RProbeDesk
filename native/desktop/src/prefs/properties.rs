//! Java Properties.load(InputStream) / store(OutputStream) compatibility.
use super::{Props, Result};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use uuid::Uuid;

const SPACE: &[char] = &[' ', '\t', '\x0c'];

fn decode(text: &str) -> Result<String> {
    let mut units = Vec::with_capacity(text.len());
    let mut input = text.chars();
    while let Some(c) = input.next() {
        // The input is ISO-8859-1. Only \u escapes can introduce surrogate pairs.
        let unit = if c != '\\' {
            c as u16
        } else {
            match input.next() {
                Some('t') => 9,
                Some('n') => 10,
                Some('r') => 13,
                Some('f') => 12,
                Some('u') => {
                    let mut value = 0;
                    for _ in 0..4 {
                        let digit = input
                            .next()
                            .and_then(|c| c.to_digit(16))
                            .ok_or("配置包含无效的 Unicode 转义")?;
                        value = value * 16 + digit as u16;
                    }
                    value
                }
                Some(ch) => ch as u16,
                None => break,
            }
        };
        units.push(unit);
    }
    String::from_utf16(&units).map_err(|_| "配置包含无效的 UTF-16 字符".into())
}

pub(super) fn parse(bytes: &[u8]) -> Result<Props> {
    let mut props = Props::new();
    let content: String = bytes.iter().copied().map(char::from).collect();
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = content.split('\n');
    while let Some(line) = lines.next() {
        let line = line.trim_start_matches(SPACE);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let mut line = line.to_owned();
        while line.bytes().rev().take_while(|c| *c == b'\\').count() % 2 == 1 {
            line.pop();
            let Some(next) = lines.next() else { break };
            line.push_str(next.trim_start_matches(SPACE));
        }
        let mut escaped = false;
        let mut end = line.len();
        for (pos, c) in line.char_indices() {
            if !escaped && (SPACE.contains(&c) || matches!(c, '=' | ':')) {
                end = pos;
                break;
            }
            escaped = c == '\\' && !escaped;
        }
        let rest = line[end..].trim_start_matches(SPACE);
        let value = rest
            .strip_prefix(['=', ':'])
            .unwrap_or(rest)
            .trim_start_matches(SPACE);
        props.insert(decode(&line[..end])?, decode(value)?);
    }
    Ok(props)
}

fn escape(out: &mut String, text: &str, key: bool) {
    for (i, ch) in text.chars().enumerate() {
        match ch {
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\x0c' => out.push_str("\\f"),
            ' '..='~' => {
                if "\\=:#!".contains(ch) || (ch == ' ' && (key || i == 0)) {
                    out.push('\\');
                }
                out.push(ch);
            }
            _ => {
                for unit in ch.encode_utf16(&mut [0; 2]) {
                    write!(out, "\\u{unit:04X}").unwrap();
                }
            }
        }
    }
}

pub(super) fn encode(props: &Props) -> Vec<u8> {
    let mut out = String::new();
    for (key, value) in props {
        escape(&mut out, key, true);
        out.push('=');
        escape(&mut out, value, false);
        out.push('\n');
    }
    out.into_bytes()
}

pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = path.with_file_name(format!("desk-{}.tmp", Uuid::new_v4()));
    let mut file = File::create_new(&temp)?;
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(err) = written.and_then(|_| fs::rename(&temp, path)) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_properties_round_trip() {
        let props = parse(b" # note\\\r\nk\\ ey : \\ \\u8BBE\\u5907\\uD83D\\uDCF1\\\r\n  \xe9\\nC\\:\\\\ADB\r!test").unwrap();
        assert_eq!(props["k ey"], " 设备📱é\nC:\\ADB");
        assert_eq!(parse(&encode(&props)).unwrap(), props);
        assert!(parse(b"a=\\u00gg").is_err());
    }
}
