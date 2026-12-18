use super::progress;
use super::{
    confirm, current_user, io_error, packages, run_change, user_for, valid_package, Result,
};
use crate::device::Session;
use reqwest::{blocking::Client, header, redirect, Url};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::time::Duration;
use uuid::Uuid;
use zip::ZipArchive;

const INVALID: &str = "无法识别 APK 二进制清单";
const MAX_MANIFEST: u64 = 8 * 1024 * 1024;

struct Apk {
    package: String,
    version: String,
    code: u64,
}

fn u16_at(buf: &[u8], offset: usize) -> Result<usize> {
    let bytes = buf.get(offset..offset + 2).ok_or(INVALID)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]) as usize)
}

fn u32_at(buf: &[u8], offset: usize) -> Result<usize> {
    let bytes = buf.get(offset..offset + 4).ok_or(INVALID)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
}

// Android's binary XML pool stores lengths as one or two units in the pool's encoding.
fn pool_string(pool: &[u8], index: usize) -> Result<String> {
    if index >= u32_at(pool, 8)? {
        return Err(INVALID.into());
    }
    let table = u16_at(pool, 2)?;
    let start = u32_at(pool, 20)?;
    let offset = u32_at(pool, table + index * 4)?;
    let data = pool.get(start + offset..).ok_or(INVALID)?;
    let utf8 = u32_at(pool, 16)? & 0x100 != 0;
    let mut p = 0;
    let mut unit = || -> Result<usize> {
        let n = if utf8 {
            *data.get(p).ok_or(INVALID)? as usize
        } else {
            u16_at(data, p)?
        };
        p += if utf8 { 1 } else { 2 };
        Ok(n)
    };
    let mut length = || -> Result<usize> {
        let n = unit()?;
        let flag = if utf8 { 128 } else { 32768 };
        Ok(if n < flag {
            n
        } else {
            (n - flag) * flag * 2 + unit()?
        })
    };
    let n = length()?;
    if n > 16_384 {
        return Err(INVALID.into());
    }
    if utf8 {
        let bytes = length()?;
        return String::from_utf8(data.get(p..p + bytes).ok_or(INVALID)?.to_vec())
            .map_err(|_| INVALID.into());
    }
    let bytes = data.get(p..p + 2 * n).ok_or(INVALID)?;
    String::from_utf16(
        &bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect::<Vec<_>>(),
    )
    .map_err(|_| INVALID.into())
}

fn manifest(xml: &[u8]) -> Result<Apk> {
    let mut pos = u16_at(xml, 2)?;
    if u16_at(xml, 0)? != 3 || pos < 8 || u32_at(xml, 4)? != xml.len() {
        return Err(INVALID.into());
    }
    let mut pool = &[][..];
    while pos < xml.len() {
        let header = u16_at(xml, pos + 2)?;
        let size = u32_at(xml, pos + 4)?;
        if header < 8 || header > size {
            return Err(INVALID.into());
        }
        let chunk = xml.get(pos..pos + size).ok_or(INVALID)?;
        pos += size;
        match u16_at(chunk, 0)? {
            1 if header >= 28 => {
                pool = chunk;
                continue;
            }
            0x0102 if header >= 16 => {}
            _ => continue,
        }
        let root = &chunk[header..];
        let start = u16_at(root, 8)?;
        let stride = u16_at(root, 10)?;
        let count = u16_at(root, 12)?;
        let string = |index| pool_string(pool, index);
        if start < 20
            || stride < 20
            || start + count * stride > root.len()
            || string(u32_at(root, 4)?)? != "manifest"
        {
            return Err(INVALID.into());
        }
        let mut package = String::new();
        let mut version = String::new();
        let (mut low, mut high) = (0, 0);
        const NONE: usize = u32::MAX as usize;
        for a in root[start..].chunks_exact(stride).take(count) {
            let ns = u32_at(a, 0)?;
            let key = string(u32_at(a, 4)?)?;
            let data = u32_at(a, 16)?;
            let index = if a[15] == 3 { data } else { u32_at(a, 8)? };
            let value = || {
                if index == NONE {
                    Ok(String::new())
                } else {
                    string(index)
                }
            };
            if ns == NONE {
                match key.as_str() {
                    "package" => package = value()?,
                    "split" if !value()?.is_empty() => {
                        return Err("请选择单个完整 APK，当前文件是分包".into())
                    }
                    _ => {}
                }
            } else if string(ns)? == "http://schemas.android.com/apk/res/android" {
                match key.as_str() {
                    "versionName" if a[15] == 3 => version = value()?,
                    "versionCode" => low = data,
                    "versionCodeMajor" => high = data,
                    "isSplitRequired" if data != 0 => return Err("此 APK 需要配套分包".into()),
                    "requiredSplitTypes" if !value()?.trim().is_empty() => {
                        return Err("此 APK 需要配套分包".into())
                    }
                    _ => {}
                }
            }
        }
        if !valid_package(&package) || high > i32::MAX as usize {
            return Err(INVALID.into());
        }
        return Ok(Apk {
            package,
            version,
            code: ((high as u64) << 32) | low as u64,
        });
    }
    Err(INVALID.into())
}

fn inspect(file: File) -> Result<Apk> {
    let mut archive = ZipArchive::new(file).map_err(|_| "文件不是有效的 APK，或下载未完成")?;
    let entry = archive
        .by_name("AndroidManifest.xml")
        .map_err(|_| "文件中缺少 AndroidManifest.xml")?;
    let expected = entry.size();
    if !(8..=MAX_MANIFEST).contains(&expected) {
        return Err(INVALID.into());
    }
    let mut xml = Vec::with_capacity(expected as usize);
    if entry
        .take(expected + 1)
        .read_to_end(&mut xml)
        .map_err(io_error)?
        != expected as usize
    {
        return Err(INVALID.into());
    }
    manifest(&xml)
}

fn stage(
    input: &mut impl Read,
    file: &mut File,
    expected: Option<u64>,
    phase: &'static str,
) -> Result<()> {
    progress::phase(phase, expected)?;
    let mut bytes = [0; 65536];
    let mut received = 0;
    loop {
        let n = input.read(&mut bytes).map_err(io_error)?;
        if n == 0 {
            break;
        }
        file.write_all(&bytes[..n]).map_err(io_error)?;
        received += n as u64;
        progress::advance(n as u64).map_err(io_error)?;
    }
    progress::phase("", None)?;
    if expected.is_some_and(|n| n != received) {
        return Err("APK 传输不完整".into());
    }
    Ok(())
}

fn download(input: &str, file: &mut File, en: bool) -> Result<Option<String>> {
    let mut url = Url::parse(input.trim()).map_err(|_| "链接格式无效")?;
    let client = Client::builder()
        .redirect(redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    for _ in 0..10 {
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("请输入有效的 HTTP 或 HTTPS 直链".into());
        }
        let source = url.authority().to_owned();
        if url.scheme() == "http"
            && !confirm(
                if en {
                    "Allow unencrypted HTTP download?"
                } else {
                    "允许明文 HTTP 下载？"
                },
                &source,
            )
        {
            return Ok(None);
        }
        let mut response = client
            .get(url.clone())
            .header(header::ACCEPT_ENCODING, "identity")
            .send()
            .map_err(|e| e.without_url().to_string())?;
        match response.status().as_u16() {
            301 | 302 | 303 | 307 | 308 => {
                let next = response
                    .headers()
                    .get(header::LOCATION)
                    .and_then(|s| s.to_str().ok())
                    .and_then(|s| url.join(s).ok())
                    .ok_or("无效重定向")?;
                if url.scheme() == "https" && next.scheme() == "http" {
                    return Err("HTTPS 被重定向到明文 HTTP，请重新核对来源".into());
                }
                url = next;
            }
            200 => {
                let size = response.content_length();
                stage(&mut response, file, size, "download")?;
                return Ok(Some(source));
            }
            status => return Err(format!("下载失败 · HTTP {status}")),
        }
    }
    Err("重定向次数过多".into())
}

fn installed(device: &Session, pkg: &str, user: u32) -> Result<Option<String>> {
    let response = device.shell(&format!(
        "pm list packages --show-versioncode --user {user} {pkg}"
    ))?;
    let version = packages(&response)
        .find(|p| p.0 == pkg)
        .map(|p| p.1.to_owned());
    Ok(version)
}

pub(super) fn install(device: &Session, data: &Value) -> Result<Value> {
    let user = user_for(device, data)?;
    let en = data["en"] == true;
    // Install the same staged bytes that were inspected and approved.
    let mut file = tempfile::NamedTempFile::new().map_err(io_error)?;
    let source = if let Some(url) = data["url"].as_str() {
        let Some(host) = download(url, file.as_file_mut(), en)? else {
            return Ok(Value::Null);
        };
        host
    } else {
        let path = match data["path"].as_str() {
            Some(path) => std::path::PathBuf::from(path),
            None => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("APK", &["apk"])
                    .pick_file()
                else {
                    return Ok(Value::Null);
                };
                path
            }
        };
        let mut input = File::open(&path).map_err(io_error)?;
        let length = input.metadata().map_err(io_error)?.len();
        stage(&mut input, file.as_file_mut(), Some(length), "read")?;
        path.display().to_string()
    };
    let apk = inspect(file.reopen().map_err(io_error)?)?;
    let pkg = &apk.package;
    let version = apk
        .version
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect::<String>();
    let length = file.as_file().metadata().map_err(io_error)?.len();
    let target = data["target"].as_str().unwrap_or_default();
    let user_label = if en { "Android user" } else { "Android 用户" };
    let mut info = format!(
        "{target} · {user_label} {user}\n{pkg}\n{version} ({})\n{source} · {length} B",
        apk.code
    );
    let existing = installed(device, pkg, user)?;
    if let Some(old) = &existing {
        info.push_str(&if en {
            format!("\nThis replaces the installed version ({old}).")
        } else {
            format!("\n将替换设备上的现有版本（{old}）。")
        });
    }
    if !confirm(if en { "Install APK?" } else { "安装 APK？" }, &info) {
        return Ok(Value::Null);
    }
    let path = format!("/data/local/tmp/rpd-{}.apk", Uuid::new_v4());
    progress::phase("upload", Some(length))?;
    let result = device
        .push(file.path(), &path, &mut progress::advance)
        .and_then(|_| {
            progress::phase("", None)?;
            if current_user(device)? != user || installed(device, pkg, user)? != existing {
                return Err("Android 用户或应用版本已变化，请重新选择 APK".into());
            }
            run_change(device, &format!("pm install -r --user {user} {path}"))
        });
    device
        .shell(&format!("rm -f {path}"))
        .map_err(|_| format!("请核实安装状态及暂存文件 · {path}"))?;
    result?;
    if installed(device, pkg, user)? != Some(apk.code.to_string()) {
        return Err("未能核实安装版本，请刷新应用列表".into());
    }
    Ok(json!(pkg))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST: &[u8] = include_bytes!("../../../../app/src/desktopTest/resources/apk/test.axml");
    const SPLIT: &[u8] = include_bytes!("../../../../app/src/desktopTest/resources/apk/split.axml");

    #[test]
    fn read_binary_manifest() {
        let apk = manifest(TEST).unwrap();
        assert_eq!(apk.package, "dev.example.probe");
        assert_eq!(apk.version, "三.二");
        assert_eq!(apk.code, 7);
        assert!(manifest(SPLIT).is_err());
    }

    #[test]
    fn reads_staged_apk_and_rejects_missing_manifest() {
        for entry in ["AndroidManifest.xml", "other.xml"] {
            let file = tempfile::NamedTempFile::new().unwrap();
            let mut archive = zip::ZipWriter::new(file.reopen().unwrap());
            archive
                .start_file(entry, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(TEST).unwrap();
            archive.finish().unwrap();
            assert_eq!(
                inspect(file.reopen().unwrap()).is_ok(),
                entry == "AndroidManifest.xml"
            );
        }
    }

    #[test]
    fn invalid_sources_are_rejected_before_any_download() {
        let mut file = tempfile::tempfile().unwrap();
        for address in [
            "file:///unsafe.apk",
            "https://person:secret@example.test/app.apk",
            "bad",
        ] {
            assert!(download(address, &mut file, false).is_err());
        }
    }

    #[test]
    fn truncated_chunks_are_rejected() {
        for n in 8..TEST.len() {
            let mut xml = TEST[..n].to_vec();
            xml[4..8].copy_from_slice(&(n as u32).to_le_bytes());
            if n < 0x318 {
                assert!(manifest(&xml).is_err());
            }
        }
        let mut xml = TEST.to_vec();
        xml[0x28..0x2c].fill(0xff);
        assert!(manifest(&xml).is_err());
    }
}
