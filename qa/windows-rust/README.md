# Windows Rust 桌面端断线与设备身份复验

`mock-device.py` 用 Python 3.8 及以上版本的标准库模拟一台开启 ADB TCP 调试的 Android 设备。它只监听 `127.0.0.1`，为指定的查询返回模拟数据，不执行收到的 Shell 命令。以下步骤适用于项目根目录下的 PowerShell。

## 启动模拟设备

在第一个窗口运行下列命令。端口被占用时可换成其他空闲端口，后续步骤需始终使用同一端口。省略 `--port` 会自动分配并打印端口。

```powershell
python qa/windows-rust/mock-device.py --port 65001 --serial RPDTEST01
```

在第二个窗口启动带 `tools/scrcpy/adb.exe` 的 Windows 1.4.0 测试分发包。先退出其他 RProbeDesk 实例，避免单实例机制唤回日常使用的窗口。下面的示例为本次验收创建独立配置和 ADB 密钥目录，请将 `$exe` 改为测试包路径。

```powershell
$exe = 'C:\QA\RProbeDesk\RProbeDesk.exe'
$qa = Join-Path $env:TEMP ("RProbeDesk-QA-" + [guid]::NewGuid())
$env:RPROBEDESK_PROFILE = Join-Path $qa 'profile'
$env:ANDROID_SDK_HOME = $qa
$env:ANDROID_USER_HOME = Join-Path $qa '.android'
New-Item -ItemType Directory -Path $env:RPROBEDESK_PROFILE,$env:ANDROID_USER_HOME -Force | Out-Null
& $exe
```

在「设备」中添加并连接 `127.0.0.1:65001`，配对码留空。确认面板显示 `Atlas QA` 和 Android 14，打开 Shell 运行 `getprop ro.serialno`，应返回 `RPDTEST01`。模拟器还提供面板采样、设备参数、应用列表、目录和一批 logcat 样例。

## 验收断线与设备替换

1. 保持桌面端连接，在第一个窗口按 `Ctrl+C` 中断模拟设备。目标应进入离线或重连状态，旧会话的命令应失效。
2. 立即重新执行原命令，端口和 `--serial` 都保持不变。重连成功后再次读取 `getprop ro.serialno`，应仍为 `RPDTEST01`。
3. 再次按 `Ctrl+C`，立即以同一端口和不同序列号启动模拟设备。此次型号、Android 版本和地址均未改变，只有设备标识不同。

```powershell
python qa/windows-rust/mock-device.py --port 65001 --serial RPDTEST02
```

4. 检查客户端没有自动接管 `RPDTEST02`，也没有在新设备上重放旧命令。手动选择原记录连接时应提示身份变化。取消核对后，原记录的已验证标识应保留。恢复 `RPDTEST01` 后可再连接原记录。
5. 退出测试客户端，按 `Ctrl+C` 停止模拟设备，关闭测试 PowerShell 窗口。

本模拟器仅覆盖明文 ADB 连接及短命令的 Shell V2 交互。TLS 配对、密钥校验、文件传输、截图、镜像和真实设备权限需另行复验。
