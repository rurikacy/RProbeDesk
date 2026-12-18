use super::Session;
use rprobe_core::panel::{details, metrics};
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
