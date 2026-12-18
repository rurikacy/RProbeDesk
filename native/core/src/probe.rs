//! Shared Windows and Android device identity and details.
use jni::{
    objects::{JClass, JObject, JString},
    sys::{jboolean, jobjectArray, jstring},
    JNIEnv,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// Redact on the device before any configuration data crosses the connection.
pub const DETAILS: &str = r#"
echo @wifi
cmd wifi status 2>/dev/null | grep -m1 '^WifiInfo:'
echo @profiles
dumpsys wifi 2>/dev/null | awk '
  /Configured networks Begin/ {inside=1; next}
  /Configured networks End/ {inside=0}
  inside && /^[* ]*ID: [0-9]+ SSID:/ {id=$0; sub(/^[* ]*ID: /,"",id); sub(/ .*/,"",id)}
  inside && id!="" && ($1=="macRandomizationSetting:" || $1=="mRandomizedMacAddress:") {print id, $1, $2}'
echo @props
getprop | awk -F "]: " '{if(tolower($1) ~ /serialno|password|credential|secret|token/) print $1 "]: [•••]"; else print}'
for ns in global system secure; do
  echo "@$ns"
  settings --user current list "$ns" 2>/dev/null | awk -F= 'NF>=2 {if(tolower($1) ~ /android_id|password|credential|secret|token|private_key|bluetooth_addr/) print $1 "=•••"; else print}'
done
echo @memory
cat /proc/meminfo 2>/dev/null
echo @battery
dumpsys battery 2>/dev/null
echo @features
pm list features 2>/dev/null
echo @systemInfo
printf 'Kernel='; uname -r
printf 'SELinux='; getenforce
true
"#;

#[derive(Default)]
pub struct Probe {
    pub facts: BTreeMap<String, String>,
    pub digest: Option<String>,
}

impl Probe {
    pub fn parse(output: &str) -> Result<Self, String> {
        let mut facts: BTreeMap<String, String> = BTreeMap::new();
        for (key, value) in output.lines().filter_map(|line| line.split_once('=')) {
            if !value.trim().is_empty() {
                let saved = facts.entry(key.to_owned()).or_default();
                if !saved.is_empty() {
                    saved.push_str(" · ");
                }
                saved.push_str(value.trim());
            }
        }
        if !facts.contains_key("型号")
            || !facts.contains_key("Android")
            || facts
                .get("Android 用户")
                .and_then(|v| v.parse::<u32>().ok())
                .is_none()
        {
            return Err("无法核实目标型号、Android 版本或当前用户，请检查设备授权".into());
        }
        let mut ids = Vec::new();
        for key in ["serial", "androidId"] {
            if let Some(id) = facts.remove(key) {
                if (4..=128).contains(&id.len())
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                    && id.bytes().any(|b| b != b'0')
                    && !matches!(
                        id.to_ascii_lowercase().as_str(),
                        "unknown" | "null" | "none" | "0123456789abcdef" | "9774d56d682e549c"
                    )
                {
                    ids.push(format!("{key}={id}"));
                }
            }
        }
        let digest =
            (!ids.is_empty()).then(|| format!("{:x}", Sha256::digest(ids.join("\n").as_bytes())));
        Ok(Self { facts, digest })
    }
}

pub fn review_reason(
    changed: bool,
    check_ids: bool,
    known: bool,
    previous_id: &str,
    current_id: &str,
    previous_model: &str,
    current_model: &str,
) -> Option<&'static str> {
    if changed {
        Some("连接地址已变更")
    } else if check_ids && !previous_id.is_empty() && previous_id != current_id {
        Some("该地址返回的设备标识与上次不同")
    } else if check_ids && current_id.is_empty() {
        Some("当前设备未提供可供下次核对的标识")
    } else if !previous_model.is_empty() && previous_model != current_model {
        Some("设备型号与上次不同")
    } else if check_ids && known && previous_id.is_empty() {
        Some("上次连接没有可核对的设备标识")
    } else {
        None
    }
}

// The Android client uses short field names on the wire. Ignore unknown keys,
// particularly anything the device could inject into the visible facts list.
fn android_probe(output: &str) -> Result<Probe, String> {
    let mut fields = String::new();
    for (key, value) in output.lines().filter_map(|line| line.split_once('=')) {
        let name = match key {
            "model" => "型号",
            "release" => "Android",
            "user" => "Android 用户",
            "sdk" => "SDK",
            "abi" => "ABI",
            "brand" => "制造商",
            "soc" => "SoC",
            "board" => "硬件平台",
            "patch" => "安全补丁",
            "size" => "分辨率",
            "density" => "显示密度 (dpi)",
            "mac" => "MAC",
            "serial" | "androidId" => key,
            _ => continue,
        };
        fields.push_str(name);
        fields.push('=');
        fields.push_str(value);
        fields.push('\n');
    }
    let mut result = Probe::parse(&fields)?;
    result
        .facts
        .entry("MAC".into())
        .or_insert_with(|| "不可用".into());
    Ok(result)
}

fn strings(env: &mut JNIEnv, items: &[&str]) -> jni::errors::Result<jobjectArray> {
    let array = env.new_object_array(items.len() as i32, "java/lang/String", JObject::null())?;
    for (i, text) in items.iter().enumerate() {
        let item = env.auto_local(env.new_string(text)?);
        env.set_object_array_element(&array, i as i32, &item)?;
    }
    Ok(array.into_raw())
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeCore_probe(
    mut env: JNIEnv,
    _: JClass,
    raw: JString,
) -> jobjectArray {
    let Ok(raw) = env.get_string(&raw) else {
        return std::ptr::null_mut();
    };
    match android_probe(&String::from(raw)) {
        Ok(probe) => {
            let mut values = vec![probe.digest.as_deref().unwrap_or_default()];
            for (key, value) in &probe.facts {
                values.extend([key.as_str(), value.as_str()]);
            }
            strings(&mut env, &values).unwrap_or_default()
        }
        Err(error) => {
            let _ = env.throw_new("java/lang/IllegalArgumentException", error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeCore_review(
    mut env: JNIEnv,
    _: JClass,
    changed: jboolean,
    check_ids: jboolean,
    known: jboolean,
    previous: JString,
    current: JString,
    old_model: JString,
    model: JString,
) -> jstring {
    let mut read = |s: &JString| env.get_string(s).map(String::from);
    let (Ok(old), Ok(new), Ok(before), Ok(after)) = (
        read(&previous),
        read(&current),
        read(&old_model),
        read(&model),
    ) else {
        return std::ptr::null_mut();
    };
    review_reason(
        changed != 0,
        check_ids != 0,
        known != 0,
        &old,
        &new,
        &before,
        &after,
    )
    .and_then(|s| env.new_string(s).ok())
    .map(JString::into_raw)
    .unwrap_or_default()
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeCore_panelCommand(
    env: JNIEnv,
    _: JClass,
) -> jstring {
    env.new_string(DETAILS.trim())
        .map(JString::into_raw)
        .unwrap_or_default()
}

// Empty group denotes the compact overview. Keep field order for the Android UI.
pub fn details(output: &str) -> Vec<(&str, &str, &str)> {
    let mut rows = Vec::new();
    let mut section = "";
    let mut net_id = None;
    let mut mac = None;
    let mut profiles = Vec::new();
    let mut debug = None;
    for line in output.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('@') {
            section = name;
            continue;
        }
        let (name, fields) = match section {
            "wifi" => {
                if let Some(parts) = line.strip_prefix("WifiInfo: ") {
                    for (key, value) in parts.split(", ").filter_map(|s| s.split_once(": ")) {
                        if key == "Net ID" {
                            net_id = Some(value)
                        }
                        if key == "MAC" {
                            mac = Some(value)
                        }
                        rows.push(("Wi-Fi 链路", key, value));
                    }
                }
                continue;
            }
            "profiles" => {
                let mut fields = line.split_whitespace();
                if let (Some(id), Some(k), Some(v), None) =
                    (fields.next(), fields.next(), fields.next(), fields.next())
                {
                    profiles.push((id, k, v));
                }
                continue;
            }
            "props" => (
                "Android 系统属性",
                line.strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .and_then(|s| s.split_once("]: [")),
            ),
            "global" => ("Settings · global", line.split_once('=')),
            "system" => ("Settings · system", line.split_once('=')),
            "secure" => ("Settings · secure", line.split_once('=')),
            "battery" => ("电池原始读数", line.split_once(':')),
            "memory" => ("内存原始读数", line.split_once(':')),
            "features" => (
                "系统功能",
                line.strip_prefix("feature:")
                    .map(|s| s.split_once('=').unwrap_or((s, "支持"))),
            ),
            "systemInfo" => ("内核与安全", line.split_once('=')),
            _ => continue,
        };

        let Some((key, value)) = fields else { continue };
        if key.trim().is_empty() {
            continue;
        }
        let value = if matches!(section, "battery" | "memory") {
            if value.trim().is_empty() {
                continue;
            }
            value.trim()
        } else {
            value
        };
        rows.push((name, key, value));
        if section == "props" && !value.trim().is_empty() {
            let label = match key {
                "ro.product.device" => "产品代号",
                "ro.build.display.id" => "构建编号",
                "ro.build.type" => "构建类型",
                "ro.build.fingerprint" => "构建指纹",
                "ro.boot.verifiedbootstate" => "启动验证状态",
                "ro.crypto.state" => "加密状态",
                "ro.debuggable" => {
                    debug = Some(value);
                    "系统调试标志"
                }
                _ => continue,
            };
            rows.push(("", label, value));
        }
    }
    let profile = |k: &str| {
        profiles
            .iter()
            .rev()
            .find(|(id, key, _)| Some(*id) == net_id && *key == k)
            .map(|p| p.2)
    };
    let randomized = profile("mRandomizedMacAddress:")
        .zip(mac)
        .is_some_and(|(random, active)| {
            random.eq_ignore_ascii_case(active)
                && random.len() == 17
                && !matches!(random, "02:00:00:00:00:00" | "00:00:00:00:00:00")
                && random.bytes().enumerate().all(|(i, c)| {
                    if i % 3 == 2 {
                        c == b':'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                })
        });
    let mode = match profile("macRandomizationSetting:") {
        Some("0") => "已关闭（设备 MAC）",
        Some("1") => "已开启（持久随机）",
        Some("2") => "已开启（非持久随机）",
        Some("3") if randomized => "已开启（自动，当前使用随机 MAC）",
        Some("3") => "自动（实际状态未知）",
        _ if randomized => "已开启（当前使用随机 MAC）",
        _ => "未知（当前网络未提供策略）",
    };
    rows.push(("", "是否开启 MAC 随机化", mode));
    rows.push((
        "",
        "是否允许降级更新应用",
        match debug {
            Some("1") => "ADB 显式请求时允许（可调试系统，仍需满足签名等条件）",
            Some("0") => "普通 ADB 安装仅允许显式请求降级已安装的可调试应用",
            _ => "未知（无法读取系统调试状态）",
        },
    ));
    rows
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeCore_panelDetails(
    mut env: JNIEnv,
    _: JClass,
    raw: JString,
) -> jobjectArray {
    let Ok(raw) = env.get_string(&raw) else {
        return std::ptr::null_mut();
    };
    let output = String::from(raw);
    let fields: Vec<_> = details(&output)
        .into_iter()
        .flat_map(|(group, key, value)| [group, key, value])
        .collect();
    strings(&mut env, &fields).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_hides_identifiers_and_matches_existing_digest() {
        let p = Probe::parse(
            "型号=Unit\nAndroid=11\nAndroid 用户=0\nserial=abc123\nandroidId=null\nMAC=a\nMAC=b",
        )
        .unwrap();
        assert_eq!(
            p.digest.unwrap(),
            format!("{:x}", Sha256::digest("serial=abc123"))
        );
        assert!(!p.facts.contains_key("serial"));
        assert!(!p.facts.contains_key("androidId"));
        assert_eq!(p.facts["MAC"], "a · b");
        assert!(Probe::parse("型号=abc").is_err());
    }

    #[test]
    fn wifi_policy_is_scoped_to_current_network() {
        let input="@wifi\nWifiInfo: Net ID: 2, MAC: 02:00:00:00:00:00\n@profiles\n1 macRandomizationSetting: 1\n2 macRandomizationSetting: 3\n2 mRandomizedMacAddress: 02:00:00:00:00:00\n@global\nkey=value=more";
        let rows = details(input);
        assert!(rows.contains(&("", "是否开启 MAC 随机化", "自动（实际状态未知）")));
        assert!(rows.contains(&("Settings · global", "key", "value=more")));
    }

    #[test]
    fn matching_identity_is_required_for_returning_devices() {
        let p = android_probe(
            "user=0\nmodel=Unit\nrelease=11\nserial=abc123\nandroidId=null\nprivate=hidden",
        )
        .unwrap();
        assert!(!p.facts.contains_key("private"));
        assert_eq!(
            p.digest.unwrap(),
            format!("{:x}", Sha256::digest("serial=abc123"))
        );
        assert!(android_probe("user=-1\nmodel=X\nrelease=14").is_err());
        assert!(review_reason(false, true, true, "abc", "abc", "Unit", "Unit").is_none());
        assert!(review_reason(false, true, true, "abc", "def", "Unit", "Unit").is_some());
        assert!(review_reason(true, false, true, "", "", "Unit", "Unit").is_some());
        assert!(review_reason(false, false, true, "", "", "Unit", "Other").is_some());
    }
}
