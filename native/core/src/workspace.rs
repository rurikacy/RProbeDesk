//! Pure workspace operations and their narrow JNI adapters. ADB transport, file
//! pickers and coroutine cancellation stay with the Android host.
mod manifest;
use base64::{engine::general_purpose::STANDARD, Engine};
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::sys::{jboolean, jobject, jobjectArray, jstring};
use jni::JNIEnv;
use std::collections::HashSet;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

#[derive(Debug)]
struct App<'a> {
    name: &'a str,
    version: &'a str,
    system: bool,
    frozen: bool,
    launchable: Option<bool>,
}

fn packages(raw: &str) -> impl Iterator<Item = (&str, &str)> {
    raw.lines().filter_map(|line| {
        let row = line.strip_prefix("package:")?.trim();
        let name = row.split_whitespace().next()?;
        let version = row
            .split_once("versionCode:")
            .map_or("未知", |(_, v)| v.trim());
        valid_package(name).then_some((name, version))
    })
}

fn apps<'a>(all: &'a str, frozen: &str, system: &str, launcher: Option<&str>) -> Vec<App<'a>> {
    let frozen: HashSet<_> = packages(frozen).map(|p| p.0).collect();
    let system: HashSet<_> = packages(system).map(|p| p.0).collect();
    let launchable = launcher.map(|s| {
        s.lines()
            .filter_map(|line| line.trim().split_once('/').map(|p| p.0))
            .collect::<HashSet<_>>()
    });
    let mut list: Vec<_> = packages(all)
        .map(|(name, version)| App {
            name,
            version,
            system: system.contains(name),
            frozen: frozen.contains(name),
            launchable: launchable.as_ref().map(|set| set.contains(name)),
        })
        .collect();
    list.sort_by_key(|item| item.name);
    list
}

fn is_icon(png: &[u8]) -> bool {
    // AppCatalog renders all drawables, including adaptive icons, as 48 × 48 PNGs.
    png.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x30\0\0\0\x30")
        && png.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
}

fn catalog(line: &str) -> Option<(&str, String, Option<Vec<u8>>)> {
    let mut parts = line.splitn(3, '\t');
    let (pkg, label, icon) = (parts.next()?, parts.next()?, parts.next()?);
    if !valid_package(pkg) {
        return None;
    }
    let label = if label.len() <= 16_384 {
        STANDARD
            .decode(label)
            .ok()
            .and_then(|s| String::from_utf8(s).ok())
            .unwrap_or_default()
    } else {
        String::new()
    };
    let icon = if icon.len() <= 65_536 {
        STANDARD.decode(icon).ok().filter(|bytes| is_icon(bytes))
    } else {
        None
    };
    Some((pkg, label, icon))
}

fn quote(s: &str) -> Result<String> {
    if s.contains('\0') {
        return Err("无效的 Shell 参数".into());
    }
    Ok(format!("'{}'", s.replace('\'', "'\\''")))
}

fn action(user: i32, name: &str, operation: &str, activities: Option<&str>) -> Result<String> {
    if user < 0 || !valid_package(name) {
        return Err("无效的用户或应用包名".into());
    }
    let pkg = quote(name)?;
    Ok(match operation {
        "启动" => {
            let prefix = format!("{name}/");
            let activity = activities
                .unwrap_or_default()
                .lines()
                .map(str::trim)
                .rfind(|s| s.starts_with(&prefix) && s.len() > prefix.len())
                .ok_or("应用没有可启动的入口")?;
            format!("am start --user {user} -n {}", quote(activity)?)
        }
        "停止" => format!("am force-stop --user {user} {pkg}"),
        "冻结" => format!("pm disable-user --user {user} {pkg}"),
        "解冻" => format!("pm enable --user {user} {pkg}"),
        "卸载" => format!("pm uninstall --user {user} {pkg}"),
        _ => return Err("未知操作".into()),
    })
}

struct File<'a> {
    name: &'a str,
    directory: bool,
    link: bool,
    regular: bool,
    size: i64,
    modified: i64,
}

fn mode_bits(mode: &str) -> Option<u16> {
    u16::from_str_radix(mode, 16).ok().map(|v| v & 0xf000)
}

fn valid_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['\0', '/'])
}

fn files(raw: &str) -> Result<Vec<File<'_>>> {
    // NUL separates entries. CR, LF, quotes and tabs are all valid filename bytes.
    const INVALID: &str = "设备返回的目录格式无效";
    let mut rows = Vec::new();
    for entry in raw.split('\0').filter(|s| !s.is_empty()) {
        let (metadata, name) = entry.split_once('\n').ok_or(INVALID)?;
        if matches!(name, "." | "..") {
            continue;
        }
        let mut fields = metadata.split_whitespace();
        let mode = fields.next().ok_or(INVALID)?;
        let size = fields.next().ok_or(INVALID)?.parse().map_err(|_| INVALID)?;
        let modified = fields
            .next()
            .ok_or(INVALID)?
            .split('.')
            .next()
            .ok_or(INVALID)?
            .parse()
            .map_err(|_| INVALID)?;
        if fields.next().is_some() || !valid_name(name) {
            return Err(INVALID.into());
        }
        let kind = match mode {
            "ld" => 0xa000,
            _ if mode.len() < 10 => mode_bits(mode).ok_or(INVALID)?,
            _ => match mode.as_bytes()[0] {
                b'd' => 0x4000,
                b'l' => 0xa000,
                b'-' => 0x8000,
                _ => 0,
            },
        };
        rows.push(File {
            name,
            directory: kind == 0x4000 || mode == "ld",
            link: kind == 0xa000,
            regular: kind == 0x8000,
            size,
            modified,
        });
    }
    rows.sort_by(|a, b| {
        b.directory
            .cmp(&a.directory)
            .then_with(|| a.name.encode_utf16().cmp(b.name.encode_utf16()))
    });
    Ok(rows)
}

fn publish(
    source: &str,
    destination: &str,
    existing: &str,
    source_stamp: Option<&str>,
) -> Result<String> {
    if !source.starts_with('/') || !destination.starts_with('/') || source == destination {
        return Err("无效文件路径".into());
    }
    let from = quote(source)?;
    let to = quote(destination)?;
    let parent = destination.rsplit_once('/').unwrap().0;
    let folder = quote(if parent.is_empty() { "/" } else { parent })?;
    let stat = "stat -c '%f:%d:%i:%s:%y' --";
    let mut command = format!(
        r#"[ -d {folder} ] || {{ echo '目标目录不存在'; exit 1; }}
[ -f {from} ] && [ ! -L {from} ] || {{ echo '源文件类型已变化'; exit 1; }}
[ "$(stat -c %d -- {from})" = "$(stat -L -c %d -- {folder})" ] || {{ echo '仅支持同一卷内移动'; exit 1; }}
"#
    );
    if let Some(stamp) = source_stamp {
        command.push_str(&format!(
            r#"[ "$({stat} {from})" = {} ] || {{ echo '源文件已变化'; exit 1; }}
"#,
            quote(stamp)?
        ));
    }
    if !existing.is_empty() {
        if mode_bits(existing.split(':').next().unwrap_or_default()) != Some(0x8000) {
            return Err("无法覆盖链接、目录或特殊文件".into());
        }
        command.push_str(&format!(
            r#"[ "$({stat} {to})" = {} ] || {{ echo '目标已变动，无法覆盖'; exit 1; }}
rename {from} {to}"#,
            quote(existing)?
        ));
    } else {
        // mksh noclobber reserves the name. Verify the open inode before either
        // rename or cleanup so a dangling link or a replacement is never removed.
        command.push_str(&format!(
            r#"dst={to}
hold=''
ours() {{ [ -n "$hold" ] && [ "$({stat} "$dst" 2>/dev/null)" = "$hold" ]; }}
trap 'if ours; then rm -- "$dst"; fi' EXIT
trap 'exit 1' HUP INT TERM
[ ! -e "$dst" ] && [ ! -L "$dst" ] || {{ echo '目标同名文件已存在'; exit 1; }}
set -C
exec 6> "$dst" || exit 1
fd=/proc/$BASHPID/fd/6
hold=$(stat -L -c '%f:%d:%i:%s:%y' -- "$fd") || exit 1
ours || {{ echo '目标已变动，无法提交'; exit 1; }}
rename {from} "$dst" || exit 1
trap - EXIT HUP INT TERM"#
        ));
    }
    Ok(command)
}

fn jni<T: Default>(env: &mut JNIEnv, f: impl FnOnce(&mut JNIEnv) -> Result<T>) -> T {
    match f(env) {
        Ok(value) => value,
        Err(e) => {
            if matches!(env.exception_check(), Ok(false)) {
                let _ = env.throw_new("java/lang/IllegalArgumentException", e.to_string());
            }
            T::default()
        }
    }
}

fn optional(env: &mut JNIEnv, text: &JString) -> Result<Option<String>> {
    Ok(if text.is_null() {
        None
    } else {
        Some(env.get_string(text)?.into())
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_apps(
    mut env: JNIEnv,
    _: JClass,
    all: JString,
    frozen: JString,
    system: JString,
    launcher: JString,
) -> jobjectArray {
    jni(&mut env, |env| {
        let all: String = env.get_string(&all)?.into();
        let frozen: String = env.get_string(&frozen)?.into();
        let system: String = env.get_string(&system)?.into();
        let launcher = optional(env, &launcher)?;
        let rows = apps(&all, &frozen, &system, launcher.as_deref());
        let class = env.find_class("dev/rprobedesk/TargetApp")?;
        let result = env.new_object_array(rows.len() as i32, &class, JObject::null())?;
        let empty = env.new_string("")?;
        for (i, row) in rows.iter().enumerate() {
            env.with_local_frame(8, |env| -> jni::errors::Result<()> {
                let name=env.new_string(row.name)?;
                let version=env.new_string(row.version)?;
                let launch=match row.launchable {
                    None=>JObject::null(),
                    Some(value)=>env.call_static_method("java/lang/Boolean","valueOf","(Z)Ljava/lang/Boolean;",&[(value as jboolean).into()])?.l()?
                };
                let app=env.new_object(&class,
                    "(Ljava/lang/String;Ljava/lang/String;ZZLjava/lang/Boolean;Ljava/lang/String;[B)V",
                    &[(&name).into(),(&version).into(),(row.system as jboolean).into(),(row.frozen as jboolean).into(),
                        (&launch).into(),(&empty).into(),(&JObject::null()).into()])?;
                env.set_object_array_element(&result,i as i32,app)
            })?;
        }
        Ok(result.into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_catalog(
    mut env: JNIEnv,
    _: JClass,
    line: JString,
) -> jobject {
    jni(&mut env, |env| {
        let line: String = env.get_string(&line)?.into();
        let Some((name, label, icon)) = catalog(&line) else {
            return Ok(std::ptr::null_mut());
        };
        let name = env.new_string(name)?;
        let label = env.new_string(label)?;
        let icon = match icon {
            None => JObject::null(),
            Some(bytes) => env.byte_array_from_slice(&bytes)?.into(),
        };
        Ok(env
            .new_object(
                "dev/rprobedesk/CatalogEntry",
                "(Ljava/lang/String;Ljava/lang/String;[B)V",
                &[(&name).into(), (&label).into(), (&icon).into()],
            )?
            .into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_isIcon(
    mut env: JNIEnv,
    _: JClass,
    bytes: JByteArray,
) -> jboolean {
    jni(&mut env, |env| {
        Ok(
            (env.get_array_length(&bytes)? <= 49152 && is_icon(&env.convert_byte_array(bytes)?))
                as jboolean,
        )
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_manifest(
    mut env: JNIEnv,
    _: JClass,
    xml: JByteArray,
) -> jobject {
    jni(&mut env, |env| {
        if !(8..=8 * 1024 * 1024).contains(&env.get_array_length(&xml)?) {
            return Err("APK 清单大小无效".into());
        }
        let apk = manifest::manifest(&env.convert_byte_array(xml)?)?;
        let name = env.new_string(apk.package)?;
        let version = match apk.version {
            None => JObject::null(),
            Some(v) => env.new_string(v)?.into(),
        };
        Ok(env
            .new_object(
                "dev/rprobedesk/ApkDetails",
                "(Ljava/lang/String;JLjava/lang/String;)V",
                &[(&name).into(), (apk.code as i64).into(), (&version).into()],
            )?
            .into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_action(
    mut env: JNIEnv,
    _: JClass,
    user: i32,
    name: JString,
    op: JString,
    activities: JString,
) -> jstring {
    jni(&mut env, |env| {
        let name: String = env.get_string(&name)?.into();
        let op: String = env.get_string(&op)?.into();
        let activities = optional(env, &activities)?;
        Ok(env
            .new_string(action(user, &name, &op, activities.as_deref())?)?
            .into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_files(
    mut env: JNIEnv,
    _: JClass,
    listing: JString,
    encoded: jboolean,
) -> jobjectArray {
    jni(&mut env, |env| {
        let mut raw: String = env.get_string(&listing)?.into();
        if encoded != 0 {
            raw.retain(|c| !c.is_ascii_whitespace());
            raw = String::from_utf8(STANDARD.decode(raw)?)?;
        }
        let rows = files(&raw)?;
        let class = env.find_class("dev/rprobedesk/TargetFile")?;
        let result = env.new_object_array(rows.len() as i32, &class, JObject::null())?;
        for (i, row) in rows.iter().enumerate() {
            env.with_local_frame(4, |env| -> jni::errors::Result<()> {
                let name = env.new_string(row.name)?;
                let file = env.new_object(
                    &class,
                    "(Ljava/lang/String;ZZJJZ)V",
                    &[
                        (&name).into(),
                        (row.directory as jboolean).into(),
                        (row.link as jboolean).into(),
                        row.size.into(),
                        row.modified.into(),
                        (row.regular as jboolean).into(),
                    ],
                )?;
                env.set_object_array_element(&result, i as i32, file)
            })?;
        }
        Ok(result.into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_path(
    mut env: JNIEnv,
    _: JClass,
    dir: JString,
    name: JString,
) -> jstring {
    jni(&mut env, |env| {
        let dir: String = env.get_string(&dir)?.into();
        let name: String = env.get_string(&name)?.into();
        if !dir.starts_with('/') || dir.contains('\0') || !valid_name(&name) {
            return Err("文件名无效".into());
        }
        Ok(env
            .new_string(format!("{}/{}", dir.trim_end_matches('/'), name))?
            .into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_regular(
    mut env: JNIEnv,
    _: JClass,
    stamp: JString,
) -> jboolean {
    jni(&mut env, |env| {
        let stamp: String = env.get_string(&stamp)?.into();
        Ok((mode_bits(stamp.split(':').next().unwrap_or_default()) == Some(0x8000)) as jboolean)
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeWorkspace_publish(
    mut env: JNIEnv,
    _: JClass,
    source: JString,
    destination: JString,
    existing: JString,
    stamp: JString,
) -> jstring {
    jni(&mut env, |env| {
        let source: String = env.get_string(&source)?.into();
        let destination: String = env.get_string(&destination)?.into();
        let existing: String = env.get_string(&existing)?.into();
        let stamp = optional(env, &stamp)?;
        Ok(env
            .new_string(publish(&source, &destination, &existing, stamp.as_deref())?)?
            .into_raw())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_states_and_unknown_launchers() {
        let rows = apps(
            "package:b.app versionCode:7\r\npackage:a.app\npackage:x;echo",
            "package:b.app",
            "package:a.app",
            Some("b.app/.Launcher\n"),
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "a.app");
        assert!(rows[0].system && !rows[0].frozen);
        assert_eq!(rows[1].version, "7");
        assert!(rows[1].frozen && rows[1].launchable == Some(true));
        assert_eq!(apps("package:android", "", "", None)[0].launchable, None);
        assert!(action(0, "b.app", "启动", Some("b.app.bad/.Activity")).is_err());
        assert_eq!(
            action(10, "b.app", "启动", Some("b.app/.Main")).unwrap(),
            "am start --user 10 -n 'b.app/.Main'"
        );
        assert!(action(0, "a;sh", "启动", None).is_err());
    }
    #[test]
    fn catalog_keeps_labels_if_icon_is_invalid() {
        let png = include_bytes!("../../../app/src/androidMain/res/mipmap-mdpi/ic_rprobedesk.png");
        let line = format!("dev.example\tVGVzdA==\t{}", STANDARD.encode(png));
        assert_eq!(catalog(&line).unwrap().2.as_deref(), Some(png.as_slice()));
        assert_eq!(catalog("dev.example\tVGVzdA==\tBAD").unwrap().1, "Test");
        assert!(catalog("dev.example\tVGVzdA==\tBAD").unwrap().2.is_none());
    }
    #[test]
    fn file_types_and_unusual_names() {
        let rows = files("81a4 1 10\n报\n告\0ld 2 4.2\ndir\0a1ff 2 2\nlink\0").unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows[0].directory && rows[0].link && !rows[0].regular);
        assert!(!rows[1].regular && rows[1].link);
        assert_eq!(rows[2].name, "报\n告");
        assert!(files("81a4 1 10\n../invalid").is_err());
        assert!(publish("/tmp/a", "/tmp/b", "a1ff:3", None).is_err());
        let cmd = publish("/tmp/b'file", "/sdcard/a", "", Some("81a4:0")).unwrap();
        assert!(
            cmd.contains("'/tmp/b'\\''file'") && cmd.contains("set -C") && cmd.contains("rename ")
        );
    }
}
