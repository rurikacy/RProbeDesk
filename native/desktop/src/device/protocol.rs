use super::{err, server::Binding, Session};
use rprobe_core::{runtime, sync, wireless};
use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read, Write},
    net::{Shutdown, TcpStream},
    path::Path,
    sync::Arc,
    time::SystemTime,
};

pub(super) enum Channel {
    Tcp(TcpStream),
    Tls(Arc<wireless::Device>, i64, i32),
}

impl Channel {
    pub fn open(link: &Binding, name: &str, stream: bool) -> io::Result<Self> {
        link.open(name, stream).map(Self::Tcp)
    }

    pub fn cancel(&self) {
        match self {
            Self::Tcp(s) => {
                let _ = s.shutdown(Shutdown::Both);
            }
            Self::Tls(d, id, _) => d.clone().close_stream(*id),
        }
    }

    pub fn execute(
        &self,
        script: &str,
        mut output: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<(u8, String)> {
        // Batch the short shell-v2 headers with their payload on high-latency links.
        let mut pipe = BufWriter::with_capacity(65536, self);
        let mut input = script.as_bytes().to_vec();
        input.push(b'\n');
        for chunk in input.chunks(32768) {
            pipe.write_all(&[0])?;
            pipe.write_all(&(chunk.len() as u32).to_le_bytes())?;
            pipe.write_all(chunk)?;
        }
        pipe.write_all(&[4, 0, 0, 0, 0])?;
        pipe.flush()?;
        let mut stderr = Vec::new();
        let code = frames(BufReader::with_capacity(65536, self), |kind, body| {
            if kind == 2 {
                stderr.extend_from_slice(&body[..body.len().min(65536 - stderr.len())]);
                Ok(())
            } else {
                output(body)
            }
        })?;
        Ok((code, String::from_utf8_lossy(&stderr).into_owned()))
    }

    pub fn run(&self, command: &str, limit: usize) -> io::Result<(u8, Vec<u8>, String)> {
        let mut stdout = Vec::new();
        let (code, stderr) = self.execute(command, |body| {
            if stdout.len() + body.len() > limit {
                return Err(io::Error::other("目标输出超过上限"));
            }
            stdout.extend_from_slice(body);
            Ok(())
        })?;
        Ok((code, stdout, stderr))
    }
}

fn frames(
    mut pipe: impl Read,
    mut consume: impl FnMut(i32, &[u8]) -> io::Result<()>,
) -> io::Result<u8> {
    let mut body = vec![0; 32768];
    loop {
        let mut header = [0; 5];
        pipe.read_exact(&mut header)?;
        let size = u32::from_le_bytes(header[1..].try_into().unwrap());
        let (kind, mut left) =
            rprobe_core::shell_frame((i64::from(header[0]) << 32) | i64::from(size))
                .map_err(|e| io::Error::other(e.to_string()))?;
        while left > 0 {
            let count = (left as usize).min(body.len());
            pipe.read_exact(&mut body[..count])?;
            if kind == 3 {
                return Ok(body[0]);
            }
            consume(kind, &body[..count])?;
            left -= count as i32;
        }
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Read for &Channel {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Channel::Tcp(s) => (&*s).read(buf),
            Channel::Tls(device, id, idle) => {
                let len = buf.len().min(65536);
                runtime()?
                    .block_on(device.read(*id, &mut buf[..len], *idle))
                    .map(|n| n.max(0) as usize)
            }
        }
    }
}

impl Write for &Channel {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Channel::Tcp(s) => (&*s).write(data),
            Channel::Tls(device, id, _) => {
                let len = data.len().min(65536);
                runtime()?.block_on(device.write(*id, &data[..len]))?;
                Ok(len)
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) const SHELL: &str = "shell,v2,raw:cat | sh /proc/self/fd/3 3<&0 </dev/null";

impl Session {
    pub(super) fn open(&self, service: &str, stream: bool) -> Result<Channel, String> {
        if !self.alive() {
            return Err("设备会话已关闭".into());
        }
        if let Some((_, d)) = &self.0.tls {
            let id = runtime()
                .map_err(err)?
                .block_on(d.open(service))
                .map_err(err)?;
            Ok(Channel::Tls(d.clone(), id, if stream { 0 } else { 120000 }))
        } else {
            let link = self
                .0
                .link
                .lock()
                .unwrap()
                .clone()
                .ok_or("设备会话已关闭")?;
            Channel::open(&link, service, stream).map_err(err)
        }
    }

    pub(super) fn raw(&self, script: &str) -> Result<(u8, String, String), String> {
        let (code, out, stderr) = self
            .open(SHELL, false)?
            .run(script, 16 * 1024 * 1024)
            .map_err(err)?;
        Ok((code, String::from_utf8_lossy(&out).into_owned(), stderr))
    }

    pub fn shell(&self, script: &str) -> Result<String, String> {
        let (code, out, stderr) = self.raw(script)?;
        if code != 0 {
            return Err(format!("Shell ({code}) {stderr}{out}"));
        }
        Ok(out)
    }

    pub fn push(
        &self,
        local: &Path,
        remote: &str,
        progress: &mut dyn FnMut(u64) -> io::Result<()>,
    ) -> Result<(), String> {
        let mut file = File::open(local).map_err(err)?;
        let length = file.metadata().map_err(err)?.len() as i64;
        let channel = self.open("sync:", false)?;
        let path = format!("{remote},33152"); // private regular file (0100600)
        let mut transfer = Transfer::new(&channel, &mut file, &path, progress)?;
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        sync::send(
            &mut transfer,
            path.len() as i32,
            length,
            now.as_secs() as u32,
        )
        .map_err(err)
    }

    pub fn pull(
        &self,
        remote: &str,
        local: &Path,
        progress: &mut dyn FnMut(u64) -> io::Result<()>,
    ) -> Result<(), String> {
        let channel = self.open("sync:", false)?;
        let mut file = File::create(local).map_err(err)?;
        let mut transfer = Transfer::new(&channel, &mut file, remote, progress)?;
        sync::receive(&mut transfer, remote.len() as i32).map_err(err)?;
        file.sync_all().map_err(err)
    }
}

struct Transfer<'a> {
    channel: &'a Channel,
    file: &'a mut File,
    progress: &'a mut dyn FnMut(u64) -> io::Result<()>,
    buffer: Vec<u8>,
}

impl<'a> Transfer<'a> {
    fn new(
        channel: &'a Channel,
        file: &'a mut File,
        remote: &str,
        progress: &'a mut dyn FnMut(u64) -> io::Result<()>,
    ) -> Result<Self, String> {
        if remote.contains('\0') || remote.len() > 1024 {
            return Err("ADB Sync 路径无效".into());
        }
        let mut buffer = vec![0; 65536];
        buffer[..remote.len()].copy_from_slice(remote.as_bytes());
        Ok(Self {
            channel,
            file,
            buffer,
            progress,
        })
    }
}

impl sync::Channel for Transfer<'_> {
    fn packet(&mut self, tag: [u8; 4], value: u32, payload: bool) -> sync::Result<()> {
        self.channel
            .write_all(&sync::header(tag, value).to_be_bytes())?;
        if payload {
            self.channel.write_all(&self.buffer[..value as usize])?;
        }
        Ok(())
    }

    fn reply(&mut self) -> sync::Result<([u8; 4], u32)> {
        let mut bytes = [0; 8];
        self.channel.read_exact(&mut bytes)?;
        Ok(sync::parse_header(i64::from_be_bytes(bytes)))
    }

    fn next_chunk(&mut self) -> sync::Result<i32> {
        let len = self.file.read(&mut self.buffer)?;
        if len != 0 {
            (self.progress)(len as u64)?;
        }
        Ok(if len == 0 { -1 } else { len as i32 })
    }

    fn receive(&mut self, count: u32) -> sync::Result<()> {
        let data = &mut self.buffer[..count as usize];
        self.channel.read_exact(data)?;
        self.file.write_all(data)?;
        (self.progress)(u64::from(count))?;
        Ok(())
    }

    fn failure(&mut self, count: u32) -> sync::Result<String> {
        let data = &mut self.buffer[..count as usize];
        self.channel.read_exact(data)?;
        Ok(String::from_utf8_lossy(data).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_v2_preserves_binary_stdout_stderr_and_exit_status() {
        let bytes = b"\x01\x04\0\0\0a\0\xffb\x02\x01\0\0\0E\x04\0\0\0\0\x03\x01\0\0\0\x7f";
        let mut parts = Vec::new();
        let code = frames(&bytes[..], |kind, msg| {
            parts.push((kind, msg.to_vec()));
            Ok(())
        })
        .unwrap();
        assert_eq!(code, 127);
        assert_eq!(parts, vec![(1, b"a\0\xffb".to_vec()), (2, vec![b'E'])]);
        assert!(frames(&bytes[..bytes.len() - 1], |_, _| Ok(())).is_err());
        assert!(frames(&b"\x01\x01\0\x10\0"[..], |_, _| Ok(())).is_err());
    }
}
