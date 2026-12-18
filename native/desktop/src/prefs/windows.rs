use super::Result;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
    System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ},
};

pub(super) fn dpapi(data: &[u8], protect: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into().map_err(|_| "应用密码过长")?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // DPAPI borrows the input for this call and returns an owned LocalAlloc buffer.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err("无法使用当前 Windows 用户保护或读取应用密码，请重新输入".into());
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(bytes)
    }
}

// java.util.prefs.WindowsPreferences encodes backslashes, capitals and non-ASCII
// UTF-16 units in REG_SZ. The legacy values remain read-only.
fn decode_path(raw: &str) -> Option<String> {
    let mut units = Vec::new();
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        units.push(match ch {
            '/' => match chars.next()? {
                '/' => b'\\' as u16,
                'u' => {
                    let mut value = 0;
                    for _ in 0..4 {
                        value = value * 16 + chars.next()?.to_digit(16)? as u16;
                    }
                    value
                }
                c if c.is_ascii_uppercase() => c as u16,
                _ => return None,
            },
            '\\' => b'/' as u16,
            c => c as u16,
        });
    }
    String::from_utf16(&units).ok()
}

pub(super) fn legacy_tool(name: &str) -> String {
    legacy_value(r"tools\overrides", name)
}

pub fn legacy_peer(name: &str) -> String {
    legacy_value("verified-peers", name)
}

fn legacy_value(subkey: &str, name: &str) -> String {
    if std::env::var_os(super::PROFILE).is_some() {
        return String::new();
    }
    let path: Vec<_> = format!(r"Software\JavaSoft\Prefs\dev\rprobedesk\{subkey}")
        .encode_utf16()
        .chain([0])
        .collect();
    let name: Vec<_> = name.encode_utf16().chain([0]).collect();
    let mut buffer = vec![0u16; 65536];
    let mut size = (buffer.len() * 2) as u32;
    // The registry API takes null-terminated names and a buffer length in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return String::new();
    }
    let raw = String::from_utf16_lossy(&buffer[..size as usize / 2]);
    decode_path(raw.trim_end_matches('\0')).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn java_registry_path() {
        assert_eq!(
            super::decode_path("/C:///u8BBE/u5907///Adb//adb.exe").unwrap(),
            r"C:\设备\Adb\adb.exe"
        );
    }
}
