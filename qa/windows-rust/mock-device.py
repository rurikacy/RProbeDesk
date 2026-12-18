"""Loopback-only ADB fixture. Incoming shell commands are data, never executed."""

import argparse
import base64
import math
from pathlib import Path
import re
import shlex
import socketserver
import struct
import time


# Two small synthetic 48px PNGs and the project's mdpi icon. The real helper
# renders every package at this size and uses unwrapped base64 for both fields.
APPS = {
    "com.android.settings": ("设置", "iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAABGUlEQVR4nO3WUQ6CMBCEYS7nLbyIp9dHg2lhdmZ2t0Q28c3S/6Ng3LZ7vvN4vt7Ip7tzN2j0chg1vA3iDi+DZIenQqrjrYiueAuiO15CdEdLCHWz2ZQhHHfMHQ8DXEeeAYAQTCQLYHD2+FEE8g4oJyQDZnHoHF2DBih33zXSKURfps54C8AFYfdNj1e+G0Y4ARlrLIDfjdi7iaxDUWHA2Tgevci1bsANqAYgEWz80V4WABqTsaYUMIuKfDcMuPxfib/7M5c1EiCCmG0eCVUAw3j1FJATQtfTABYRBSLrqXjl14gBMJ9TgAuRAYDiHQDkHUgFOB+l0kdnVQQVvwpCiu9GWOK7ENb4SkhaeDakLNwNaQsfzSWju+cD0pFo2QZX5cUAAAAASUVORK5CYII="),
    "com.android.launcher3": ("桌面", "iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAA0ElEQVR4nO3WQQqDQBBEUQ+To+YWOaxZBQmIjNO/q9qhC2Yp/ocwuG29Y6/Pex857s6/jUaXw0TDbRA6XAbJDk+FqONRhCseQbjjQwh3dAjhjg0j3KEhAPnC36QIOp5GWOJliMx4EmGLT0Wo4ikECpgdBnDEowhXfBQRAtCTArLWX6ABqwDIZxrwCAB9lSoA4X+hBtCAuwgn4DR+CcDsjaQ8l/FLACojhuKXAFRE3IqvhpiKr4IIxbsRSLwLgcYrIWnh2RBZOA2xhZ/tkdHufQEl9brRwR1a2AAAAABJRU5ErkJggg=="),
    "dev.rprobedesk.qa": ("RProbeDesk QA", base64.b64encode(
        (Path(__file__).resolve().parents[2] / "app/src/androidMain/res/mipmap-mdpi/ic_rprobedesk.png").read_bytes()
    ).decode()),
}


def catalog_upload(packet):
    """Only accept a single small SEND / DATA / DONE transfer, entirely in memory."""
    if len(packet) < 8:
        return None
    name_end = 8 + struct.unpack_from("<I", packet, 4)[0]
    if len(packet) < name_end + 8:
        return None
    end = name_end + 8 + struct.unpack_from("<I", packet, name_end + 4)[0]
    if len(packet) < end + 8:
        return None
    name = packet[8:name_end].decode("ascii", "replace")
    if (packet[:4] != b"SEND" or packet[name_end:name_end+4] != b"DATA"
            or packet[name_end+8:name_end+10] != b"PK" or packet[end:end+4] != b"DONE"
            or not re.fullmatch(r"/data/local/tmp/rpd-catalog-[a-f0-9-]+\.jar,33152", name)):
        raise ValueError("unexpected fixture upload")
    return name.split(",")[0]


def output(script, serial):
    if "printf 'model='" in script and "getprop ro.product.model" in script:
        return (
            "model=Atlas QA\nrelease=14\nuser=0\nsdk=34\nabi=arm64-v8a,armeabi-v7a\n"
            "brand=RProbeDesk\nsoc=Test A1\nboard=arm64\npatch=2026-10-01\n"
            f"size=1920x1080\ndensity=360\nmac=wlan0  02:00:00:00:00:00\nserial={serial}\nandroidId=null\n"
        )
    if "printf" in script and "getprop ro.product.model" in script:
        return (
            "型号=Atlas QA\nAndroid=14\nAndroid 用户=0\nSDK=34\nABI=arm64-v8a,armeabi-v7a\n"
            "制造商=RProbeDesk\nSoC=Test A1\n硬件平台=arm64\n安全补丁=2026-10-01\n"
            "分辨率=1920x1080\n显示密度 (dpi)=360\n产品代号=atlas\n构建编号=UP1A.231005.001\n"
            f"构建类型=user\nMAC=wlan0  02:00:00:00:00:00\nserial={serial}\nandroidId=null\n"
        )
    if "echo @wifi" in script:
        return (
            "@wifi\nWifiInfo: SSID: Fixture, Net ID: 1, RSSI: -58\n"
            "@profiles\n1 macRandomizationSetting: 1\n"
            "@props\n[ro.product.model]: [Atlas QA]\n[ro.debuggable]: [0]\n"
            "@global\nairplane_mode_on=0\n@secure\nandroid_id=•••\n"
            "@features\nfeature:android.hardware.wifi\n@systemInfo\nKernel=6.1.0\nSELinux=Enforcing\n"
        )
    if "cat /proc/meminfo" in script:
        now = time.monotonic()
        return (
            f"cpu {int(100*now + 70*math.sin(now/3))} 0 12345 {int(240*now)}\n"
            f"MemTotal: 8000000 kB\nMemAvailable: {int(2850000 + 200000*math.cos(now/5))} kB\n"
            "level: 67\nscale: 100\nstatus: 3\ntemperature: 274\n"
            f"load={2 + math.sin(now/3):.2f}\ncores=4\ngpu={30 + 13*math.sin(now/4):.1f}%\n"
            "disk=39%\ndiskTotalKiB=125829120\ndiskUsedKiB=47710208\n"
        )
    if "get-current-user" in script:
        return "0\n"
    if "pm list packages" in script:
        apps = list(APPS)
        if "-d " in script:
            return ""
        return "".join(f"package:{app} versionCode:5\n" for app in (apps[:2] if "-s " in script else apps))
    if "query-activities" in script:
        return "dev.rprobedesk.qa/.MainActivity\n"
    if "find . -maxdepth" in script:
        files = b"drwxrwxr-x 4096 1780000000\nDownload\0-rw-rw-r-- 1643 1780000000\nQA.txt\0"
        return base64.b64encode(files).decode()
    if script.startswith("logcat"):
        return "".join(
            f"12-15 15:23:{i:02}.829  1452  4421 {level} TestApp : {serial} event {i}\n"
            for i, level in enumerate("VDIWEDIWDIVWE")
        )
    if script.startswith("echo "):
        return script[5:] + "\n"
    return {
        "id": "uid=2000(shell) gid=2000(shell)\n",
        "getprop ro.product.model": "Atlas QA\n",
        "getprop ro.serialno": serial + "\n",
    }.get(script)


HEADER = struct.Struct("<4s5I")
BANNER = b"device::ro.product.name=Fixture;ro.product.model=Atlas;features=shell_v2,cmd;\0"
EOF = b"\x04\0\0\0\0"


class Fixture(socketserver.StreamRequestHandler):
    def send(self, cmd, local, remote, data=b""):
        magic = int.from_bytes(cmd, "little") ^ 0xffffffff
        self.wfile.write(HEADER.pack(cmd, local, remote, len(data), sum(data), magic) + data)

    def handle(self):
        streams = {}
        uploads = set()
        catalogs = set()
        try:
            while len(header := self.rfile.read(HEADER.size)) == HEADER.size:
                cmd, remote, local, size, _, _ = HEADER.unpack(header)
                if size > 1048576:
                    return
                data = self.rfile.read(size)
                if cmd == b"CNXN":
                    self.send(b"CNXN", 0x01000001, 1048576, BANNER)
                elif cmd == b"OPEN":
                    if data.rstrip(b"\0") == b"sync:":
                        uploads.add(remote)
                    elif not data.startswith(b"shell,v2,"):
                        self.send(b"CLSE", 0, remote)
                        continue
                    streams[remote] = bytearray()
                    self.send(b"OKAY", remote + 777, remote)
                elif cmd == b"CLSE":
                    streams.pop(remote, None)
                    uploads.discard(remote)
                    self.send(b"CLSE", local, remote)
                elif cmd == b"WRTE" and remote in streams:
                    self.send(b"OKAY", local, remote)
                    packet = streams[remote]
                    packet.extend(data)
                    if len(packet) > 32768 + 10:
                        return
                    if remote in uploads:
                        path = catalog_upload(packet)
                        if path:
                            catalogs.add(path)
                            self.send(b"WRTE", local, remote, b"OKAY\0\0\0\0")
                            streams.pop(remote)
                        continue
                    # The app's short probe scripts use a single shell-v2 stdin frame.
                    if len(packet) >= 10 and packet.endswith(EOF):
                        script = packet[5:-5].decode("utf8", "replace").strip()
                        checked = script.startswith("(\n") and "\n)\nrpd_status=$?\n" in script
                        if checked:
                            script = script[2:].rsplit("\n)\nrpd_status=$?\n", 1)[0]
                        value = output(script, self.server.serial)
                        helper = "dev.rprobedesk.catalog.AppCatalog 0"
                        if helper in script and any(f"CLASSPATH={p} " in script for p in catalogs):
                            names = shlex.split(script.split(helper, 1)[1]) or APPS
                            value = "".join(
                                f"{pkg}\t{base64.b64encode(label.encode()).decode()}\t{icon}\n"
                                for pkg, (label, icon) in APPS.items() if pkg in names
                            )
                        elif script.startswith("rm -f ") and script[6:] in catalogs:
                            catalogs.remove(script[6:])
                            value = ""
                        if checked and value is not None:
                            value += "\n__RPD_STATUS__0\n"
                        body = (value if value is not None else "Unsupported fixture command\n").encode()
                        reply = struct.pack("<BI", 1 if value is not None else 2, len(body)) + body
                        if not script.startswith("logcat"):
                            reply += struct.pack("<BIB", 3, 1, int(value is None))
                        self.send(b"WRTE", local, remote, reply)
        except (ConnectionError, ValueError):
            pass


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=0, help="loopback TCP port, 0 picks a free port")
    parser.add_argument("--serial", default="RPDTEST01", help="mock ro.serialno")
    args = parser.parse_args()
    if not 0 <= args.port <= 65535:
        parser.error("--port must be between 0 and 65535")
    if not re.fullmatch(r"[A-Za-z0-9._-]{4,128}", args.serial):
        parser.error("--serial must contain 4–128 letters, digits, dots, underscores or hyphens")
    if not args.serial.strip("0") or args.serial.lower() in {"null", "none", "unknown", "0123456789abcdef", "9774d56d682e549c"}:
        parser.error("--serial is ignored by RProbeDesk. Use a distinct mock serial.")
    with socketserver.ThreadingTCPServer(("127.0.0.1", args.port), Fixture) as server:
        server.daemon_threads = True
        server.serial = args.serial
        print(f"Atlas QA {args.serial} on 127.0.0.1:{server.server_address[1]}", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
