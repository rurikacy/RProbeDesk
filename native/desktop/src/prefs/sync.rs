use super::{
    append_unranked, dav, get, ids, json, normalize_ip, normalize_port, properties, valid_id,
    Props, Result, Value, GROUPS,
};
use rfd::FileDialog;
use std::{collections::HashSet, fs::File, io::Read, sync::Mutex};
use uuid::Uuid;

const LIMIT: usize = 4 * 1024 * 1024;
const TOO_LARGE: &str = "同步配置超过 4 MiB";
const INVALID: &str = "同步文件格式无效";

struct Preview {
    token: String,
    expected: Props,
    remote: Props,
}

static PREVIEW: Mutex<Option<Preview>> = Mutex::new(None);

fn field(key: &str) -> Option<(&str, &str, &str)> {
    let (kind, rest) = key.split_once('.')?;
    let (id, name) = rest.split_once('.')?;
    if !valid_id(id) || !matches!(kind, "device" | "command") {
        return None;
    }
    Some((kind, id, name))
}

fn portable_field(kind: &str, name: &str) -> bool {
    matches!(
        (kind, name),
        ("device", "name" | "ip" | "port" | "wifi" | "site") | ("command", "name" | "text" | "tag")
    )
}

fn portable(p: &Props) -> Props {
    let mut out = Props::new();
    out.insert("format".into(), "RProbeDesk/3".into());
    out.insert(
        "deviceGrouping".into(),
        p.get("deviceGrouping")
            .map_or("none", String::as_str)
            .into(),
    );
    for (key, value) in p {
        if field(key).is_some_and(|(kind, _, name)| portable_field(kind, name)) {
            out.insert(key.clone(), value.clone());
        }
    }
    for kind in ["device", "command"] {
        for (pos, id) in ids(p, kind).iter().enumerate() {
            out.insert(format!("{kind}.{id}.order"), pos.to_string());
        }
    }
    out
}

pub(super) fn export(p: &Props) -> Result<Vec<u8>> {
    let bytes = properties::encode(&portable(p));
    if bytes.len() > LIMIT {
        return Err(TOO_LARGE.into());
    }
    Ok(bytes)
}

fn validate(remote: &mut Props) -> Result<(usize, usize)> {
    let version = match get(remote, "format") {
        "RProbeDesk/1" => 1,
        "RProbeDesk/2" => 2,
        "RProbeDesk/3" => 3,
        _ => return Err(INVALID.into()),
    };
    if version >= 2 && !GROUPS.contains(&get(remote, "deviceGrouping")) {
        return Err("同步文件中的分组方式无效".into());
    }
    let has_ranks = |kind: &str| {
        if kind == "device" {
            version >= 2
        } else {
            version == 3
        }
    };
    for key in remote.keys() {
        if key == "format" || (version >= 2 && key == "deviceGrouping") {
            continue;
        }
        let (kind, id, name) = field(key).ok_or(INVALID)?;
        if !(portable_field(kind, name) || (name == "order" && has_ranks(kind)))
            || !remote.contains_key(&format!("{kind}.{id}.name"))
        {
            return Err(INVALID.into());
        }
    }
    let mut endpoints = HashSet::new();
    let mut commands = 0;
    for kind in ["device", "command"] {
        let records = ids(remote, kind);
        let mut ranks = HashSet::new();
        for id in &records {
            let key = format!("{kind}.{id}");
            if has_ranks(kind) {
                let rank = get(remote, &format!("{key}.order"))
                    .parse::<usize>()
                    .map_err(|_| INVALID)?;
                if rank >= records.len() || !ranks.insert(rank) {
                    return Err("同步文件中的顺序无效".into());
                }
            }
            if kind == "device" {
                let ip = normalize_ip(get(remote, &format!("{key}.ip")))?;
                let port = normalize_port(get(remote, &format!("{key}.port")))?;
                remote.insert(format!("{key}.ip"), ip.clone());
                remote.insert(format!("{key}.port"), port.clone());
                if !endpoints.insert((ip, port)) {
                    return Err("同步文件包含重复端点".into());
                }
            } else {
                if ["name", "text"]
                    .iter()
                    .any(|name| get(remote, &format!("{key}.{name}")).trim().is_empty())
                {
                    return Err("同步文件包含无效收藏".into());
                }
                commands += 1;
            }
        }
    }
    Ok((endpoints.len(), commands))
}

pub(super) fn preview(input: impl Read, p: &Props) -> Result<Value> {
    let mut bytes = Vec::new();
    input
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取同步配置")?;
    if bytes.len() > LIMIT {
        return Err(TOO_LARGE.into());
    }
    let mut remote = properties::parse(&bytes)?;
    let (devices, commands) = validate(&mut remote)?;
    let token = Uuid::new_v4().to_string();
    let result = json!({"token":token,"devices":devices,"commands":commands});
    *PREVIEW.lock().map_err(|_| "无法预览同步配置")? = Some(Preview {
        token,
        expected: portable(p),
        remote,
    });
    Ok(result)
}

pub(super) fn apply(p: &mut Props, token: &str) -> Result<()> {
    let mut pending = PREVIEW.lock().map_err(|_| "无法读取同步配置")?;
    if pending.as_ref().is_none_or(|s| s.token != token) {
        return Err("同步预览已失效，请重新同步".into());
    }
    let Preview {
        expected,
        mut remote,
        ..
    } = pending.take().unwrap();
    if portable(p) != expected {
        return Err("本地资料已变化，请重新同步".into());
    }
    // Only carry host-specific trust across an import when the endpoint is unchanged.
    let unchanged: HashSet<_> = ids(p, "device")
        .into_iter()
        .filter(|id| {
            ["ip", "port"].iter().all(|name| {
                let key = format!("device.{id}.{name}");
                p.get(&key) == remote.get(&key)
            })
        })
        .collect();
    p.retain(|key, _| {
        let Some((kind, id, name)) = field(key) else {
            return true;
        };
        if name == "order" {
            return remote.contains_key(&format!("{kind}.{id}.name"));
        }
        !portable_field(kind, name) && (kind != "device" || unchanged.contains(id))
    });
    remote.remove("format");
    p.extend(remote);
    if !p.contains_key(&format!("device.{}.name", get(p, "selected"))) {
        p.remove("selected");
    }
    append_unranked(p, "device");
    append_unranked(p, "command");
    Ok(())
}

pub(super) fn run(op: &str, data: &Value, p: &Props) -> Result<Value> {
    match op {
        "syncImport" => {
            let Some(path) = FileDialog::new()
                .add_filter("RProbeDesk", &["properties"])
                .pick_file()
            else {
                return Ok(Value::Null);
            };
            preview(File::open(path).map_err(|e| e.to_string())?, p)
        }
        "syncExport" => {
            let Some(path) = FileDialog::new()
                .add_filter("RProbeDesk", &["properties"])
                .set_file_name("workspace.properties")
                .save_file()
            else {
                return Ok(Value::Null);
            };
            if path.canonicalize().ok().is_some_and(|file| {
                Some(file)
                    == super::profile_dir()
                        .ok()
                        .and_then(|dir| dir.join("desk.properties").canonicalize().ok())
            }) {
                return Err("请选择本地配置文件以外的导出位置".into());
            }
            properties::write_atomic(&path, &export(p)?).map_err(|e| e.to_string())?;
            Ok(Value::Bool(true))
        }
        _ => dav::run(op, data, p),
    }
}
