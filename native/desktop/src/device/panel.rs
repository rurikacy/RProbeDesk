use super::Session;
pub(super) use rprobe_core::probe::Probe;
use rprobe_core::probe::DETAILS;
use rprobe_core::Reading;
use serde_json::{json, Value};

const PROBE: &str = r#"
printf '型号='; getprop ro.product.model
printf 'Android='; getprop ro.build.version.release
printf 'SDK='; getprop ro.build.version.sdk
printf 'ABI='; getprop ro.product.cpu.abilist
printf '制造商='; getprop ro.product.manufacturer
printf 'SoC='; getprop ro.soc.model
printf '硬件平台='; getprop ro.board.platform
printf '安全补丁='; getprop ro.build.version.security_patch
printf '产品代号='; getprop ro.product.device
printf '构建编号='; getprop ro.build.display.id
printf '构建类型='; getprop ro.build.type
printf '构建指纹='; getprop ro.build.fingerprint
printf '启动验证状态='; getprop ro.boot.verifiedbootstate
printf '加密状态='; getprop ro.crypto.state
printf '系统调试标志='; getprop ro.debuggable
wm size 2>/dev/null | awk '/size:/{v=$NF} END{print "分辨率=" v}'
wm density 2>/dev/null | awk '/density:/{v=$NF} END{print "显示密度 (dpi)=" v}'
ip -o link show up 2>/dev/null | awk '/link\/ether/{sub(":$", "", $2); for(i=1;i<NF;i++) if($i=="link/ether") print "MAC=" $2 "  " $(i+1)}'
printf 'Android 用户='; am get-current-user 2>/dev/null || cmd activity get-current-user 2>/dev/null
"#;
const IDENTIFIERS: &str = r#"
printf 'serial='; getprop ro.serialno
printf 'androidId='; settings --user current get secure android_id 2>/dev/null
true
"#;

const METRICS: &str = r#"
cat /proc/meminfo 2>/dev/null
head -n 1 /proc/stat 2>/dev/null || dumpsys cpuinfo 2>/dev/null | tail -n 3
dumpsys battery 2>/dev/null
[ ! -d /sys/class/power_supply/test_battery ] || echo batterySource=test_battery
cat /proc/loadavg 2>/dev/null | awk '{print "load=" $1}'
getconf _NPROCESSORS_ONLN 2>/dev/null | awk '{print "cores=" $1}'
df -k /data 2>/dev/null | awk 'NF>=5 && $(NF-1) ~ /^[0-9]+%$/ {print "disk=" $(NF-1); print "diskTotalKiB=" $(NF-4); print "diskUsedKiB=" $(NF-3)}'
for node in /sys/class/kgsl/kgsl-3d0/gpu_busy_percentage /sys/class/devfreq/*gpu*/device/utilisation /sys/class/devfreq/*gpu*/load; do
    [ -r "$node" ] || continue
    read -r usage < "$node" || continue
    echo "gpu=$usage"
    break
done
true
"#;

impl Session {
    pub(super) fn probe(&self) -> Result<Probe, String> {
        let mut command = PROBE.to_owned();
        if self.0.tls.is_none() {
            command.push_str(IDENTIFIERS);
        }
        let mut probe = Probe::parse(&self.shell(&command)?)?;
        probe
            .facts
            .insert("IP".into(), self.0.addr.ip().to_string());
        Ok(probe)
    }

    pub(super) fn panel(&self) -> Result<Value, String> {
        let sample = Reading::parse(&self.shell(METRICS)?);
        let mut state = self.0.ticks.lock().unwrap();
        let mut result = metrics(&sample, &state);
        *state = sample.cpu;
        result["facts"] = json!(self.0.probe.get().unwrap().facts);
        Ok(result)
    }

    pub(super) fn details(&self) -> Result<Value, String> {
        Ok(details(&self.shell(DETAILS)?))
    }
}

fn metrics(r: &Reading, previous: &[i64]) -> Value {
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

fn details(output: &str) -> Value {
    let mut sections = json!({});
    for (group, key, value) in rprobe_core::probe::details(output) {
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
