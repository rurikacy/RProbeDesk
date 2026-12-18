use crate::Reading;
use serde_json::{json, Value};

pub fn metrics(r: &Reading, previous: &[i64]) -> Value {
    let memory = r
        .memory
        .zip(r.available)
        .filter(|&(total, available)| total > 0 && (0..=total).contains(&available));
    let disk = r
        .disk_total
        .zip(r.disk_used)
        .filter(|&(total, used)| total > 0 && (0..=total).contains(&used));
    let battery = r
        .scale
        .zip(r.level)
        .filter(|&(scale, level)| scale > 0 && (0..=scale).contains(&level))
        .map(|(scale, level)| 100 * i64::from(level) / i64::from(scale));
    let cpu = r.cpu_percent(previous);
    let cpu_source = match (r.cpu.is_empty(), cpu.is_some()) {
        (true, true) => "dumpsys cpuinfo",
        (true, false) => "整机 CPU 不可读",
        (false, true) => "/proc/stat",
        (false, false) => "/proc/stat · 建立基线",
    };
    let state = match r.status {
        Some(2) => " · 充电中",
        Some(3) => " · 放电中",
        Some(4) => " · 未充电",
        Some(5) => " · 已充满",
        _ => "",
    };
    let gb = |v: i64| v as f64 * 1024.0 / 1e9;
    let gib = |v: i64| v as f64 / 1048576.0;
    json!({
        "cpu":cpu,"cpuSource":cpu_source,"load":r.load,"cores":r.cores,"gpu":r.gpu,
        "memory":memory.map(|(t,a)| 100.0*(t-a) as f64 / t as f64),
        "memoryText":memory.map(|(t,a)| format!("{:.1} / {:.1} GB",gb(t-a),gb(t))),
        "disk":r.disk,"diskText":disk.map(|(t,u)| format!("{:.1} / {:.1} GiB",gib(u),gib(t))),
        "battery":battery,"batteryText":battery.map(|b|format!("{b}%{state}")),
        "temperature":r.temperature.map(|t|f64::from(t)/10.0),"testBattery":r.test_battery
    })
}

pub fn details(output: &str) -> Value {
    let mut sections = json!({});
    for (group, key, value) in crate::probe::details(output) {
        match (group, key) {
            ("", "是否开启 MAC 随机化") => {
                sections["Wi-Fi 链路"]["MAC 随机化"] = json!(value)
            }
            ("", "是否允许降级更新应用") => {
                sections["内核与安全"]["降级更新应用"] = json!(value)
            }
            ("", _) => {}
            _ => sections[group][key] = json!(value),
        }
    }
    sections
}

// Null means a details request. The first metrics sample supplies an empty baseline.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_MobileDevice_panelJson(
    mut env: jni::JNIEnv,
    _: jni::objects::JObject,
    text: jni::objects::JString,
    previous: jni::objects::JLongArray,
) -> jni::sys::jstring {
    let result = (|| -> jni::errors::Result<_> {
        let input: String = env.get_string(&text)?.into();
        let output = if previous.is_null() {
            details(&input)
        } else {
            let reading = Reading::parse(&input);
            let mut counters = [0; 8];
            let size = env.get_array_length(&previous)?.clamp(0, 8) as usize;
            env.get_long_array_region(&previous, 0, &mut counters[..size])?;
            let mut value = metrics(&reading, &counters[..size]);
            value["ticks"] = json!(reading.cpu);
            value
        };
        Ok(env.new_string(output.to_string())?.into_raw())
    })();
    match result {
        Ok(value) => value,
        Err(error) => {
            if matches!(env.exception_check(), Ok(false)) {
                let _ = env.throw_new("java/lang/IllegalStateException", error.to_string());
            }
            std::ptr::null_mut()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_use_deltas_and_keep_missing_values_null() {
        let r = Reading::parse(
            "cpu 4 0 3 1\nMemTotal: 1024 kB\nMemAvailable: 512 kB\nlevel: 3\nscale: 4",
        );
        let values = metrics(&r, &[3, 0, 3, 0]);
        assert_eq!(values["cpu"], 50.);
        assert_eq!(values["memory"], 50.);
        assert_eq!(values["battery"], 75);
        assert!(values["gpu"].is_null());
    }
}
