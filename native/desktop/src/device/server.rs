//! A fresh, private loopback ADB server owns each legacy or mirror connection.
//! This prevents stale transport IDs from being reused across sessions.
use super::err;
use std::{
    env,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, HWND},
    NetworkManagement::IpHelper::{GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER},
    Networking::WinSock::AF_INET,
    UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
        ShowWindowAsync, SW_RESTORE,
    },
};

fn mirror_window(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        window: Option<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: isize) -> i32 {
        // EnumWindows calls this synchronously with our stack-local Search.
        let search = &mut *(data as *mut Search);
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if owner == search.pid && IsWindowVisible(hwnd) != 0 {
            search.window = Some(hwnd);
            return 0;
        }
        1
    }
    let mut search = Search { pid, window: None };
    unsafe { EnumWindows(Some(visit), std::ptr::addr_of_mut!(search) as isize) };
    search.window
}

fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    let dir = exe.parent().unwrap_or(Path::new("."));
    let windows = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let paths = [
        dir.to_path_buf(),
        Path::new(&windows).join("System32"),
        windows.into(),
    ];
    if let Ok(path) = env::join_paths(paths) {
        cmd.env("PATH", path);
    }
    cmd.creation_flags(0x08000000)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("ADB_SERVER_SOCKET")
        .env("ADB_MDNS_AUTO_CONNECT", "0")
        .env("ADB_LOCAL_TRANSPORT_MAX_PORT", "0");
    cmd
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn listener(pid: u32) -> io::Result<Option<u16>> {
    // MIB_TCPTABLE_OWNER_PID is a DWORD count followed by six DWORDs per IPv4 row.
    let mut table = vec![0u32; 2048];
    loop {
        let mut size = (table.len() * 4) as u32;
        // SAFETY: table is DWORD-aligned, writable and sized in bytes for this call.
        let result = unsafe {
            GetExtendedTcpTable(
                table.as_mut_ptr().cast(),
                &mut size,
                0,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if result == ERROR_INSUFFICIENT_BUFFER {
            table.resize((size as usize).div_ceil(4), 0);
            continue;
        }
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        return Ok(table[1..]
            .as_chunks::<6>()
            .0
            .iter()
            .take(table[0] as usize)
            .find(|r| r[5] == pid && r[1].to_ne_bytes() == Ipv4Addr::LOCALHOST.octets())
            .map(|r| u16::from_be(r[2] as u16)));
    }
}

fn read_string(stream: &mut TcpStream) -> io::Result<String> {
    let mut prefix = [0; 4];
    stream.read_exact(&mut prefix)?;
    let len =
        u16::from_str_radix(&String::from_utf8_lossy(&prefix), 16).map_err(io::Error::other)?;
    let mut bytes = vec![0; len as usize];
    stream.read_exact(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn request(socket: &mut TcpStream, service: &str) -> io::Result<()> {
    let mut status = [0; 4];
    socket.write_all(format!("{:04x}{service}", service.len()).as_bytes())?;
    socket.read_exact(&mut status)?;
    match &status {
        b"OKAY" => Ok(()),
        b"FAIL" => Err(io::Error::other(read_string(socket)?)),
        _ => Err(io::Error::other("ADB 服务返回无效响应")),
    }
}

struct Server {
    child: Process,
    port: u16,
}
impl Server {
    fn start(adb: &Path) -> io::Result<Self> {
        let mut child = Process(
            command(adb)
                .args([
                    "-L",
                    "tcp:0",
                    "--one-device",
                    "rprobedesk-network-only",
                    "nodaemon",
                    "server",
                ])
                .spawn()?,
        );
        let start = Instant::now();
        while child.0.try_wait()?.is_none() && start.elapsed().as_secs() < 6 {
            if let Some(port) = listener(child.0.id())? {
                return Ok(Self { child, port });
            }
            thread::sleep(Duration::from_millis(30));
        }
        Err(io::Error::other("专用 ADB 服务启动失败，请检查工具版本"))
    }

    fn socket(&mut self) -> io::Result<TcpStream> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(4))?;
        if self.child.0.try_wait()?.is_some() {
            return Err(io::Error::other("专用 ADB 服务已退出"));
        }
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(25)))?;
        stream.set_write_timeout(Some(Duration::from_secs(15)))?;
        Ok(stream)
    }
    fn client(&self, exe: &Path) -> Command {
        let mut client = command(exe);
        client.env("ADB_SERVER_SOCKET", format!("tcp:127.0.0.1:{}", self.port));
        client
    }
}

pub(super) fn pair(adb: &Path, serial: &str, code: &str) -> io::Result<()> {
    if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) {
        return Err(io::Error::other("请输入六位配对码"));
    }
    let server = Server::start(adb)?;
    let mut child = Process(
        server
            .client(adb)
            .args(["pair", serial])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?,
    );
    writeln!(child.0.stdin.take().unwrap(), "{code}")?;
    let start = Instant::now();
    while child.0.try_wait()?.is_none() {
        if start.elapsed().as_secs() >= 45 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(50));
    }
    let mut stdout = String::new();
    child.0.stdout.take().unwrap().read_to_string(&mut stdout)?;
    if child.0.wait()?.success() && stdout.contains("Successfully paired") {
        Ok(())
    } else {
        Err(io::Error::other("配对失败，请核对配对端口和有效期"))
    }
}

pub(super) struct Binding {
    transport: i64,
    server: Mutex<Option<Server>>,
    mirror: Mutex<Option<Process>>,
}

impl Binding {
    pub fn connect(adb: &Path, serial: &str) -> io::Result<Arc<Self>> {
        let mut server = Server::start(adb)?;
        let mut socket = server.socket()?;
        request(&mut socket, &format!("host:connect:{serial}"))?;
        let reply = read_string(&mut socket)?;
        if !reply.starts_with("connected to ") && !reply.starts_with("already connected to ") {
            return Err(io::Error::other(reply));
        }
        let tracker = rprobe_core::track(serial.into(), server.port.into())?;
        let link = Arc::new(Self {
            transport: tracker.transport_id,
            server: Mutex::new(Some(server)),
            mirror: Mutex::new(None),
        });
        let weak = Arc::downgrade(&link);
        thread::Builder::new()
            .name("adb-tracker".into())
            .spawn(move || {
                let _ = rprobe_core::wait_for_disconnect(&tracker);
                if let Some(link) = weak.upgrade() {
                    link.close();
                }
            })?;
        Ok(link)
    }

    pub fn close(&self) {
        self.server.lock().unwrap().take();
        self.stop_mirror();
    }

    pub fn alive(&self) -> bool {
        self.server.lock().unwrap().is_some()
    }

    pub fn open(&self, name: &str, streaming: bool) -> io::Result<TcpStream> {
        let mut s = self
            .server
            .lock()
            .unwrap()
            .as_mut()
            .ok_or(io::ErrorKind::NotConnected)?
            .socket()?;
        request(&mut s, &format!("host:transport-id:{}", self.transport))?;
        request(&mut s, name)?;
        s.set_read_timeout((!streaming).then_some(Duration::from_secs(120)))?;
        Ok(s)
    }

    pub fn stop_mirror(&self) {
        self.mirror.lock().unwrap().take();
    }
    pub fn mirroring(&self) -> bool {
        self.window().is_some()
    }

    fn window(&self) -> Option<HWND> {
        self.mirror
            .lock()
            .unwrap()
            .as_mut()
            .and_then(|p| match p.0.try_wait() {
                Ok(None) => mirror_window(p.0.id()),
                _ => None,
            })
    }

    pub fn focus_mirror(&self) -> bool {
        let Some(hwnd) = self.window() else {
            return false;
        };
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
        true
    }

    pub fn mirror(&self, adb: &Path, serial: &str, exe: &Path) -> Result<(), String> {
        let mut client = self
            .server
            .lock()
            .unwrap()
            .as_ref()
            .ok_or("设备连接已断开")?
            .client(exe);
        client
            .env("ADB", adb)
            .env_remove("SCRCPY_SERVER_PATH")
            .arg(format!("--serial={serial}"))
            .arg(format!("--window-title=RProbeDesk · {serial}"))
            .args(["--no-clipboard-autosync", "--no-audio"]);
        // Keep native resolution when possible. Some devices never deliver a
        // first frame at full size. Retry once with the Android client's limits.
        for (fallback, seconds) in [(false, 15), (true, 45)] {
            if !self.alive() {
                return Err("设备连接已断开".into());
            }
            if fallback {
                client.args([
                    "--force-adb-forward",
                    "--max-size=1280",
                    "--max-fps=30",
                    "--video-bit-rate=3M",
                ]);
            }
            let mut child = Process(client.spawn().map_err(err)?);
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(seconds) {
                if !self.alive() {
                    return Err("设备连接已断开".into());
                }
                if child.0.try_wait().map_err(err)?.is_some() {
                    break;
                }
                if mirror_window(child.0.id()).is_some() {
                    let server = self.server.lock().unwrap();
                    server.as_ref().ok_or("设备连接已断开")?;
                    *self.mirror.lock().unwrap() = Some(child);
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        Err("未能显示镜像窗口，请检查设备连接和 scrcpy 后重试".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn live_process_without_window_is_not_mirroring() {
        let sort = Path::new(&env::var_os("SystemRoot").unwrap()).join("System32/sort.exe");
        // Keep sort alive on an empty pipe without a console window.
        let mut child = Process(command(&sort).stdin(Stdio::piped()).spawn().unwrap());
        assert!(mirror_window(child.0.id()).is_none());
        assert!(child.0.try_wait().unwrap().is_none());
    }

    #[test]
    #[ignore = "requires an authorized device and bundled Windows tools"]
    fn mirror_on_device() {
        let serial = env::var("RPROBE_TEST_SERIAL").unwrap();
        let dir = std::path::PathBuf::from(env::var_os("RPROBE_TEST_TOOLS").unwrap());
        let adb = dir.join("adb.exe");
        let link = Binding::connect(&adb, &serial).unwrap();
        link.mirror(&adb, &serial, &dir.join("scrcpy.exe")).unwrap();
        assert!(link.mirroring());
        assert!(link.focus_mirror());
        link.stop_mirror();
        assert!(!link.mirroring());
    }

    #[test]
    fn a_rejected_transport_cannot_fall_back_to_another_device() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut fake, _) = listener.accept().unwrap();
        fake.write_all(b"FAIL0007offline").unwrap();
        let response = request(&mut client, "host:transport-id:103");
        assert_eq!(response.unwrap_err().to_string(), "offline");
        assert_eq!(read_string(&mut fake).unwrap(), "host:transport-id:103");
    }
}
