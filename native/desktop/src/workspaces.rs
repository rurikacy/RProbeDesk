//! Device operations for the Applications and Files workspaces.
mod apk;
mod files;
mod progress;

use crate::device::{session, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::collections::HashSet;
use uuid::Uuid;

type Result<T> = std::result::Result<T, String>;

pub fn handle(op: &str, data: &Value) -> Result<Value> {
    if matches!(op, "files.progress" | "files.cancel") {
        return progress::poll(data, op == "files.cancel");
    }
    let device = session(data)?;
    match op {
        "apps.list" => list(&device),
        "apps.catalog" => catalog(&device, data),
        "apps.action" => action(&device, data),
        "apps.install" => progress::run(data, || apk::install(&device, data)),
        "files.upload" | "files.download" => {
            progress::run(data, || files::handle(&device, op, data))
        }
        _ => files::handle(&device, op, data),
    }
}

fn text<'a>(data: &'a Value, field: &str) -> Result<&'a str> {
    data[field]
        .as_str()
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .ok_or_else(|| format!("无效参数 · {field}"))
}

fn confirm(title: &str, detail: &str) -> bool {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
    MessageDialog::new()
        .set_title(title)
        .set_description(detail)
        .set_buttons(MessageButtons::OkCancel)
        .set_level(MessageLevel::Warning)
        .show()
        == MessageDialogResult::Ok
}

fn arg(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn io_error(e: std::io::Error) -> String {
    e.to_string()
}

fn current_user(device: &Session) -> Result<u32> {
    device
        .shell("am get-current-user")?
        .trim()
        .parse()
        .map_err(|_| "无法读取 Android 用户".into())
}

fn user_for(device: &Session, data: &Value) -> Result<u32> {
    let user = current_user(device)?;
    if !data["user"].is_null() && data["user"] != user {
        return Err("Android 用户已切换，请刷新列表".into());
    }
    Ok(user)
}

fn valid_package(name: &str) -> bool {
    name.len() <= 255
        && name.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

fn packages(raw: &str) -> impl Iterator<Item = (&str, &str)> {
    raw.lines().filter_map(|line| {
        let mut fields = line.strip_prefix("package:")?.split_whitespace();
        let name = fields.next()?;
        let version = fields
            .find_map(|field| field.strip_prefix("versionCode:"))
            .unwrap_or("—");
        valid_package(name).then_some((name, version))
    })
}

fn list(device: &Session) -> Result<Value> {
    let user = current_user(device)?;
    let query = |filter: &str| device.shell(&format!("pm list packages {filter} --user {user}"));
    let all = query("--show-versioncode")?;
    let disabled = query("-d")?;
    let systems = query("-s")?;
    let frozen: HashSet<_> = packages(&disabled).map(|p| p.0).collect();
    let system: HashSet<_> = packages(&systems).map(|p| p.0).collect();
    let launchers = device.shell(&format!("cmd package query-activities --components --user {user} -a android.intent.action.MAIN -c android.intent.category.LAUNCHER")).ok();
    let launchable = launchers.as_ref().map(|s| {
        s.lines()
            .filter_map(|line| line.trim().split_once('/').map(|p| p.0))
            .collect::<HashSet<_>>()
    });
    let mut apps: Vec<_> = packages(&all)
        .map(|(name, version)| {
            json!({
                "name":name, "version":version,
                "system":system.contains(name), "frozen":frozen.contains(name),
                "launchable":launchable.as_ref().map(|set| set.contains(name))
            })
        })
        .collect();
    apps.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(json!({"user":user, "apps":apps}))
}

fn catalog(device: &Session, data: &Value) -> Result<Value> {
    let user = user_for(device, data)?;
    // The helper accepts package names after the user ID. Keep each request
    // below the shell script and response limits, even for unusually large icons.
    let mut args = String::new();
    if let Some(names) = data["packages"].as_array() {
        if names.is_empty() || names.len() > 120 {
            return Err("应用图标请求数量无效".into());
        }
        for name in names {
            let name = name
                .as_str()
                .filter(|s| valid_package(s))
                .ok_or("应用包名无效")?;
            args.push(' ');
            args.push_str(name);
        }
    }
    let jar = std::env::current_exe()
        .map_err(io_error)?
        .with_file_name("rprobe-catalog.jar");
    let path = format!("/data/local/tmp/rpd-catalog-{}.jar", Uuid::new_v4());
    let response = device.push(&jar, &path, &mut |_| Ok(())).and_then(|_| device.shell(&format!(
        "chmod 444 {path} && CLASSPATH={path} app_process /system/bin dev.rprobedesk.catalog.AppCatalog {user}{args}"
    )));
    let _ = device.shell(&format!("rm -f {path}"));
    Ok(parse_catalog(&response?))
}

fn parse_catalog(response: &str) -> Value {
    let mut catalog = json!({});
    for line in response.lines() {
        let mut fields = line.splitn(3, '\t');
        let (Some(pkg), Some(label), Some(icon)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if !valid_package(pkg) {
            continue;
        }
        let label = (label.len() <= 16_384)
            .then(|| STANDARD.decode(label).ok())
            .flatten()
            .and_then(|v| String::from_utf8(v).ok())
            .unwrap_or_default();
        // The bundled catalog only emits 48 x 48 PNG icons.
        let valid = icon.len() <= 65_536
            && STANDARD.decode(icon).is_ok_and(|v| {
                v.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x30\0\0\0\x30")
                    && v.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
            });
        catalog[pkg] = json!({"label": label, "icon": if valid {icon} else {""}});
    }
    catalog
}

fn run_change(device: &Session, command: &str) -> Result<()> {
    let result = device
        .shell(command)
        .map_err(|e| format!("请核实目标状态 · {e}"))?;
    let lower = result.to_ascii_lowercase();
    if lower.contains("failure") || lower.contains("error:") {
        return Err(result.chars().take(1000).collect());
    }
    Ok(())
}

fn action(device: &Session, data: &Value) -> Result<Value> {
    let pkg = text(data, "name")?;
    let action = text(data, "action")?;
    if !valid_package(pkg) || !data["user"].is_u64() {
        return Err("请选择应用".into());
    }
    let user = user_for(device, data)?;
    let cmd = match action {
        "launch" => {
            let target = device.shell(&format!("cmd package resolve-activity --brief --user {user} -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -p {pkg}"))?;
            let prefix = format!("{pkg}/");
            let activity = target
                .lines()
                .map(str::trim)
                .rfind(|s| s.starts_with(&prefix))
                .ok_or("应用没有可启动的入口")?;
            format!("am start --user {user} -n {}", arg(activity))
        }
        "stop" => format!("am force-stop --user {user} {pkg}"),
        "freeze" => format!("pm disable-user --user {user} {pkg}"),
        "enable" => format!("pm enable --user {user} {pkg}"),
        "uninstall" => format!("pm uninstall --user {user} {pkg}"),
        _ => return Err("未知操作".into()),
    };
    run_change(device, &cmd)?;
    let refreshed = list(device)?;
    let app = refreshed["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == pkg);
    let verified = match action {
        "freeze" => app.is_some_and(|v| v["frozen"] == true),
        "enable" => app.is_some_and(|v| v["frozen"] == false),
        "uninstall" => app.is_none(),
        _ => true,
    };
    if !verified || refreshed["user"] != user {
        return Err("未能核实结果，请刷新应用列表".into());
    }
    Ok(refreshed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_bound_to_their_package_and_independent_of_labels() {
        let png = include_bytes!("../../../app/src/androidMain/res/mipmap-mdpi/ic_rprobedesk.png");
        let icon = STANDARD.encode(png);
        let label = STANDARD.encode("设置");
        let mut oversized = *png;
        oversized[19] = 96;
        let wrong_size = STANDARD.encode(oversized);
        let truncated = STANDARD.encode(&png[..100]);
        let output = format!(
            "not a package\t{label}\t{icon}\ncom.demo.app\t{label}\t{icon}\r\n\
             bad.label\t!\t{icon}\nbad.size\t{label}\t{wrong_size}\n\
             bad.image\t{label}\t{truncated}\nno.icon\t{label}\t\n"
        );
        let rows = parse_catalog(&output);
        assert_eq!(rows["com.demo.app"], json!({"label":"设置","icon":icon}));
        assert_eq!(rows["bad.label"]["icon"], icon);
        for pkg in ["bad.size", "bad.image", "no.icon"] {
            assert_eq!(rows[pkg], json!({"label":"设置","icon":""}));
        }
        assert!(rows.get("not a package").is_none());
    }

    #[test]
    fn package_names_and_versions() {
        let raw = "package:android versionCode:35\r\npackage:com.example_1.app versionCode:22\nnoise\npackage:x;sh";
        assert_eq!(
            packages(raw).collect::<Vec<_>>(),
            [("android", "35"), ("com.example_1.app", "22")]
        );
        for invalid in [
            "", "-d", "abc.", ".app", "a..b", "a'bc", "a;touch", "a\nb", "a.$(id)",
        ] {
            assert!(!valid_package(invalid));
        }
        assert_eq!(arg("a'b;$(id)"), "'a'\\''b;$(id)'");
    }
}
