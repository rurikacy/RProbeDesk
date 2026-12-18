//! Windows workspace. Keep Java-compatible properties so existing profiles and
//! Android exports can be opened without a conversion step.
mod dav;
mod properties;
mod sync;
#[cfg(test)]
mod tests;
mod windows;

pub use windows::legacy_peer;

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use uuid::Uuid;

type Props = BTreeMap<String, String>;
type Result<T> = std::result::Result<T, String>;
const PROFILE: &str = "RPROBEDESK_PROFILE";
const GROUPS: &[&str] = &["none", "site", "wifi"];

pub fn profile_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os(PROFILE) {
        return Ok(dir.into());
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("无法定位用户配置目录")?;
    Ok(PathBuf::from(base).join("RProbeDesk"))
}

fn get<'a>(p: &'a Props, key: &str) -> &'a str {
    p.get(key).map_or("", String::as_str)
}

fn text<'a>(data: &'a Value, key: &str) -> &'a str {
    data[key].as_str().unwrap_or_default()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && !id.contains('.') && !id.chars().any(char::is_control)
}

fn address(ip: &str, port: &str) -> String {
    if ip.contains(':') {
        format!("[{ip}]:{port}")
    } else {
        format!("{ip}:{port}")
    }
}

fn normalize_ip(input: &str) -> Result<String> {
    let input = input.trim();
    let ip = input
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(input);
    if ip.contains(':') {
        let (host, zone) = ip
            .split_once('%')
            .map_or((ip, ""), |(h, _)| (h, &ip[h.len()..]));
        if zone == "%"
            || !zone
                .chars()
                .skip(1)
                .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
        {
            return Err("请输入有效的 IPv6 地址".into());
        }
        let addr: std::net::Ipv6Addr = host.parse().map_err(|_| "请输入有效的 IPv6 地址")?;
        if let Some(ipv4) = addr.to_ipv4_mapped() {
            return Ok(ipv4.to_string());
        }
        // Android's Inet6Address.hostAddress emits all eight groups.
        let segments = addr.segments().map(|n| format!("{n:x}")).join(":");
        return Ok(segments + zone);
    }
    let octets: Vec<_> = ip.split('.').collect();
    if octets.len() != 4
        || !octets.iter().all(|s| {
            s.len() <= 3 && s.bytes().all(|c| c.is_ascii_digit()) && s.parse::<u8>().is_ok()
        })
    {
        return Err("请输入有效的 IPv4 或 IPv6 地址".into());
    }
    Ok(octets
        .iter()
        .map(|s| s.parse::<u8>().unwrap().to_string())
        .collect::<Vec<_>>()
        .join("."))
}

fn normalize_port(input: &str) -> Result<String> {
    let s = input.trim();
    if s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(port @ 1..) = s.parse::<u16>() {
            return Ok(port.to_string());
        }
    }
    Err("端口应在 1–65535 之间".into())
}

fn ids(p: &Props, kind: &str) -> Vec<String> {
    let prefix = format!("{kind}.");
    let mut ids: Vec<_> = p
        .keys()
        .filter_map(|k| {
            k.strip_prefix(&prefix)?
                .strip_suffix(".name")
                .map(String::from)
        })
        .collect();
    ids.sort_by_cached_key(|id| {
        let key = format!("{kind}.{id}");
        let rank = get(p, &format!("{key}.order"))
            .parse::<i32>()
            .unwrap_or(i32::MAX);
        let last = get(p, &format!("{key}.last")).parse::<i64>().unwrap_or(0);
        let name = get(p, &format!("{key}.name"));
        let label = if kind == "device" && name.trim().is_empty() {
            address(get(p, &format!("{key}.ip")), get(p, &format!("{key}.port")))
        } else {
            name.to_owned()
        };
        (rank, std::cmp::Reverse(last), label)
    });
    ids
}

fn read(dir: &Path) -> Result<Props> {
    let props = match fs::read(dir.join("desk.properties")) {
        Ok(bytes) => properties::parse(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Props::from([("version".into(), "1".into())]))
        }
        Err(e) => return Err(e.to_string()),
    };
    if get(&props, "version") != "1" {
        return Err("本地配置版本不兼容，请保留原文件".into());
    }
    for id in ids(&props, "device") {
        if !valid_id(&id)
            || get(&props, &format!("device.{id}.ip")).trim().is_empty()
            || normalize_port(get(&props, &format!("device.{id}.port"))).is_err()
        {
            return Err("本地设备配置损坏，请保留原文件".into());
        }
    }
    for id in ids(&props, "command") {
        if !valid_id(&id) || !props.contains_key(&format!("command.{id}.text")) {
            return Err("本地收藏配置损坏，请保留原文件".into());
        }
    }
    Ok(props)
}

fn view(p: &Props) -> Value {
    let devices = ids(p, "device").into_iter().map(|id| {
        let field = |key: &str| get(p, &format!("device.{id}.{key}"));
        let addr = address(field("ip"), field("port"));
        let name = field("name");
        let label = if name.trim().is_empty() { &addr } else { name };
        json!({
            "id":id, "name":name, "ip":field("ip"), "port":field("port").trim().parse::<u16>().unwrap_or_default(),
            "wifi":field("wifi"), "site":field("site"), "last":field("last").parse::<u64>().unwrap_or(0),
            "model":field("model"), "digest":field("digest"), "verifiedEndpoint":field("verifiedEndpoint"),
            "address":addr, "label":label
        })
    }).collect::<Vec<_>>();
    let commands = ids(p, "command")
        .into_iter()
        .map(|id| {
            let field = |key: &str| get(p, &format!("command.{id}.{key}"));
            json!({"id":id,"name":field("name"),"text":field("text"),"tag":field("tag")})
        })
        .collect::<Vec<_>>();
    let panel_groups: BTreeMap<_, _> = p
        .iter()
        .filter_map(|(key, value)| {
            Some((
                key.strip_prefix("panel.expanded.")?,
                value.parse::<bool>().ok()?,
            ))
        })
        .collect();
    let tool = |name: &str| {
        p.get(&format!("tool.{name}"))
            .cloned()
            .unwrap_or_else(|| windows::legacy_tool(name))
    };
    json!({
        "devices":devices, "commands":commands, "selected":p.get("selected"),
        "language":if get(p,"language")=="en" {"en"} else {"zh"},
        "colorMode":p.get("colorMode").map_or("dark", String::as_str),
        "deviceGrouping":p.get("deviceGrouping").map_or("none", String::as_str),
        "groupCommandsByTag":get(p,"groupCommandsByTag")=="true",
        "panelGroups":panel_groups,
        "closeToTray":get(p,"closeToTray")!="false",
        "adb":tool("adb"), "scrcpy":tool("scrcpy"), "dav":dav::view(p)
    })
}

fn settings(p: &mut Props, data: &Value) -> Result<()> {
    for (key, choices) in [
        ("deviceGrouping", GROUPS),
        ("colorMode", &["dark", "light", "system"]),
        ("language", &["zh", "en"]),
    ] {
        if let Some(value) = data.get(key) {
            let s = value
                .as_str()
                .filter(|v| choices.contains(v))
                .ok_or("设置值无效")?;
            p.insert(key.into(), s.into());
        }
    }
    for key in ["closeToTray", "groupCommandsByTag"] {
        if let Some(value) = data.get(key) {
            p.insert(key.into(), value.as_bool().ok_or("设置值无效")?.to_string());
        }
    }
    for name in ["adb", "scrcpy"] {
        if let Some(value) = data[name].as_str() {
            let s = value.trim().trim_matches('"');
            let path = Path::new(s);
            if !s.is_empty()
                && !(path.is_absolute()
                    && path.is_file()
                    && path
                        .file_name()
                        .and_then(std::ffi::OsStr::to_str)
                        .is_some_and(|file| file.eq_ignore_ascii_case(&format!("{name}.exe"))))
            {
                return Err(format!("请选择 {name}.exe"));
            }
            p.insert(format!("tool.{name}"), s.to_owned());
        }
    }
    if let Some(group) = data["panelGroup"].as_str() {
        let expanded = data["expanded"].as_bool().ok_or("设置值无效")?;
        p.insert(format!("panel.expanded.{group}"), expanded.to_string());
    }
    if let Some(dav) = data.get("dav") {
        dav::save(p, dav)?;
    }
    Ok(())
}

fn append_unranked(p: &mut Props, kind: &str) {
    let ordered = ids(p, kind);
    if ordered
        .iter()
        .any(|id| p.contains_key(&format!("{kind}.{id}.order")))
    {
        for (pos, id) in ordered.iter().enumerate() {
            p.insert(format!("{kind}.{id}.order"), pos.to_string());
        }
    }
}

fn reorder(p: &mut Props, kind: &str, data: &Value) -> Result<()> {
    let current = ids(p, kind);
    let existing: HashSet<_> = current.iter().map(String::as_str).collect();
    let mut visible = HashSet::new();
    let order = data["ids"]
        .as_array()
        .ok_or("排序无效")?
        .iter()
        .filter_map(Value::as_str)
        .filter(|id| existing.contains(id) && visible.insert(*id))
        .collect::<Vec<_>>();
    let mut order = order.into_iter();
    // Only replace slots occupied by the filtered rows, keeping hidden rows in place.
    for (pos, id) in current.iter().enumerate() {
        let placed = if visible.contains(id.as_str()) {
            order.next().unwrap()
        } else {
            id
        };
        p.insert(format!("{kind}.{placed}.order"), pos.to_string());
    }
    Ok(())
}

fn save_device(p: &mut Props, data: &Value, id: &str, connected: bool) -> Result<()> {
    let mut selected = id.to_string();
    if !connected || data.get("ip").is_some() {
        let ip = normalize_ip(text(data, "ip"))?;
        let port = normalize_port(data["port"].as_str().unwrap_or(&data["port"].to_string()))?;
        if let Some(other) = ids(p, "device").into_iter().find(|other| {
            other != id
                && get(p, &format!("device.{other}.ip")) == ip
                && get(p, &format!("device.{other}.port")) == port
        }) {
            if !id.is_empty() {
                return Err("该端点已保存为其他设备".into());
            }
            p.insert("selected".into(), other);
            return Ok(());
        }
        if id.is_empty() {
            selected = Uuid::new_v4().to_string();
        }
        p.insert(format!("device.{selected}.ip"), ip);
        p.insert(format!("device.{selected}.port"), port);
    }
    if connected {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        p.insert(format!("device.{id}.last"), now.to_string());
        for key in ["digest", "model", "verifiedEndpoint"] {
            if let Some(value) = data[key].as_str() {
                p.insert(format!("device.{id}.{key}"), value.into());
            }
        }
    } else {
        for key in ["name", "wifi", "site"] {
            p.insert(
                format!("device.{selected}.{key}"),
                text(data, key).trim().into(),
            );
        }
        append_unranked(p, "device");
    }
    if !connected || data["select"] != false {
        p.insert("selected".into(), selected);
    }
    Ok(())
}

fn edit(p: &mut Props, op: &str, data: &Value) -> Result<()> {
    let id = text(data, "id");
    let kind = if op.ends_with("Command") || op == "reorderCommands" {
        "command"
    } else {
        "device"
    };
    match op {
        "settings" => return settings(p, data),
        "syncApply" => return sync::apply(p, text(data, "token")),
        "reorderDevices" | "reorderCommands" => return reorder(p, kind, data),
        "saveDevice" | "saveCommand" if id.is_empty() => (),
        _ if !valid_id(id) || !p.contains_key(&format!("{kind}.{id}.name")) => {
            return Err("记录不存在".into())
        }
        _ => (),
    }
    match op {
        "select" => {
            p.insert("selected".into(), id.into());
        }
        "saveDevice" | "markConnected" => save_device(p, data, id, op == "markConnected")?,
        "saveCommand" => {
            let name = text(data, "name").trim();
            let command = text(data, "text");
            if name.is_empty() || command.trim().is_empty() {
                return Err("请输入名称和命令".into());
            }
            let id = if id.is_empty() {
                Uuid::new_v4().to_string()
            } else {
                id.into()
            };
            p.insert(format!("command.{id}.name"), name.into());
            p.insert(format!("command.{id}.text"), command.into());
            let tag = text(data, "tag").trim();
            if tag.is_empty() {
                p.remove(&format!("command.{id}.tag"));
            } else {
                p.insert(format!("command.{id}.tag"), tag.into());
            }
            append_unranked(p, "command");
        }
        "removeDevice" | "removeCommand" => {
            let prefix = format!("{kind}.{id}.");
            p.retain(|k, _| !k.starts_with(&prefix));
            if kind == "device" && get(p, "selected") == id {
                p.remove("selected");
            }
        }
        _ => return Err("未知配置操作".into()),
    }
    Ok(())
}

pub fn load() -> Result<Value> {
    Ok(view(&read(&profile_dir()?)?))
}

fn update(dir: &Path, op: &str, data: &Value) -> Result<Value> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("desk.lock"))
        .map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let mut p = read(dir)?;
    edit(&mut p, op, data)?;
    properties::write_atomic(&dir.join("desk.properties"), &properties::encode(&p))
        .map_err(|e| e.to_string())?;
    Ok(view(&p))
}

pub fn handle(op: &str, data: &Value) -> Result<Value> {
    match op {
        "load" => load(),
        "syncImport" | "syncExport" | "davTest" | "davUpload" | "davDownload" => {
            sync::run(op, data, &read(&profile_dir()?)?)
        }
        _ => update(&profile_dir()?, op, data),
    }
}
