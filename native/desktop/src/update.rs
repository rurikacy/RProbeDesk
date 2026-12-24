use reqwest::blocking::Client;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::process::Command;
use std::time::Duration;

const RELEASES: &str = "https://github.com/rurikacy/RProbeDesk/releases";

fn version(s: &str) -> Result<[u32; 3], String> {
    s.split('.')
        .map(|v| v.parse::<u32>())
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .and_then(|p| p.try_into().ok())
        .ok_or("无法识别发布版本".into())
}

fn client(timeout: u64) -> Result<Client, String> {
    Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(timeout))
        .user_agent(concat!("RProbeDesk/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

pub fn check() -> Result<Value, String> {
    let response = client(15)?
        .head(format!("{RELEASES}/latest"))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let tag = response
        .url()
        .as_str()
        .strip_prefix(&format!("{RELEASES}/tag/v"))
        .ok_or("发布地址无效")?;
    Ok(if version(tag)? > version(env!("CARGO_PKG_VERSION"))? {
        json!(tag)
    } else {
        Value::Null
    })
}

fn checksum<'a>(manifest: &'a str, name: &str) -> Result<&'a str, String> {
    let hashes = manifest
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let hash = fields.next()?;
            (fields.next()?.trim_start_matches('*') == name
                && fields.next().is_none()
                && hash.len() == 64
                && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then_some(hash)
        })
        .collect::<Vec<_>>();
    match hashes.as_slice() {
        [hash] => Ok(hash),
        _ => Err("缺少唯一有效的 SHA-256 校验值".into()),
    }
}

pub fn download(tag: &str) -> Result<Value, String> {
    if version(tag)? <= version(env!("CARGO_PKG_VERSION"))? {
        return Err("无可用升级".into());
    }
    let name = format!("RProbeDesk-{tag}-windows-x64.exe");
    let client = client(300)?;
    let get = |file: &str| {
        client
            .get(format!("{RELEASES}/download/v{tag}/{file}"))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())
    };
    let mut manifest = String::new();
    get("SHA256SUMS.txt")?
        .take(65536)
        .read_to_string(&mut manifest)
        .map_err(|e| e.to_string())?;
    let expected = checksum(&manifest, &name)?;
    let mut response = get(&name)?;
    let installer = verified_installer(&mut response, expected)?;
    Command::new(&installer)
        .current_dir(installer.parent().unwrap())
        .arg("/S")
        .arg(format!("/UPDATEPID={}", std::process::id()))
        .spawn()
        .map_err(|e| format!("无法启动安装程序：{e}"))?;
    // The installer still needs its own image until setup completes.
    let _ = installer.keep();
    Ok(json!(true))
}

fn verified_installer(input: &mut impl Read, expected: &str) -> Result<tempfile::TempPath, String> {
    let mut file = tempfile::Builder::new()
        .prefix("RProbeDesk-update-")
        .suffix(".exe")
        .tempfile()
        .map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let n = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
    }
    file.flush().map_err(|e| e.to_string())?;
    if !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(expected) {
        return Err("安装包校验失败".into());
    }
    Ok(file.into_temp_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_verified_bytes_can_be_launched() {
        let digest = format!("{:x}", Sha256::digest(b"installer"));
        assert!(verified_installer(&mut &b"corrupt"[..], &digest).is_err());
        let path = verified_installer(&mut &b"installer"[..], &digest).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"installer");
        assert_eq!(path.extension().unwrap(), "exe");
    }

    #[test]
    fn check_tag_and_exact_asset() {
        assert!(version("1.10.0").unwrap() > version("1.4.0").unwrap());
        assert!(version("1.4.0/../foo").is_err());
        let line = format!("{} *setup.exe", "a".repeat(64));
        assert!(checksum(&line, "setup.exe").is_ok());
        assert!(checksum(&line, "up.exe").is_err());
        assert!(checksum(&format!("{line}\n{line}"), "setup.exe").is_err());
    }
}
