use super::{text, Result};
use serde_json::{json, Value};
use std::{io, sync::Mutex};

// A single transfer owns the temporary files. A late UI poll or cancellation
// from a previous device session must never affect a newer transfer.
struct Transfer {
    id: String,
    phase: &'static str,
    total: Option<u64>,
    done: u64,
    cancelled: bool,
}

static ACTIVE: Mutex<Option<Transfer>> = Mutex::new(None);

pub(super) fn run(data: &Value, transfer: impl FnOnce() -> Result<Value>) -> Result<Value> {
    let id = text(data, "job")?.to_owned();
    {
        let mut active = ACTIVE.lock().unwrap();
        if active.is_some() {
            return Err("请等待当前传输完成".into());
        }
        *active = Some(Transfer {
            id,
            phase: "",
            total: None,
            done: 0,
            cancelled: false,
        });
    }
    let result = transfer();
    *ACTIVE.lock().unwrap() = None;
    result
}

pub(super) fn poll(data: &Value, cancel: bool) -> Result<Value> {
    let id = text(data, "job")?;
    let mut active = ACTIVE.lock().unwrap();
    let Some(task) = active.as_mut().filter(|t| t.id == id) else {
        return Ok(Value::Null);
    };
    if task.phase.is_empty() {
        return Ok(Value::Null);
    }
    task.cancelled |= cancel;
    Ok(json!({"phase":task.phase,"done":task.done,"total":task.total,"cancelled":task.cancelled}))
}

pub(super) fn phase(phase: &'static str, total: Option<u64>) -> Result<()> {
    let mut active = ACTIVE.lock().unwrap();
    let task = active.as_mut().unwrap();
    if task.cancelled {
        return Err("已取消".into());
    }
    task.phase = phase;
    task.total = total;
    task.done = 0;
    Ok(())
}

pub(super) fn advance(bytes: u64) -> io::Result<()> {
    let mut active = ACTIVE.lock().unwrap();
    let task = active.as_mut().unwrap();
    if task.cancelled {
        return Err(io::Error::other("已取消"));
    }
    task.done += bytes;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_cancel_does_not_stop_a_new_transfer_and_cancel_cannot_commit() {
        let now = json!({"job":"new"});
        run(&now, || {
            phase("upload", Some(100))?;
            assert_eq!(poll(&json!({"job":"old"}), true)?, Value::Null);
            advance(50).unwrap();
            assert_eq!(poll(&now, false)?["done"], 50);
            assert!(run(&now, || Ok(Value::Null)).is_err());
            poll(&now, true)?;
            assert!(advance(1).is_err());
            assert!(phase("", None).is_err());
            Ok(Value::Null)
        })
        .unwrap();
        assert_eq!(poll(&now, false).unwrap(), Value::Null);
    }
}
