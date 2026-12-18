use super::valid_package;
type Result<T> = std::result::Result<T, String>;
const INVALID: &str = "无法识别 APK 二进制清单";

pub(super) struct Apk {
    pub package: String,
    pub version: Option<String>,
    pub code: u64,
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
    if index > pool.len() / 4 {
        return Err(INVALID.into());
    }
    let offset = u32_at(pool, table + index * 4)?;
    let data = pool
        .get(start..)
        .and_then(|data| data.get(offset..))
        .ok_or(INVALID)?;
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

pub(super) fn manifest(xml: &[u8]) -> Result<Apk> {
    let mut pos = u16_at(xml, 2)?;
    if u16_at(xml, 0)? != 3 || pos < 8 || u32_at(xml, 4)? != xml.len() {
        return Err(INVALID.into());
    }
    let mut pool = &[][..];
    while pos < xml.len() {
        let header = u16_at(xml, pos + 2)?;
        let size = u32_at(xml, pos + 4)?;
        if header < 8 || header > size || size > xml.len() - pos {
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
        let mut version = None;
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
                    "versionName" if a[15] == 3 => version = Some(value()?),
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

#[cfg(test)]
mod tests {
    use super::*;
    const TEST: &[u8] = include_bytes!("../../../../app/src/desktopTest/resources/apk/test.axml");
    const SPLIT: &[u8] = include_bytes!("../../../../app/src/desktopTest/resources/apk/split.axml");

    #[test]
    fn parses_binary_manifest_and_rejects_splits_and_bad_offsets() {
        let apk = manifest(TEST).unwrap();
        assert_eq!(apk.package, "dev.example.probe");
        assert_eq!(apk.version.as_deref(), Some("三.二"));
        assert_eq!(apk.code, 7);
        assert!(manifest(SPLIT).is_err());
        for offset in [12, 28, 40] {
            let mut invalid = TEST.to_vec();
            invalid[offset..offset + 4].fill(0xff);
            assert!(manifest(&invalid).is_err());
        }
        assert!(manifest(&TEST[..80]).is_err());
    }
}
