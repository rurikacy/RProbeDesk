use super::{err, protocol::Channel, Session};
use rprobe_core::Capture;
use serde_json::{json, Value};
use std::{
    sync::{Arc, Mutex},
    thread,
};

#[derive(Default)]
pub(super) struct Logs {
    pipe: Option<Arc<Channel>>,
    capture: Capture,
    error: Option<String>,
}

fn command(data: &Value) -> Result<String, String> {
    let mut command = "logcat -v threadtime -T 100".to_string();
    if let Some(buffers) = data["buffers"].as_array() {
        for buffer in buffers {
            let name = buffer.as_str().unwrap_or_default();
            if !matches!(
                name,
                "main" | "system" | "radio" | "events" | "crash" | "kernel" | "all" | "default"
            ) {
                return Err("日志缓冲区无效".into());
            }
            command.push_str(" -b ");
            command.push_str(name);
        }
    }
    Ok(command)
}

impl Logs {
    pub fn stop(&mut self) {
        if let Some(pipe) = self.pipe.take() {
            pipe.cancel();
            self.capture.finish();
        }
    }

    pub fn page(&self, after: u64) -> Value {
        let (cursor, lines) = self.capture.rows_since(after);
        let rows = lines
            .map(|(text, f)| {
                let (level, tag, pid) = if f[0] > 0 {
                    // Only ASCII characters precede the tag. Its end is a UTF-16 offset.
                    let tag = text[f[3] as usize..]
                        .split(':')
                        .next()
                        .unwrap_or_default()
                        .trim();
                    (
                        (f[0] as u8 as char).to_string(),
                        tag,
                        &text[f[1] as usize..f[2] as usize],
                    )
                } else {
                    (String::new(), "", "")
                };
                json!({"text":text,"level":level,"tag":tag,"pid":pid})
            })
            .collect::<Vec<_>>();
        json!({"rows":rows,"after":cursor,"running":self.pipe.is_some(),"error":self.error})
    }
}

impl Session {
    pub(super) fn start_logs(&self, data: &Value) -> Result<Value, String> {
        let command = command(data)?;
        let pipe = Arc::new(self.open("shell,v2,raw:sh -s", true)?);
        let state = Arc::new(Mutex::new(Logs {
            pipe: Some(pipe.clone()),
            ..Logs::default()
        }));
        let mut current = self.0.logs.lock().unwrap();
        if !self.alive() {
            return Err("设备会话已关闭".into());
        }
        current.lock().unwrap().stop();
        let next = state.clone();
        thread::Builder::new()
            .name("logcat".into())
            .spawn(move || {
                let result = pipe.execute(&command, |bytes| {
                    let mut logs = next.lock().unwrap();
                    if logs.pipe.is_some() {
                        logs.capture.append(bytes);
                    }
                    Ok(())
                });
                let mut logs = next.lock().unwrap();
                if logs.pipe.take().is_some() {
                    logs.capture.finish();
                    logs.error = match result {
                        Err(e) => Some(e.to_string()),
                        Ok((0, _)) => None,
                        Ok((code, message)) => Some(format!("logcat ({code}) {message}")),
                    };
                }
            })
            .map_err(err)?;
        *current = state;
        Ok(json!(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_are_incremental_and_preserve_non_ascii_tags() {
        let mut log = Logs::default();
        for bytes in "10-04 12:34:56.001  66  42 E 💻中文 : 消息\n"
            .as_bytes()
            .chunks(3)
        {
            log.capture.append(bytes);
        }
        let page = log.page(0);
        let item = &page["rows"][0];
        assert_eq!(item["level"], "E");
        assert_eq!(item["pid"], "66");
        assert_eq!(item["tag"], "💻中文");
        assert_eq!(log.page(page["after"].as_u64().unwrap())["rows"], json!([]));
        assert!(command(&json!({"buffers":["main; id"]})).is_err());
    }
}
