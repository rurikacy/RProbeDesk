# 发布记录 / Changelog

## v1.5.1 · 2026-12-24

### 中文

- **Android 虚拟键盘**。连接目标设备后，从「日志」右侧打开「虚拟键盘」，横屏使用键盘和触摸板，支持点击、拖动和滚动。优化了慢启动设备的连接重试和鼠标响应。目标系统需支持 UHID。
- **全量日志导出**。在「开始采集」左侧点「导出全量日志」，即可保存目标设备当前所有可读的 logcat 缓冲区，无需提前采集。成功后会覆盖目标设备上的 `/sdcard/Download/logcat_full.txt`。分享前请检查敏感信息。
- **Windows 镜像修复**。面板和快捷操作都会等待 scrcpy 窗口出现，再显示「关闭镜像」。启动超时会使用兼容参数重试，已有窗口会被唤回。
- **Windows 安装与更新**。改用 x64 EXE 安装包。新版在设置中确认更新后会下载、校验并安装，再自动重启。

**升级提示**

- Windows 旧版 MSI 用户请先备份 `%LOCALAPPDATA%\RProbeDesk`，从托盘退出并卸载旧版，再手动运行 `RProbeDesk-1.5.1-windows-x64.exe`。需要 WebView2 Runtime。
- Android 11 及以上只需下载 `RProbeDesk-1.5.1-android.apk`（版本码 30）。通用包包含 arm64-v8a、armeabi-v7a、x86_64 和 x86，可覆盖安装同签名的 1.4.1。

### English

- **Android virtual keyboard**. Open the keyboard next to Logs to control a connected device in landscape mode. The touchpad supports clicks, dragging and scrolling. Connection retries now accommodate slower targets, and pointer motion is more responsive. The target must support UHID.
- **Full log export**. Select **Export all logs** beside **Start capture** to save all currently readable logcat buffers without starting a capture. A successful export replaces `/sdcard/Download/logcat_full.txt` on the target. Review the file for sensitive data before sharing.
- **Windows mirroring**. Both launch buttons now wait for the scrcpy window, retry with compatible settings on timeout and bring an existing window to the front.
- **Windows setup and updates**. Windows now ships as an x64 EXE. Once you confirm a future update in Settings, the app downloads and verifies the installer, installs the update and restarts.

**Upgrading**

- Windows MSI users should back up `%LOCALAPPDATA%\RProbeDesk`, quit from the tray, uninstall the MSI and run the EXE manually. WebView2 Runtime is required.
- Android 11 and later use one universal APK (version code 30) for arm64-v8a, armeabi-v7a, x86_64 and x86. It can update 1.4.1 signed with the same certificate in place.

## v1.4.1 · 2026-12-18

### 中文

- Windows x64 MSI 和 Android APK 同步更新至 1.4.1。Android 通用包和四个分架构包的版本码为 29。
- Android 与 Windows 共用 Tauri 2 工作台。Windows 使用 Microsoft Edge WebView2，Android 使用系统 WebView。两端共用 Rust 核心处理设备身份核对、面板读数和日志。Kotlin 继续接入 Android 无线调试、镜像和系统文件选择器。
- Android 窄屏采用底部导航，宽屏保留侧栏。布局会为系统栏、屏幕缺口和软键盘留出空间。在文件页可用系统返回键回到上一个目录。
- Android 可同时保持多台设备的连接。切换时停止原工作区任务、日志采集和镜像，切回时复用仍然有效的连接。可从顶栏取消连接尝试。应用退到后台时暂停重连，返回前台后继续核对设备身份。
- Android 的 Shell 页会在长命令执行期间更新输出。点「停止」可取消当前命令，最近收到的输出仍可查看和复制。
- 日志页支持暂停显示、清屏和导出当前保留的筛选结果。在 Android 上，前台切页时保持采集，应用进入后台时停止采集，返回后可手动重新开始。

### English

- The Windows x64 MSI and Android APKs now ship as 1.4.1. The universal Android APK and four single-ABI packages use version code 29.
- Android and Windows share the Tauri 2 workbench, running in Android System WebView and Microsoft Edge WebView2 respectively. Both use Rust for device identity checks, Dashboard readings and log processing. Kotlin integrates Android wireless debugging, screen mirroring and system document pickers.
- Android uses bottom navigation on narrow screens and a sidebar on wider displays. The layout accounts for system bars, display cutouts and the on-screen keyboard. In Files, the Android Back button returns to the previous folder.
- Android keeps multiple devices connected. Switching stops tasks, logging and mirroring on the previous device. Switching back reuses its connection if still active. The top bar lets you cancel a connection attempt. Automatic reconnection pauses in the background and resumes identity checks when the app returns to the foreground.
- On Android, Shell displays output as it arrives. Select **Stop** to cancel a long-running command. You can still view and copy the latest output.
- In Logs, pause the display, clear the view or export matching entries still in the buffer. On Android, capture continues across page changes while the app is in the foreground. Capture stops in the background and can be restarted manually.

[发布说明与下载 / Release notes and downloads](https://github.com/rurikacy/RProbeDesk/releases/tag/v1.4.1) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.1/SHA256SUMS.txt)

## v1.4.0 · 2026-12-18

### 中文

- Windows 桌面端改用 Rust 和 Tauri 2，界面由 Microsoft Edge WebView2 显示。从 1.3.0 升级时沿用安装目录、设备资料、Shell 收藏和设置。
- Windows 和 Android 共用 Rust 核心解析设备参数、核对设备身份。Android 通过 JNI 调用 Rust 处理面板统计与采样调度、应用和文件列表、APK 清单。Kotlin 继续负责平台适配、Compose 界面和协程编排。
- 面板在前台且获得焦点时每 0.5 秒采样一次，切换工作区或窗口失焦后仍每 2.5 秒采样一次，隐藏窗口时暂停采样。每条曲线按最近两分钟内各自的最小值与最大值缩放。
- 工作台采用中性深浅配色，Windows 标题栏跟随应用主题。左侧菜单用紫色细边框标出当前页面。设置页显示产品图标，宽屏双栏、窄屏单栏。
- 拖动设备或 Shell 收藏时，其他卡片会自动让位。收藏标题支持多行，与指令预览同字号，用紫色和略重的字形区分。切页和面板更新加入短动效。
- 应用列表分批读取设备上的应用名称与图标，切换页面时保留已加载的图标。日志区始终使用深色背景，按日志等级区分颜色。
- Android 通用 APK 和四个分架构包的版本码均为 27，沿用 1.3.0 签名。已在 Android 模拟器上验证从 1.3.0 覆盖升级。[Windows 模拟设备测试](qa/windows-rust/README.md)验证了同一地址断线后的自动重连，以及设备标识变化时拒绝重连。上述测试均使用模拟环境。

### English

- The Windows app now uses Rust, Tauri 2 and Microsoft Edge WebView2. Upgrades from 1.3.0 preserve the installation directory, device records, Shell favorites and settings.
- Windows and Android share a Rust core for parsing device properties and verifying identity. Android calls Rust through JNI to compute Dashboard metrics, schedule sampling, process app and file lists and parse APK manifests. Kotlin handles platform integration, the Compose UI and coroutine coordination.
- The Dashboard samples every 0.5 seconds while in focus and every 2.5 seconds on other pages or when the window loses focus. Hiding the window pauses sampling. Each chart scales independently to its minimum and maximum over the last two minutes.
- The Windows title bar follows the app theme. A thin purple outline marks the active sidebar item. Settings shows the product icon and switches from two columns to one on narrow screens.
- Device cards and Shell favorites move aside during drag-and-drop. Favorite titles wrap and use the same size as command previews, with purple text and a slightly heavier weight. Page changes and Dashboard updates use short transitions.
- The app list loads names and icons from the device in batches and keeps them across page changes. Logs use a dark background in both themes and distinguish severity levels by color.
- The universal Android APK and four single-ABI builds use version code 27 and the 1.3.0 signing identity. An Android emulator test verified the in-place upgrade from 1.3.0. [Windows tests with simulated devices](qa/windows-rust/README.md) verified automatic reconnection at the same address and rejection when the device identity changed.

[发布说明与下载 / Release notes and downloads](https://github.com/rurikacy/RProbeDesk/releases/tag/v1.4.0) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.0/SHA256SUMS.txt)

## v1.3.0 · 2026-11-28

### 中文

- 工作台采用统一的深浅主题。Windows 使用紧凑侧栏和分栏布局，Android 为窄屏保留触控导航。两端均使用新版应用图标。
- 面板在设备连接期间保留最近 60 秒的 CPU、系统负载、GPU 和内存采样，切换页面后可以继续查看曲线。设备未提供的读数标为不可用。
- 文件页在宽屏下双列显示，可从常用目录或最近目录直接跳转。应用页将 APK 下载、传输和安装进度移至标题下方。
- Shell 支持回选最近运行的命令。日志按等级显示整行底色，跟随最新记录时仍可随时暂停阅读。设备管理与设置也采用新的工作台布局。

### English

- The workbench now has coordinated dark and light themes, a compact Windows sidebar, adaptive panels, and touch navigation on Android. Both platforms use the new app icon.
- The Dashboard keeps the last 60 seconds of CPU, system load, GPU, and memory readings while connected, including time spent on other pages. Unavailable readings are labeled.
- Files uses two columns on wide screens and offers shortcuts to common and recently visited folders. Apps displays APK download, transfer, and installation progress below the page header.
- Shell can recall recent commands. Logs uses full-row colors by severity and supports pausing while following live output. Devices and Settings share the updated workbench layout.

[发布说明与下载 / Release notes and downloads](https://github.com/rurikacy/RProbeDesk/releases/tag/v1.3.0) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.3.0/SHA256SUMS.txt)

## v1.2.2 · 2026-11-27

Windows x64 提供自包含 MSI，Android 11 及以上提供通用 APK 和四种 ABI 包。Android 版本码为 25，可覆盖升级正式版 1.2.1。

[发布说明与下载 / Release notes and downloads](https://github.com/rurikacy/RProbeDesk/releases/tag/v1.2.2) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.2.2/SHA256SUMS.txt)

### 重连与探活 / Recovery and health checks

- 无线调试旧端口连续超时后，重新发现候选端点。每次重连都核对已保存的设备身份和 TLS 公钥指纹。
- Reader Pump 终止时保留首个错误原因。失效连接按原因重连或停止，单项任务取消或通道暂满时，其他任务可继续使用连接。
- Windows 在原有 6 个控制线程中为探活预留 2 个。已请求的日志意外中断时会唤醒探活，缩短 adbd 重启后的日志恢复等待。
- 新增动态端口、Reader Pump、慢拨号和日志恢复回归测试，以及桌面构建、Android 编译的 CI 检查。[故障注入与传输对照](docs/architecture-1.2.3.md#发布前复验)

### 设备发现、并发和日志 / Discovery, concurrency and logs

- Windows 同时合并 Rust mDNS、ADB mDNS 和专用服务中的已连接设备。Android 合并 Rust 与 NSD，可逐步显示多个地址及接口。
- Windows 为探活、普通命令、长流、设备订阅和进程管道分别预留资源。自选 ADB 会在独立回环端口实际启动并验证设备订阅，不兼容时回退到内置工具。
- 日志每次最多跨 JNI 传送 256 条、256 KiB。原生缓存按设备分配固定份额，共享工作区在后台解码并记录未读日志被淘汰的数量。
- Recovery now distinguishes local saturation, cancellation, transport loss and identity changes. Android keeps version code 25 and the existing signing certificate.
- [第三阶段实现、测量与验收 / Engineering results](docs/architecture-1.2.3.md)

### 会话、传输与安装包 / Sessions, transfers and packaging

- 每台设备使用独立会话代次。Rust 管理传输关闭、探活定时和重连退避；网络恢复可提前唤醒重连。Windows 按需启动专用回环 ADB 服务，原生 TLS 业务连接独立于镜像兼容连接。
- Logcat 按字节块解析 UTF-8、时间、PID、TID、等级和标签，按游标批量推送，保留暂停、过滤、导出和丢弃计数。文件上传和下载支持无进展超时与取消。
- Android 版本码 25。正式构建支持 R8、资源压缩、通用 APK 与四种 ABI 包。Windows MSI 随附运行时、工具、许可证和对应源码。
- Rust now owns session timers, transport generations and cancellation. Windows isolates its ADB service. Logcat streams bounded batches across JNI, and Sync cancels stalled transfers. Android supports a universal APK and four smaller ABI builds.

[架构与验收 / Architecture and validation](docs/architecture-1.2.2.md)

## v1.2.1

- Windows MSI 构建随附 ADB 36.0.0、scrcpy 3.3.4、匹配的服务端和运行库，支持在设置中指定高级工具路径。
- Windows 和 Android 通过 JNI 共享 Rust 的 Shell V2、文件 Sync、mDNS、监控数据解析和连接状态机。Android 沿用系统密钥库、前台服务和文件选择器。
- Both hosts share streaming protocol code and session health decisions. The Windows package includes its debugging and mirroring tools. [Migration and acceptance record](docs/architecture-1.2.1.md)

Android APK 版本码为 24，沿用 1.1.3 的发布签名，可覆盖升级。Windows 用户请从托盘退出后运行 MSI。

The Android APK uses version code 24 and the same release certificate as 1.1.3. On Windows, exit the running app from the system tray before upgrading.

[Windows x64 MSI](https://github.com/rurikacy/RProbeDesk/releases/download/v1.2.1/RProbeDesk-1.2.1-windows-x64.msi) · [Android APK](https://github.com/rurikacy/RProbeDesk/releases/download/v1.2.1/RProbeDesk-1.2.1-android.apk) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.2.1/SHA256SUMS.txt)

## v1.1.3

### 中文

- **Windows 安装。** 修复旧版卸载后重新安装时可能出现的 MSI 错误 2613。已验证卸载后重装和原位升级。
- **ADB 连接。** 探活失败后先重试，连续失败才关闭会话，断线提示显示最后一次错误。
- **Shell 收藏。** 使用紧凑列表和分组配色。本地文件与 WebDAV 会同步收藏顺序，旧同步文件仍可导入。
- **日志。** 缩小正文和行高，移除行间空隙。

本次发布 Windows x64 MSI 和 Android APK。Android APK 沿用 1.1.2 的发布证书，内部版本号为 23，可覆盖升级。

### English

- **Windows setup.** Fixed MSI error 2613 when reinstalling after an older version was uninstalled. Reinstallation and in-place upgrade were verified.
- **ADB connections.** Retry failed health checks before closing the session and show the last error.
- **Shell favorites.** Use denser rows and group colors. File and WebDAV sync preserve favorite order and accept older sync files.
- **Logs.** Use smaller text and shorter lines, with no gaps between rows.

This release includes the Windows x64 MSI and the Android APK. The APK uses the same release certificate as 1.1.2 and has version code 23, so it can be installed over the previous release.

### 下载 / Downloads

[Windows x64 MSI](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.3/RProbeDesk-1.1.3-windows-x64.msi) · [Android APK](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.3/RProbeDesk-1.1.3-android.apk) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.3/SHA256SUMS.txt)


## v1.1.2

### 中文

- **面板与镜像。** 在面板的“复制设备信息”右侧即可打开系统镜像。原镜像页已移除。连接期间，设备地址、呼吸状态点和取消按钮显示在顶栏右侧，设备列表保持原位。
- **Shell 收藏。** 收藏或编辑命令时可填写标签，按标签查看并在组内排序。Windows 上可拖动手柄、命令标题或收起时的命令预览，Android 上可长按后拖动。“运行”紧邻“详情”，展开后同一组操作中还可编辑或删除收藏。
- **应用图标与 APK 安装。** 连接设备后会在后台预取图标。启动、停止应用或刷新列表时复用当前连接的缓存，遇到新增或更新的包再补读。将单个 APK 拖入已连接设备的应用页，松开后即可核对包信息并确认安装。
- **滚动反馈。** 可上下滚动的区域新增紫色滚动条，支持点击定位和拖动。面板按下滑柄时固定定位基准，展开的参数行高度不同时拖动也能保持稳定。滚动到边缘后继续滚动会轻微回弹，启用“减少动态效果”时关闭该动效。

从 1.1.1 升级时，Windows x64 用户可从托盘退出 RProbeDesk 后运行 MSI。Android 11 及以上用户可直接覆盖安装 APK。APK 沿用上一版的发布证书，内部版本号为 22。

### English

- **Dashboard and mirroring.** Open the system mirror directly beside the button for copying device information on the Dashboard. The dedicated mirror page has been removed. While connecting, the device address, pulsing status dot and cancel button stay at the right edge of the header, keeping the device list in place.
- **Shell favorites.** Add a tag when saving or editing a command, group favorites by tag and reorder commands within a group. On Windows, drag the handle, title or collapsed command preview. On Android, press and hold to drag. Run sits beside Details, with edit and delete actions in the same group when expanded.
- **App icons and APK installation.** Icons load in the background as soon as a device connects. Starting or stopping an app and refreshing the list reuse the connection’s cache. New or updated packages are fetched individually. Drop a single APK onto the connected device’s Apps page to review the package and confirm installation.
- **Scrolling.** Purple scrollbars support click-to-jump and dragging. The Dashboard keeps a stable drag reference across parameter rows of different heights. Scrolling past either edge gives a subtle stretch and release that respects the reduced-motion setting.

To upgrade from 1.1.1, exit RProbeDesk from the Windows system tray and run the x64 MSI. On Android 11 or later, install the APK over the existing app. The APK uses the same release certificate as 1.1.1 and has version code 22.

### 下载 / Downloads

[Windows x64 MSI](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.2/RProbeDesk-1.1.2-windows-x64.msi) · [Android APK](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.2/RProbeDesk-1.1.2-android.apk) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.2/SHA256SUMS.txt)

## v1.1.1

### 中文

- **面板更容易查找设备参数。** 可搜索系统属性、设置、硬件功能和电源信息，也能查看当前 Wi-Fi 的 MAC 随机化策略及 ADB 安装时的应用降级限制。中文界面翻译了常见属性和值。每个分组都会记住展开状态，搜索后清空关键词即可回到原来的布局。
- **实时监测显示具体容量。** 等高圆环卡片同时显示占用率、已用量和总量。内存超过 1 GB 时按 GB 显示，磁盘统计对应设备的 `/data` 分区。Windows 参数区采用三列布局，单条搜索结果可占满整行，方便阅读较长的构建指纹。
- **可以在设置中检查更新。** 查看当前版本，检查 GitHub 上的新版本，并选择下载和安装。应用会先验证安装包的 SHA-256，再交给系统安装程序。
- **修复 Windows 连接与升级。** 修复本地 ADB 服务未启动时连接设备报 10061 的问题。手动运行新版 MSI 会沿用已有安装目录，并保留本机设置。

从 1.1.0 升级时，Windows x64 用户运行下方 MSI，Android 11 及以上用户可直接覆盖安装 APK。APK 使用与 1.1.0 相同的发布证书，内部版本号为 21。

### English

- **Find device parameters in the Dashboard.** Search system properties, settings, hardware features and power data. Inspect the current Wi-Fi network’s MAC randomization policy and ADB app-downgrade restrictions when the device reports them. Common names and values are translated in Chinese. Each section remembers whether it was expanded, and clearing a search restores your layout.
- **Read used and total capacity.** Equal-height ring gauges show memory and disk usage alongside used and total capacity. Memory values above 1 GB use GB. Disk figures refer to the device’s `/data` partition. On Windows, parameters use three columns, and a single search match gets the full row for long values such as build fingerprints.
- **Check for updates in Settings.** See your installed version, check GitHub for a newer release, then choose to download and install it. RProbeDesk verifies the package’s SHA-256 before opening the system installer.
- **Windows connection and upgrade fixes.** Fixed error 10061 when connecting with the local ADB server stopped. Running the MSI reuses the existing installation directory and preserves local settings.

To upgrade from 1.1.0, run the MSI on Windows x64 or install the APK over the existing app on Android 11 or later. The APK uses the same release certificate as 1.1.0 and has version code 21.

### 下载 / Downloads

[Windows x64 MSI](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.1/RProbeDesk-1.1.1-windows-x64.msi) · [Android APK](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.1/RProbeDesk-1.1.1-android.apk) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.1/SHA256SUMS.txt)

## v1.1.0

### 中文

设备多起来时，可以在「设备」页直接点「按场地」或「按 WiFi」，用彩色书签找到同一地点或网络下的设备。编辑设备的场地或 WiFi 后，它会自动进入对应分组。点「不分组」即可回到完整列表。

- **设备和 Shell 收藏排序。** Windows 拖动行左侧的六点手柄，也可以聚焦手柄后按上下方向键。Android 长按设备名称或收藏名称即可拖动。分组时只调整同组设备，搜索和筛选时只调整可见条目。顺序保存在本机，重启后保留。
- **在另一台主控上恢复设备列表。** 本地同步文件和 WebDAV 都会带上设备资料、当前分组方式、完整设备顺序和 Shell 收藏。在另一台主控导入文件前可以核对记录数量。1.1.0 兼容旧同步文件，读取旧文件时沿用本机已有的分组和排序。互传新版配置时，请将两端都更新到 1.1.0。
- **桌面和手机的操作反馈。** Windows 托盘菜单用图标区分打开窗口和退出程序。设置页可以保存 adb、scrcpy 路径。Android 的手势导航区随应用明暗模式变化。按钮按下时即时反馈，界面尊重系统的减少动态效果设置。

Windows x64 用户从托盘退出正在运行的正式版 1.0.0，然后运行下方的 MSI。Android 11 及以上可用同一发布证书签名的 APK 覆盖升级，本版内部版本号为 20。Windows 连接设备需准备 Android SDK Platform-Tools，镜像另需 scrcpy。Android 主控已内置这两项功能。[中文使用说明与截图](https://github.com/rurikacy/RProbeDesk/blob/v1.1.0/README.md)

### English

The Devices page now lets you switch between a flat list, sites and Wi-Fi networks in one click. A colored bookmark marks each group. Edit a device’s site or network and it moves to the matching group as soon as you save.

- **Arrange devices and saved Shell commands.** On Windows, drag the six-dot handle or focus it and use the arrow keys. On Android, press and hold a device or favorite name to drag it. Grouping confines a move to its group, and filtered views keep hidden devices in place. Each host remembers its order across restarts.
- **Restore the same device list on another host.** Both local files and WebDAV include device profiles, the selected grouping mode, the complete device order and Shell favorites. File imports show record counts before you confirm. Version 1.1.0 reads older profiles and keeps the receiving host’s existing grouping and order when that information is absent. Update both hosts to 1.1.0 to exchange new profiles.
- **Desktop and mobile controls.** The Windows tray menu has icons for opening the window and quitting. You can save the adb and scrcpy paths in Settings. On Android, the gesture navigation area follows the app theme. Buttons respond on press and the interface honors the system’s reduced-motion preference.

To upgrade Windows x64 from the public 1.0.0 release, quit RProbeDesk from the tray and run the MSI below. The Android 11+ APK uses the same release certificate and version code 20 for in-place updates. Windows hosts need Android SDK Platform-Tools to connect and scrcpy for mirroring. Android hosts include both capabilities. [English guide and screenshots](https://github.com/rurikacy/RProbeDesk/blob/v1.1.0/README_EN.md)

### 下载 / Downloads

[Windows x64 MSI](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.0/RProbeDesk-1.1.0-windows-x64.msi) · [Android APK](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.0/RProbeDesk-1.1.0-android.apk) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.1.0/SHA256SUMS.txt)

## v1.0.0

### 中文

RProbeDesk 1.0.0 包含 Windows x64 和 Android 11 及以上两个主控端，可以通过局域网调试另一台 Android 设备。

- 在「设备」发现 ADB 服务，或手动输入地址。传统 TCP 连接可留空配对码，无线调试配对使用目标提供的六位码。
- 面板集中显示性能圆环和设备详情。可管理应用、传输文件、运行收藏的 Shell 命令、操作镜像，或按条件筛选并导出 logcat。
- WebDAV 可手动同步设备资料、标签与 Shell 收藏。Windows 支持单实例、托盘单击恢复，并在设置中统一配置 adb 和 scrcpy 路径。

Windows 主控需要安装 Android SDK Platform-Tools，使用镜像时另需 scrcpy。Android 主控内置连接和镜像组件。从旧版迁移时，Windows 用户请先从托盘退出 RProbeDesk，再运行 1.0.0 MSI。旧 GitHub Release 的 v1.2.0 APK 与本版签名不同，Android 无法覆盖安装。请先备份需要保留的设备资料和命令，再卸载旧版。对于使用相同发布签名且内部版本号低于 12 的本地 Android 版本，可直接覆盖升级。

[中文使用说明与截图](https://github.com/rurikacy/RProbeDesk/blob/v1.0.0/README.md)

### English

RProbeDesk 1.0.0 turns a Windows x64 PC or an Android 11+ device into an ADB host for another Android device on the local network.

- Discover ADB services or enter an address manually. Use an empty pairing code for classic TCP connections or the target’s six-digit code for wireless pairing.
- Inspect performance gauges and device details, manage apps, transfer files, run saved Shell commands, control the target through a mirror, and filter or export logcat.
- Manually sync devices, tags and Shell favorites through WebDAV. Windows runs a single instance, restores from the tray with one click, and keeps adb and scrcpy paths in Settings.

Windows requires Android SDK Platform-Tools and uses scrcpy for mirroring. The Android host includes both its connection and mirroring components. On Windows, exit RProbeDesk from the tray before running the 1.0.0 MSI. The GitHub v1.2.0 APK used a different signing certificate. Back up any device records and commands you need before uninstalling that APK. A locally installed Android build with the same release signature and a lower version code can be updated in place. This release uses version code 12.

[English guide and screenshots](https://github.com/rurikacy/RProbeDesk/blob/v1.0.0/README_EN.md)

### 下载 / Downloads

[Windows x64 MSI](https://github.com/rurikacy/RProbeDesk/releases/download/v1.0.0/RProbeDesk-1.0.0-windows-x64.msi) · [Android APK](https://github.com/rurikacy/RProbeDesk/releases/download/v1.0.0/RProbeDesk-1.0.0-android.apk) · [SHA-256](https://github.com/rurikacy/RProbeDesk/releases/download/v1.0.0/SHA256SUMS.txt)

## v1.2.0（已撤下 / withdrawn）

### 中文

Windows x64 与 Android 11+ 主控使用统一版本号。打开「设备」，按备注保存自己的调试设备，使用无线配对码建立信任，再用目标无线调试主页的连接端口进入面板。

- **图标与工作台**。Windows 安装程序、桌面窗口和 Android 启动器统一使用新图标。中英文主页展示了新版安装后的实际界面。
- **面板与应用**。查看可用的 CPU、内存和温度读数，保存截图或复制设备信息。在当前 Android 用户下启动、停止、冻结、解冻或卸载应用。选择本机单 APK 或通过直链下载，核对包名和版本后安装。
- **文件与 Shell**。从主控上传、下载到主控，或在目标的同一卷内移动文件。同名覆盖会重新核对目标。保存常用 Shell 命令，查看实际输出和退出状态。
- **镜像与日志**。Windows 使用独立 scrcpy 窗口，Android 主控可在镜像页操作目标。开始 logcat 采集后切到镜像复现问题，再按级别、Tag、PID 或关键字筛选并导出。断开或切换目标时，写操作和日志保留其设备归属。
- **Windows 工具恢复**。adb 或 scrcpy 移动、选错或缺少必需能力时可以重新选择，执行前也会检查工具。

下载时按主控平台选择 Windows MSI 或 Android APK，并用同一发行页的 SHA‑256 清单核对。Windows 主控需另行准备 Android SDK Platform-Tools，镜像还需 scrcpy。Android 主控内置无线传输与镜像组件。[使用指南](README.md) · [问题排查](SUPPORT.md)

### English

The Windows x64 and Android 11+ hosts share one release number. In Devices, save a label for your development device, pair using its wireless code, then connect using the port on the target's Wireless debugging main screen.

- **Icon and workspace.** The Windows installer, desktop window and Android launcher use the new app icon. Both READMEs show the workspace from the installed release.
- **Dashboard and apps.** Inspect available CPU, memory and temperature readings, take a screenshot or copy device information. Launch, stop, freeze, unfreeze or uninstall apps for the current Android user. Install a local single APK or download one from a direct URL and confirm its package and version.
- **Files and Shell.** Transfer files in either direction or move a target file within the same volume. Overwrites recheck the destination. Save frequently used Shell commands and inspect output and exit status.
- **Mirror and logs.** Windows opens a separate scrcpy window. Android hosts provide a mirror view with input controls. Start logcat, reproduce a problem in Mirror, then filter by priority, tag, PID or text and export the result. Writes and logs stay associated with their original device when a session ends or changes.
- **Windows tool recovery.** Reselect adb or scrcpy after a move, a wrong selection or a missing capability. Tools are also checked before use.

Choose the Windows MSI or Android APK for the host and verify it against the SHA‑256 list from the same release. The Windows host needs Android SDK Platform-Tools and uses an external scrcpy installation for mirroring. The Android host includes its transport and mirror components. [User guide](README_EN.md) · [Troubleshooting](SUPPORT.md)
