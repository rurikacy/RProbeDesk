//! Windows device services. Every operation carries a session ID. No command
//! looks up a different transport by address after its session is established.
mod logs;
mod panel;
mod protocol;
mod server;

use logs::Logs;
use panel::Probe;
use protocol::{Channel, SHELL};
use rand::Rng;
use rprobe_core::{runtime, wireless, Decision};
use serde_json::{json, Value};
use server::Binding;
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant, SystemTime},
};

static ACTIVE: Mutex<Option<Session>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);
static CONNECTING: Mutex<()> = Mutex::new(());
static PAIRED: Mutex<Option<(IpAddr, Instant)>> = Mutex::new(None);

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn text<'a>(data: &'a Value, key: &str) -> &'a str {
    data[key].as_str().unwrap_or_default()
}

fn endpoint(data: &Value) -> Result<SocketAddr, String> {
    let ip = text(data, "address").trim();
    let ip = ip
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(ip);
    let port = data["port"]
        .as_u64()
        .or_else(|| text(data, "port").parse().ok())
        .filter(|&p| (1..=65535).contains(&p))
        .ok_or("端口应在 1–65535 之间")?;
    let address = if ip.contains(':') {
        format!("[{ip}]:{port}")
    } else {
        format!("{ip}:{port}")
    };
    address
        .parse()
        .map_err(|_| "请输入有效的 IPv4 或 IPv6 地址".into())
}

fn discover() -> Result<Value, String> {
    let mut seen = BTreeMap::new();
    for r in rprobe_core::discover(Duration::from_millis(2500)).map_err(err)? {
        let pairing = r.service == "_adb-tls-pairing._tcp";
        for address in r.addresses {
            let row = json!({"name":r.name,"address":address,"port":r.port,"pairing":pairing});
            if let Ok(addr) = endpoint(&row) {
                seen.insert((addr, pairing), row);
            }
        }
    }
    Ok(Value::Array(seen.into_values().collect()))
}

fn android_dir() -> Result<PathBuf, String> {
    if let Some(home) = env::var_os("ANDROID_USER_HOME") {
        return Ok(home.into());
    }
    let base = env::var_os("ANDROID_SDK_HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .ok_or("找不到主控密钥目录")?;
    Ok(PathBuf::from(base).join(".android"))
}

fn save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("未选择目录")?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
    file.write_all(bytes).map_err(err)?;
    file.as_file().sync_all().map_err(err)?;
    file.persist(path).map_err(err)?;
    Ok(())
}

fn pins() -> Result<(PathBuf, BTreeMap<String, String>), String> {
    let path = crate::prefs::profile_dir()?.join("verified-peers.json");
    let map = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(err)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(err(e)),
    };
    Ok((path, map))
}

#[derive(Default)]
struct Challenge {
    code: Option<String>,
    expires: Option<Instant>,
    review: Option<String>,
}
impl Challenge {
    fn pending(&self) -> bool {
        self.code.is_some() || self.review.is_some()
    }
    fn check(&self, data: &Value) -> Result<(), String> {
        if !self.pending() {
            return Err("当前设备无需核对".into());
        }
        if self.expires.is_some_and(|time| Instant::now() >= time)
            || self
                .code
                .as_ref()
                .is_some_and(|c| c != text(data, "code").trim())
        {
            return Err("设备确认未通过，请重新连接并核对目标通知".into());
        }
        if self.review.is_some() && data["accept"] != true {
            return Err("请核对目标信息".into());
        }
        Ok(())
    }
}

struct Inner {
    id: u64,
    record: String,
    addr: SocketAddr,
    serial: String,
    adb: PathBuf,
    tls: Option<(i64, Arc<wireless::Device>)>,
    link: Mutex<Option<Arc<Binding>>>,
    mirror_start: Mutex<()>,
    closed: AtomicBool,
    challenge: Mutex<Challenge>,
    probe: OnceLock<Probe>,
    ticks: Mutex<Vec<i64>>,
    logs: Mutex<Arc<Mutex<Logs>>>,
}
impl Inner {
    fn close(&self) {
        if !self.closed.swap(true, Ordering::AcqRel) {
            if let Some((id, _)) = self.tls {
                wireless::close(id);
            }
            self.logs.lock().unwrap().lock().unwrap().stop();
            if let Some(link) = self.link.lock().unwrap().take() {
                link.close();
            }
        }
    }
}
impl Drop for Inner {
    fn drop(&mut self) {
        self.close();
    }
}

#[derive(Clone)]
pub struct Session(Arc<Inner>);

impl Session {
    fn alive(&self) -> bool {
        !self.0.closed.load(Ordering::Acquire)
            && (self.0.tls.is_some()
                || self
                    .0
                    .link
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|l| l.alive()))
    }

    fn peer(&self) -> &str {
        self.0
            .tls
            .as_ref()
            .map(|(_, d)| d.pin())
            .unwrap_or_default()
    }

    fn describe(&self) -> Value {
        let probe = self.0.probe.get().unwrap();
        let challenge = self.0.challenge.lock().unwrap();
        let mirror = self
            .0
            .link
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|link| link.mirroring());
        json!({
            "session":self.0.id, "id": self.0.record,"serial":self.0.serial, "peer":self.peer(),
            "model":probe.facts["型号"],"deviceDigest":probe.digest,
            "confirm":challenge.code.is_some(), "review":challenge.review,"mirror":mirror
        })
    }

    fn confirm(&self, data: &Value) -> Result<Value, String> {
        let mut challenge = self.0.challenge.lock().unwrap();
        challenge.check(data)?;
        if challenge.code.is_some() {
            let (path, mut known) = pins()?;
            known.insert(self.0.serial.clone(), self.peer().into());
            save(&path, &serde_json::to_vec(&known).map_err(err)?)?;
        }
        *challenge = Challenge::default();
        drop(challenge);
        Ok(self.describe())
    }

    fn mirror(&self, data: &Value) -> Result<(), String> {
        let _start = self.0.mirror_start.try_lock().map_err(|_| "镜像正在启动")?;
        let mut slot = self.0.link.lock().unwrap();
        if let Some(link) = slot.as_ref() {
            if link.focus_mirror() {
                return Ok(());
            }
            link.stop_mirror();
        }
        if self.0.tls.is_some() {
            // Validate that the private server used by scrcpy reached the same
            // device as the authenticated transport, even if the endpoint moved.
            let link = Binding::connect(&self.0.adb, &self.0.serial).map_err(err)?;
            let path = format!("/data/local/tmp/rprobe-mirror-{}", uuid::Uuid::new_v4());
            let nonce = uuid::Uuid::new_v4().to_string();
            self.shell(&format!(
                "umask 077; set -C; printf %s '{nonce}' > '{path}'"
            ))?;
            let response = Channel::open(&link, SHELL, false)
                .and_then(|c| c.run(&format!("cat '{path}'"), 128));
            let _ = self.shell(&format!("rm -f '{path}'"));
            if !matches!(response,Ok((0,ref out,_)) if out==nonce.as_bytes()) {
                return Err("镜像后端无法核对当前设备身份".into());
            }
            *slot = Some(link);
        }
        let link = slot.clone().ok_or("设备会话已关闭")?;
        drop(slot); // Keep status, shell and disconnect available while waiting for video.
        let exe = crate::tool("scrcpy", text(data, "scrcpy"))?;
        link.mirror(&self.0.adb, &self.0.serial, &exe)
    }

    fn screenshot(&self) -> Result<Value, String> {
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG", &["png"])
            .set_file_name(format!("RProbeDesk_{timestamp}.png"))
            .save_file()
        else {
            return Ok(Value::Null);
        };
        let (code, out, stderr) = self
            .open("shell,v2,raw:sh -s", false)?
            .run("screencap -p", 64 * 1024 * 1024)
            .map_err(err)?;
        if code != 0
            || !out.starts_with(b"\x89PNG\r\n\x1a\n")
            || !out.ends_with(b"IEND\xaeB\x60\x82")
        {
            return Err(format!("目标截图失败 {stderr}"));
        }
        save(&path, &out)?;
        Ok(json!(path))
    }
}

fn review(data: &Value, addr: SocketAddr, probe: &Probe, plain: bool) -> Option<String> {
    let original = text(data, "verifiedEndpoint");
    let previous = text(data, "lastModel");
    let digest = text(data, "deviceDigest");
    let model = &probe.facts["型号"];
    let reason = rprobe_core::probe::review_reason(
        !original.is_empty() && original.parse::<SocketAddr>().ok() != Some(addr),
        plain,
        !original.is_empty(),
        digest,
        probe.digest.as_deref().unwrap_or_default(),
        previous,
        model,
    )?;
    Some(format!(
        "{reason}\n{addr} · {model} · Android {} · 用户 {}",
        probe.facts["Android"], probe.facts["Android 用户"]
    ))
}

fn connect(data: &Value, addr: SocketAddr, retry: Option<&Session>) -> Result<Value, String> {
    let serial = addr.to_string();
    let adb = match retry {
        Some(old) => old.0.adb.clone(),
        None => crate::tool("adb", text(data, "adb"))?,
    };
    let mut paired = PAIRED.lock().unwrap();
    let fresh = retry.is_none()
        && paired.is_some_and(|(ip, at)| ip == addr.ip() && at.elapsed().as_secs() < 300);
    if fresh {
        paired.take();
    }
    drop(paired);
    let (_, known) = pins()?;
    let previous = known
        .get(&serial)
        .cloned()
        .unwrap_or_else(|| crate::prefs::legacy_peer(&serial));
    let required = retry.map_or("", Session::peer);
    let expected = if !required.is_empty() {
        required.to_owned()
    } else if fresh {
        String::new()
    } else {
        previous.clone()
    };
    let rt = runtime().map_err(err)?;
    let id = rt
        .block_on(wireless::connect(addr, &android_dir()?, expected))
        .map_err(err)?;
    let (tls, link) = if id != 0 {
        (Some((id, wireless::device(id).map_err(err)?)), None)
    } else {
        if fresh {
            return Err("已配对设备必须使用 TLS 连接端口".into());
        }
        (None, Some(Binding::connect(&adb, &serial).map_err(err)?))
    };
    let current = Session(Arc::new(Inner {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        record: retry.map_or_else(|| text(data, "id").to_owned(), |s| s.0.record.clone()),
        addr,
        serial,
        adb,
        tls,
        link: Mutex::new(link),
        mirror_start: Mutex::new(()),
        closed: AtomicBool::new(false),
        challenge: Mutex::default(),
        probe: OnceLock::new(),
        ticks: Mutex::default(),
        logs: Mutex::default(),
    }));
    if let Some((_, device)) = &current.0.tls {
        let weak = Arc::downgrade(&current.0);
        let device = device.clone();
        rt.spawn(async move {
            device.ended().await;
            if let Some(inner) = weak.upgrade() {
                inner.close();
            }
        });
    }
    let mut challenge = Challenge::default();
    match rprobe_core::decide(required, current.peer(), &previous, false, fresh, false) {
        Decision::Accept => {}
        Decision::Confirm if retry.is_none() => {
            let code = format!("{:08}", rand::rngs::OsRng.gen_range(0..100000000));
            current.shell(&format!(
                "cmd notification post -t RProbeDesk RProbeDesk-confirm {code}"
            ))?;
            challenge.code = Some(code);
            challenge.expires = Some(Instant::now() + Duration::from_secs(90));
        }
        _ => return Err("目标身份已变更，请重新配对并核对设备".into()),
    }
    let probe = current.probe()?;
    if let Some(old) = retry {
        let previous_digest = old.0.probe.get().and_then(|p| p.digest.as_deref());
        if !same_device(
            required,
            previous_digest,
            current.peer(),
            probe.digest.as_deref(),
        ) {
            return Err("目标身份变化，已停止重连".into());
        }
    } else {
        challenge.review = review(data, addr, &probe, current.0.tls.is_none());
    }
    current.0.probe.get_or_init(|| probe);
    *current.0.challenge.lock().unwrap() = challenge;
    let result = current.describe();
    let mut active = ACTIVE.lock().unwrap();
    if let Some(old) = retry {
        if active.as_ref().is_none_or(|s| s.0.id != old.0.id) {
            return Err("重连已取消".into());
        }
        if old.0.addr != addr {
            let (path, mut known) = pins()?;
            known.insert(current.0.serial.clone(), required.into());
            save(&path, &serde_json::to_vec(&known).map_err(err)?)?;
        }
    }
    let previous = active.replace(current);
    drop(active);
    if let Some(previous) = previous {
        previous.0.close();
    }
    Ok(result)
}

fn same_device(pin: &str, digest: Option<&str>, new_pin: &str, new_digest: Option<&str>) -> bool {
    pin == new_pin && (!pin.is_empty() || (digest.is_some() && digest == new_digest))
}

fn reconnect(data: &Value) -> Result<Value, String> {
    let old = ACTIVE
        .lock()
        .unwrap()
        .clone()
        .filter(|s| data["session"].as_u64() == Some(s.0.id) && !s.alive())
        .ok_or("原会话已切换")?;
    if old.0.challenge.lock().unwrap().pending()
        || (old.peer().is_empty() && old.0.probe.get().is_none_or(|p| p.digest.is_none()))
    {
        return Err("原设备没有可用于重连的身份".into());
    }
    let mut addr = old.0.addr;
    // Only try another advertised port when the TLS key is pinned before dialing.
    if !old.peer().is_empty() && data["rediscover"] == true {
        let services = rprobe_core::discover(Duration::from_millis(1800)).unwrap_or_default();
        let ports: std::collections::BTreeSet<_> = services
            .into_iter()
            .filter(|r| {
                r.service == "_adb-tls-connect._tcp"
                    && r.port != addr.port()
                    && r.addresses.contains(&addr.ip().to_string())
            })
            .map(|r| r.port)
            .collect();
        if ports.len() == 1 {
            addr.set_port(*ports.first().unwrap());
        }
    }
    let mut info = connect(data, addr, Some(&old))?;
    info["port"] = json!(addr.port());
    Ok(info)
}

fn selected(data: &Value) -> Result<Session, String> {
    ACTIVE
        .lock()
        .unwrap()
        .as_ref()
        .filter(|s| data["session"].as_u64() == Some(s.0.id) && s.alive())
        .cloned()
        .ok_or_else(|| "设备会话已关闭或切换，请重新连接".into())
}

pub fn session(data: &Value) -> Result<Session, String> {
    let s = selected(data)?;
    if s.0.challenge.lock().unwrap().pending() {
        return Err("请先核对目标设备".into());
    }
    Ok(s)
}

pub fn shutdown() {
    let current = ACTIVE.lock().unwrap().take();
    if let Some(current) = current {
        current.0.close();
    }
}

pub fn handle(op: &str, data: &Value) -> Result<Value, String> {
    match op {
        "discover" => discover(),
        "pair" => {
            let addr = endpoint(data)?;
            server::pair(
                &crate::tool("adb", text(data, "adb"))?,
                &addr.to_string(),
                text(data, "code"),
            )
            .map_err(err)?;
            *PAIRED.lock().unwrap() = Some((addr.ip(), Instant::now()));
            Ok(json!(true))
        }
        "connect" | "reconnect" => {
            let _guard = CONNECTING.try_lock().map_err(|_| "正在连接设备")?;
            if op == "reconnect" {
                reconnect(data)
            } else {
                connect(data, endpoint(data)?, None)
            }
        }
        "confirm" => {
            let s = selected(data)?;
            s.confirm(data).inspect_err(|_| s.0.close())
        }
        "status" => {
            let current = ACTIVE.lock().unwrap().clone();
            Ok(current
                .filter(|s| s.alive())
                .map_or(Value::Null, |s| s.describe()))
        }
        "disconnect" => {
            let mut active = ACTIVE.lock().unwrap();
            if let Some(s) = active.take_if(|s| data["session"].as_u64() == Some(s.0.id)) {
                drop(active);
                s.0.close();
            }
            Ok(Value::Null)
        }
        "panel" => session(data)?.panel(),
        "details" => session(data)?.details(),
        "screenshot" => session(data)?.screenshot(),
        "shell" => {
            let (code, stdout, stderr) = session(data)?.raw(text(data, "command"))?;
            Ok(json!({"stdout":stdout,"stderr":stderr,"code":code}))
        }
        "mirror" => {
            session(data)?.mirror(data)?;
            Ok(json!(true))
        }
        "mirrorStop" => {
            if let Some(link) = session(data)?.0.link.lock().unwrap().as_ref() {
                link.stop_mirror();
            }
            Ok(Value::Null)
        }
        "logStart" => session(data)?.start_logs(data),
        "logStop" => {
            session(data)?.0.logs.lock().unwrap().lock().unwrap().stop();
            Ok(Value::Null)
        }
        "logs" => Ok(session(data)?
            .0
            .logs
            .lock()
            .unwrap()
            .lock()
            .unwrap()
            .page(data["after"].as_u64().unwrap_or(0))),
        "logExport" => {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Text", &["txt", "log"])
                .set_file_name("RProbeDesk-logcat.txt")
                .save_file()
            else {
                return Ok(Value::Null);
            };
            save(&path, text(data, "text").as_bytes())?;
            Ok(json!(path))
        }
        _ => Err("不支持的设备操作".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_requires_a_stable_identity_and_the_same_transport_kind() {
        assert!(same_device("tls:a", None, "tls:a", None));
        assert!(!same_device("tls:a", None, "tls:b", None));
        assert!(!same_device("tls:a", Some("x"), "", Some("x")));
        assert!(!same_device("", None, "", None));
        assert!(!same_device("", Some("x"), "", Some("y")));
        assert!(same_device("", Some("x"), "", Some("x")));
    }

    #[test]
    fn endpoints_are_literal_and_scoped() {
        assert_eq!(
            endpoint(&json!({"address":"[fe80::1%6]","port":"5555"}))
                .unwrap()
                .to_string(),
            "[fe80::1%6]:5555"
        );
        for data in [
            json!({"address":"host","port":5555}),
            json!({"address":"1.2.3.4","port":0}),
            json!({"address":"1.2.3.4","port":65536}),
        ] {
            assert!(endpoint(&data).is_err());
        }
    }
    #[test]
    fn both_review_and_verification_can_be_required() {
        let challenge = Challenge {
            code: Some("01234567".into()),
            review: Some("changed".into()),
            expires: Some(Instant::now() + Duration::from_secs(5)),
        };
        assert!(challenge.check(&json!({"accept":true})).is_err());
        assert!(challenge.check(&json!({"code":"01234567"})).is_err());
        assert!(challenge
            .check(&json!({"code":"01234567","accept":true}))
            .is_ok());
    }
}
