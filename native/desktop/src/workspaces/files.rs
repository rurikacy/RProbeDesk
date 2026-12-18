use super::{arg, confirm, io_error, progress, text, Result};
use crate::device::Session;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::fs;
use uuid::Uuid;

pub(super) fn handle(device: &Session, op: &str, data: &Value) -> Result<Value> {
    let dir = directory(text(data, "dir")?)?;
    match op {
        "files.list" => list(device, dir),
        "files.upload" => upload(device, dir, data),
        "files.download" => download(device, dir, data),
        "files.move" => move_file(device, dir, data),
        _ => Err("未知文件操作".into()),
    }
}

fn directory(path: &str) -> Result<&str> {
    if !path.starts_with('/') || path.contains('\0') {
        return Err("请输入设备绝对路径".into());
    }
    Ok(path.trim_end_matches('/'))
}

fn path(dir: &str, name: &str) -> Result<String> {
    if matches!(name, "" | "." | "..") || name.contains(['/', '\0']) {
        return Err("无效文件名".into());
    }
    Ok(format!("{dir}/{name}"))
}

fn list(device: &Session, dir: &str) -> Result<Value> {
    // Preserve filenames containing tabs, CR or LF even on line-oriented transports.
    let cmd = r#"
set -o pipefail
cd @DIR@ || exit 1
(
if find . -maxdepth 0 -printf '' >/dev/null 2>&1; then
    find . -mindepth 1 -maxdepth 1 -type l -exec test -d {} \; -printf 'ld %s %T@\n%f\0' -o -printf '%M %s %T@\n%f\0'
else
    ls -A -- . >/dev/null || exit 1
    for f in ./* ./.[!.]* ./..?*; do
        [ -e "$f" ] || [ -L "$f" ] || continue
        if [ -L "$f" ] && [ -d "$f" ]; then stat -c 'ld %s %Y' -- "$f"
        else stat -c '%f %s %Y' -- "$f"; fi || exit 1
        printf '%s\0' "${f#./}"
    done
fi
) | base64"#.replace("@DIR@", &arg(if dir.is_empty() { "/" } else { dir }));
    let raw = device.shell(&cmd)?;
    let bytes = STANDARD
        .decode(raw.split_whitespace().collect::<String>())
        .map_err(|_| "目录不可读")?;
    parse_files(std::str::from_utf8(&bytes).map_err(|_| "设备文件名不是有效 UTF-8")?)
}

fn parse_files(raw: &str) -> Result<Value> {
    const INVALID: &str = "设备返回的目录格式无效";
    let mut rows = Vec::new();
    if !raw.is_empty() && !raw.ends_with('\0') {
        return Err(INVALID.into());
    }
    for entry in raw.split_terminator('\0') {
        let (meta, name) = entry.split_once('\n').ok_or(INVALID)?;
        if matches!(name, "." | "..") {
            continue;
        }
        path("", name)?;
        let mut fields = meta.split_whitespace();
        let mode = fields.next().ok_or(INVALID)?;
        let size: u64 = fields.next().ok_or(INVALID)?.parse().map_err(|_| INVALID)?;
        let modified: i64 = fields
            .next()
            .ok_or(INVALID)?
            .split('.')
            .next()
            .unwrap()
            .parse()
            .map_err(|_| INVALID)?;
        let kind = match mode {
            "ld" => 0xa000,
            _ if mode.len() < 10 => u16::from_str_radix(mode, 16).map_err(|_| INVALID)? & 0xf000,
            _ => match mode.as_bytes()[0] {
                b'd' => 0x4000,
                b'l' => 0xa000,
                b'-' => 0x8000,
                _ => 0,
            },
        };
        let directory = kind == 0x4000 || mode == "ld";
        rows.push(json!({
            "name":name, "size":size, "modified":modified, "directory":directory,
            "link":kind==0xa000, "regular":kind==0x8000
        }));
    }
    rows.sort_by(|a, b| {
        b["directory"]
            .as_bool()
            .cmp(&a["directory"].as_bool())
            .then_with(|| a["name"].as_str().cmp(&b["name"].as_str()))
    });
    Ok(Value::Array(rows))
}

const STAT: &str = "stat -c '%f:%d:%i:%s:%y' --";

fn stamp(device: &Session, file: &str) -> Result<String> {
    let f = arg(file);
    let value = device.shell(&format!("if [ -e {f} ] || [ -L {f} ]; then {STAT} {f}; fi"))?;
    let value = value.trim();
    if !value.is_empty() && !regular(value) {
        return Err("不支持操作目录、链接或特殊文件".into());
    }
    Ok(value.to_owned())
}

fn regular(stamp: &str) -> bool {
    stamp
        .split_once(':')
        .and_then(|(mode, _)| u16::from_str_radix(mode, 16).ok())
        .is_some_and(|mode| mode & 0xf000 == 0x8000)
}

// Android mksh's rename is a single filesystem operation. Reserve a new path with
// noclobber and check its inode before replacing it or removing it on failure.
fn publish(device: &Session, src: &str, dst: &str, original: &str, existing: &str) -> Result<()> {
    let parent = dst.rsplit_once('/').ok_or("无效目标路径")?.0;
    let folder = arg(if parent.is_empty() { "/" } else { parent });
    let mut cmd = format!(
        r#"
src={}
dst={}
[ -d {folder} ] || {{ echo '目标目录不存在'; exit 1; }}
[ -f "$src" ] && [ ! -L "$src" ] && [ "$({STAT} "$src")" = {} ] || {{ echo '源文件已变化'; exit 1; }}
[ "$(stat -c %d -- "$src")" = "$(stat -L -c %d -- {folder})" ] || {{ echo '仅支持同一卷内移动'; exit 1; }}
"#,
        arg(src),
        arg(dst),
        arg(original)
    );
    if existing.is_empty() {
        cmd.push_str(
            r#"
hold=''
ours() { [ -n "$hold" ] && [ "$(stat -c '%f:%d:%i:%s:%y' -- "$dst" 2>/dev/null)" = "$hold" ]; }
trap 'if ours; then rm -- "$dst"; fi' EXIT
trap 'exit 1' HUP INT TERM
[ ! -e "$dst" ] && [ ! -L "$dst" ] || { echo '目标同名文件已存在'; exit 1; }
set -C
exec 6> "$dst" || exit 1
hold=$(stat -L -c '%f:%d:%i:%s:%y' -- "/proc/$BASHPID/fd/6") || exit 1
ours || { echo '目标已变动，无法提交'; exit 1; }
rename "$src" "$dst" || exit 1
trap - EXIT HUP INT TERM"#,
        );
    } else {
        cmd.push_str(&format!(
            r#"
[ "$({STAT} "$dst")" = {} ] || {{ echo '目标已变化，无法覆盖'; exit 1; }}
rename "$src" "$dst""#,
            arg(existing)
        ));
    }
    device
        .shell(&cmd)
        .map_err(|e| format!("请核实目标状态 · {e}"))?;
    Ok(())
}

fn confirm_write(data: &Value, overwrite: bool, detail: &str) -> bool {
    let title = match (data["en"] == true, overwrite) {
        (true, true) => "Overwrite the existing file?",
        (true, false) => "Move file?",
        (false, true) => "覆盖同名文件？",
        (false, false) => "移动文件？",
    };
    let target = data["target"].as_str().unwrap_or_default();
    confirm(title, &format!("{target}\n{detail}"))
}

fn upload(device: &Session, dir: &str, data: &Value) -> Result<Value> {
    let Some(file) = rfd::FileDialog::new().pick_file() else {
        return Ok(Value::Null);
    };
    let name = file
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("文件名无效")?;
    let size = file.metadata().map_err(io_error)?.len();
    let dst = path(dir, name)?;
    let existing = stamp(device, &dst)?;
    if !existing.is_empty() && !confirm_write(data, true, &dst) {
        return Ok(Value::Null);
    }
    let folder = path(dir, &format!(".rpd-{}", Uuid::new_v4()))?;
    let tmp = path(&folder, "payload")?;
    let marker = Uuid::new_v4();
    let stage = arg(&folder);
    device.shell(&format!(
        "umask 077; mkdir -- {stage} && cd {stage} && printf '%s' {marker} > owner"
    ))?;
    progress::phase("upload", Some(size))?;
    let result = device
        .push(&file, &tmp, &mut progress::advance)
        .and_then(|_| {
            progress::phase("", None)?;
            let original = stamp(device, &tmp)?;
            if original
                .split(':')
                .nth(3)
                .and_then(|s| s.parse::<u64>().ok())
                != Some(size)
            {
                return Err("上传字节数不一致".into());
            }
            publish(device, &tmp, &dst, &original, &existing)
        });
    if device
        .shell(&format!(
            r#"[ ! -L {stage} ] && cd {stage} && [ -f owner ] && [ ! -L owner ] && [ "$(cat owner)" = "{marker}" ] &&
rm -f -- payload && rm -- owner && cd / && rmdir -- {stage}"#
        ))
        .is_err()
    {
        return Err(format!("请核实目标状态及暂存目录 · {folder}"));
    }
    result?;
    Ok(json!(dst))
}

fn move_file(device: &Session, dir: &str, data: &Value) -> Result<Value> {
    let name = text(data, "name")?;
    let src = path(dir, name)?;
    let dst = path(directory(text(data, "destination")?)?, name)?;
    let original = stamp(device, &src)?;
    if original.is_empty() {
        return Err("源文件不存在".into());
    }
    let existing = stamp(device, &dst)?;
    if src == dst || existing == original {
        return Err("源和目标指向同一文件".into());
    }
    if !confirm_write(data, !existing.is_empty(), &format!("{src}\n→ {dst}")) {
        return Ok(Value::Null);
    }
    publish(device, &src, &dst, &original, &existing)?;
    Ok(json!(dst))
}

fn download(device: &Session, dir: &str, data: &Value) -> Result<Value> {
    let name = text(data, "name")?;
    let src = path(dir, name)?;
    let suggested = name.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "_");
    let Some(dest) = rfd::FileDialog::new().set_file_name(suggested).save_file() else {
        return Ok(Value::Null);
    };
    let previous = match dest.symlink_metadata() {
        Ok(meta) if meta.is_file() => Some((meta.len(), meta.modified().map_err(io_error)?)),
        Ok(_) => return Err("请选择普通文件".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(io_error(e)),
    };
    let tmp =
        tempfile::NamedTempFile::new_in(dest.parent().ok_or("无效路径")?).map_err(io_error)?;
    let before = stamp(device, &src)?;
    if before.is_empty() {
        return Err("源文件不存在".into());
    }
    progress::phase("download", data["size"].as_u64())?;
    device.pull(&src, tmp.path(), &mut progress::advance)?;
    progress::phase("", None)?;
    let size = fs::metadata(tmp.path()).map_err(io_error)?.len();
    if data["size"] != size || before != stamp(device, &src)? {
        return Err("设备文件已变化，请刷新后重试".into());
    }
    if let Some(old) = previous {
        let now = dest.symlink_metadata().map_err(io_error)?;
        if !now.is_file() || old != (now.len(), now.modified().map_err(io_error)?) {
            return Err("目标文件已变化，无法覆盖".into());
        }
        tmp.persist(&dest).map_err(|e| io_error(e.error))?;
    } else {
        tmp.persist_noclobber(&dest)
            .map_err(|e| io_error(e.error))?;
    }
    Ok(json!(dest.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_preserves_special_names_and_types() {
        let rows =
            parse_files("-rw------- 19 3.4\na\r\n'b\0ld 9 7\nd\0a1ff 2 1\nl\x0041fd 44 8\na\0")
                .unwrap();
        assert_eq!(rows[0]["name"], "a");
        assert_eq!(rows[1]["directory"], true);
        assert_eq!(rows[1]["link"], true);
        assert_eq!(rows[2]["name"], "a\r\n'b");
        assert_eq!(rows[2]["regular"], true);
        assert_eq!(rows[3]["regular"], false);
        assert!(parse_files("81ff 2 1\ntruncated").is_err());
        assert!(parse_files("81ff 2 1\n../unsafe\0").is_err());
    }

    #[test]
    fn file_guards() {
        assert!(directory("relative").is_err());
        assert_eq!(path(directory("/").unwrap(), "a").unwrap(), "/a");
        assert!(path("/sdcard", "..").is_err());
        assert!(regular("81ff:1:2:3:4"));
        assert!(!regular("a1ff:1:2:3:4"));
        assert!(!regular("41fd:1:2:3:4"));
    }
}
