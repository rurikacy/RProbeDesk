<div align="center">
  <img src="docs/icon.png" alt="RProbeDesk" width="88" height="88" />
  <h1>RProbeDesk</h1>
  <p>Debug Android devices over Wi-Fi from a PC, phone or tablet. Install builds, control the screen and collect logs.</p>
  <p>
    <img alt="Published release 1.4.1" src="https://img.shields.io/badge/RProbeDesk-1.4.1-62509C" />
    <img alt="Windows · Rust + Tauri 2 + WebView2" src="https://img.shields.io/badge/Windows-Rust_%2B_Tauri_2_%2B_WebView2-246A87" />
    <img alt="Android · Rust + Tauri 2 + WebView" src="https://img.shields.io/badge/Android-Rust_%2B_Tauri_2_%2B_WebView-28795D" />
    <img alt="Windows x64 and Android 11+" src="https://img.shields.io/badge/Platform-Windows_x64_%2F_Android_11%2B-7856C7" />
    <img alt="GNU AGPL v3" src="https://img.shields.io/badge/License-AGPL_v3-0F766E" />
  </p>
  <p>by <a href="https://github.com/rurikacy">Rurikacy</a> · <a href="README.md">简体中文</a></p>
  <p><a href="https://github.com/rurikacy/RProbeDesk/releases/tag/v1.4.1">Download</a> · <a href="#screenshots">Screenshots</a> · <a href="#quick-start">Quick start</a> · <a href="#build">Build from source</a> · <a href="SUPPORT.md">Support</a></p>
</div>

---

## 📖 About

**RProbeDesk 1.4.1** shares a Rust core and a Tauri 2 interface across Windows and Android. The workbench runs in Microsoft Edge WebView2 on Windows and Android System WebView on phones and tablets. Android uses bottom navigation on narrow screens and a sidebar on wider displays. [Changelog](CHANGELOG.md)

RProbeDesk is for people who develop, test or maintain Android devices. Install it on a Windows PC or an Android phone or tablet. This is your **host**. Enable wireless debugging on the Android device you want to work on, then pair and connect. You can now control that device’s screen, install an app, transfer files or run a command. The host sends these requests directly to the target over the local network using the Android Debug Bridge (ADB).

- **Reproduce a crash.** Install the test APK in **Apps**, start a capture in **Logs**, then use **Mirror** to repeat the steps on the target. Filter the captured log by priority, tag or keyword, export the relevant entries, and save a target screenshot from **Dashboard** for the bug report.
- **Diagnose a device on site.** Use your phone as the host. Check memory and storage usage and confirm the target’s Android version, run a saved diagnostic command in **Shell**, or download a diagnostic file from **Files**. The Android host includes its own ADB client and mirroring components.
- **Keep track of a test bench.** Give devices recognizable names, record their site and Wi-Fi network, and group the list by either label. Move frequently used devices to the top of their group so you can reconnect on your next visit. Transfer the inventory to another host using a local file or your own WebDAV server. Its grouping mode, device order and saved Shell commands travel with it.

<a id="screenshots"></a>

## 🖼️ Screenshots

The screenshots use a separate set of demo data.

**Windows**

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/en_windows/devices.png" alt="Devices" /></td>
    <td width="50%"><img src="docs/screenshots/en_windows/dashboard.png" alt="Dashboard" /></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/en_windows/apps.png" alt="Apps" /></td>
    <td width="50%"><img src="docs/screenshots/en_windows/files.png" alt="Files" /></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/en_windows/shell.png" alt="Shell" /></td>
    <td width="50%"><img src="docs/screenshots/en_windows/logs.png" alt="Logs" /></td>
  </tr>
</table>

**Android 1.4.1**

<table>
  <tr>
    <td width="25%"><img src="docs/screenshots/en_android/devices.png" alt="Devices" /></td>
    <td width="25%"><img src="docs/screenshots/en_android/dashboard.png" alt="Dashboard" /></td>
    <td width="25%"><img src="docs/screenshots/en_android/apps.png" alt="Apps" /></td>
    <td width="25%"><img src="docs/screenshots/en_android/files.png" alt="Files" /></td>
  </tr>
  <tr>
    <td width="25%"><img src="docs/screenshots/en_android/shell.png" alt="Shell" /></td>
    <td width="25%"><img src="docs/screenshots/en_android/logs.png" alt="Logs" /></td>
    <td width="25%"><img src="docs/screenshots/en_android/discovery.png" alt="Discovery" /></td>
    <td width="25%"><img src="docs/screenshots/en_android/settings.png" alt="Settings" /></td>
  </tr>
</table>

## ✨ Features

| Workspace | What you can do |
| --- | --- |
| Devices | Discover local ADB services, pair using a code, or connect to an enabled TCP debugging port by IP address. Search by name, IP or port and filter by Wi-Fi or site. Group by either label and reorder devices within each group. Editing a label moves the device to its matching group. |
| Dashboard | Track CPU, system load, GPU and memory over the last two minutes. Each chart scales to its own minimum and maximum. Check storage, model, Android version, SDK, ABI, IP and MAC addresses, resolution and battery. Copy device details or save a screenshot. Available readings depend on the target. |
| Apps | Search by name or package and filter system, user or frozen apps. Launch and stop apps from the list. Open **More** to freeze, unfreeze or uninstall. Review and install a single APK from a local file or direct URL. |
| Files | Browse folders with breadcrumbs, jump to a path, upload or download files, and move files within the same target volume. Confirm before overwriting a file. |
| Shell | Run commands on the current device, check exit codes and copy the output. Group favorites by tag and drag to reorder them. On Android, follow the output of a long-running command and select **Stop** to cancel it. |
| Mirror | Control the target in a separate scrcpy window on Windows or in the built-in Android mirror. Tap, drag, enter text or send keys as the picture follows the target’s rotation. |
| Logs | Choose logcat buffers and filter color-coded entries by level, tag, PID or keyword. Follow the latest entries, pause the display, clear the view or export the matching entries still in the buffer. |
| Settings | Choose the language and appearance. Sync device records, tags, the grouping mode, the full device order, and Shell favorites in their saved order using a local file or WebDAV. Review the record counts before confirming a file import that replaces local records. On Windows, configure adb and scrcpy paths and choose whether closing the window exits or minimizes to the tray. |

<a id="quick-start"></a>

## 📥 Quick start

Choose the installer for the **host** you will use to control the target. On the target, enable built-in wireless debugging or ADB over TCP. [Download v1.4.1](https://github.com/rurikacy/RProbeDesk/releases/tag/v1.4.1)

| Host | Installer | Requirements |
| --- | --- | --- |
| Windows x64 | [RProbeDesk-1.4.1-windows-x64.msi](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.1/RProbeDesk-1.4.1-windows-x64.msi) | Requires Microsoft Edge WebView2 Runtime. The MSI bundles ADB, scrcpy 3.3.4 and its matching server. You can override tool paths in Settings. |
| Android 11 or later | [RProbeDesk-1.4.1-android.apk](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.1/RProbeDesk-1.4.1-android.apk) | The recommended universal APK includes the ADB client and mirror components. Keep Android System WebView enabled. |

For a smaller download, choose the APK that matches the CPU architecture of your Android host. [arm64-v8a](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.1/RProbeDesk-1.4.1-android-arm64-v8a.apk) · [armeabi-v7a](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.1/RProbeDesk-1.4.1-android-armeabi-v7a.apk) · [x86_64](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.1/RProbeDesk-1.4.1-android-x86_64.apk) · [x86](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.1/RProbeDesk-1.4.1-android-x86.apk)

To verify the download, run `Get-FileHash -Algorithm SHA256 .\RProbeDesk-1.4.1-windows-x64.msi` in PowerShell and compare the result with [SHA256SUMS.txt](https://github.com/rurikacy/RProbeDesk/releases/download/v1.4.1/SHA256SUMS.txt) on the same release page. Substitute the APK filename to check the Android package.

1. Put the host and target on the same local network with direct connectivity. Enable **Wireless debugging** in the target’s developer options or use an ADB TCP port already enabled on the target.
2. Open **Devices → Discover devices** on the host and select **Connect** beside a connection service. For classic TCP debugging, open **Devices → Pair**, enter the target’s IP and port (often 5555), leave the pairing code blank and connect. Approve the USB debugging prompt on the target if it appears.
3. If the target requires a six-digit code, open **Pair device with pairing code** on the target. Choose the discovered pairing service on the host or enter the pairing port and code from that dialog. After pairing, return to the main wireless debugging screen and use its **connection port** to add or connect the device. When the host first asks to verify the target, enter the eight digits shown in the target’s notification.
4. Open **Dashboard** to see live readings. If the port changes after a network switch or wireless debugging restart, rediscover the device or edit the saved address. [Android wireless debugging guide](https://developer.android.com/tools/adb#wireless)

**Upgrading to 1.4.1.** On Windows, exit RProbeDesk from the system tray before running the new MSI. The app reads device records, Shell favorites and settings from the same location. The Android APK uses `versionCode 29`. In-place upgrades require the same signing certificate. If the certificates differ, export your devices and favorites before uninstalling the old app.
- **Switch devices on Android.** Keep several devices connected and select **Switch** in Devices to return to one of them. Switching stops tasks, log capture and mirroring on the previous device but keeps its connection open. To close an inactive connection, select **More → Disconnect** for that device. Use the close button in the top bar to cancel a connection attempt.
## 🧭 Everyday use

- **Sync between hosts.** File and WebDAV sync use `RProbeDesk/3` profiles to share device grouping, device order, and Shell favorite order. When importing a `RProbeDesk/1` or `RProbeDesk/2` profile, the receiving host keeps its existing order for matching favorites. A `RProbeDesk/1` import also keeps the receiving host's device grouping and manual order of matching devices.
- **Windows tray.** Click the tray icon once to restore the window. Right-click it to open or exit. Launching the shortcut again brings the existing window to the foreground.

- **Debug an app.** In Apps, install an APK from a file or a link and review the Android user and package details. Start capturing in Logs before opening Mirror to reproduce a problem. On Android, capture continues as you change pages and stops when the app moves to the background. Start a new capture when you return.
- **Save a command.** Run `getprop ro.product.model` in Shell and compare the result with the Dashboard. Select **Save command** to name the command. Once connected, choose **Run** beside it to run it again.
- **Enter Chinese text.** On an Android host, select **Enter text** in the mirror toolbar and send the text. On Windows, copy the text, focus the target's text field in the mirror, then use scrcpy's default **Left Alt+V** to paste.
- **Interpret device state.** The Dashboard names the temperature sensor and marks unavailable readings. Freezing an app affects the current Android user and can be reversed. If a disconnect leaves an operation marked **Result unverified**, reconnect to the same device and refresh the package list or destination folder.

<a id="build"></a>

## 🔧 Build and test

### Windows 1.4.1 (Rust and Tauri)

The desktop app lives in `native/desktop/` and the shared Rust core in `native/core/`. Install stable Rust, Cargo, a Windows x64 C toolchain and WiX 3.x. The `:app:stageCatalog` task uses JDK 17, Android SDK Platform 35 and Build Tools solely to generate `rprobe-catalog.jar`, the helper that reads app details on the target. Run these commands from the repository root, replacing the sample WiX path with the directory containing `candle.exe` and `light.exe`.

```powershell
.\gradlew.bat :app:stageCatalog
cargo test --locked --manifest-path native/Cargo.toml --workspace
.\native\desktop\build.ps1 -WixDir "C:\Tools\WiX3"
```

For a GNU + LLD toolchain without `windres`, run the build command first with `-Zig "C:\Tools\zig\zig.exe"` appended. Then run `$env:Path = "$PWD\build\zig-rc;$env:Path"` before the test command above.

The installer is `dist/1.4.1/RProbeDesk-1.4.1-windows-x64.msi`. The app requires Microsoft Edge WebView2 Runtime. Before upgrading, exit the old version from the system tray. The MSI reuses the installation directory. Devices, favorites and settings continue to load from `%LOCALAPPDATA%\RProbeDesk\desk.properties`.

### Android 1.4.1 and the original Kotlin/Compose desktop app

Android and Windows share the HTML, CSS and JavaScript in `native/desktop/ui/`. The Rust code in `native/core/` verifies device identity, parses Dashboard readings and processes logs. Gradle enables the Rust `mobile` feature, generates the Tauri and Wry Android bindings and embeds the UI assets in the native library for each architecture. Kotlin calls Rust through JNI and integrates Android wireless debugging, screen mirroring, system document pickers and existing preferences.

Building from source requires stable Rust, Cargo, a Windows x64 C compiler and linker for ring and Android NDK r27c. Set `ANDROID_NDK_HOME`. Gradle builds the Rust libraries and verifies SHA-256 hashes for the Windows tool archives. Developers can prepopulate `app/build/windowsToolDownloads/`.

```powershell
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
cargo test --locked --manifest-path native/Cargo.toml
```

On a Windows x64 development machine, install JDK 17, Android SDK Platform 35 and Android SDK Build Tools. Set `ANDROID_HOME` or add `sdk.dir=C:/Android/Sdk` to a local, untracked `local.properties`. To build the MSI, put the WiX 3.x tools `candle.exe` and `light.exe` on `PATH`. Use the included Gradle Wrapper. [JDK 17 packaging prerequisites](https://docs.oracle.com/en/java/javase/17/jpackage/packaging-overview.html)

```powershell
.\gradlew.bat :app:run                            # Run the legacy Compose workbench
.\gradlew.bat :app:desktopTest                    # Shared logic, desktop and Compose UI tests
.\gradlew.bat :app:assembleDebug                  # Android debug APK
.\gradlew.bat :app:packageDistributionForCurrentOS # Legacy Compose MSI
```

Find the MSI in `app/build/compose/binaries/main/msi/` and the debug APK in `app/build/outputs/apk/debug/`. Run `.\gradlew.bat :app:assembleRelease -PrprobeAbiApks=true` to build one universal APK and four single-ABI APKs. Release builds use R8 and resource shrinking by default. Signing reads `RPROBE_KEYSTORE` and `RPROBE_STORE_PASSWORD`, with optional `RPROBE_KEY_ALIAS` and `RPROBE_KEY_PASSWORD` overrides. Android requires the same signing identity for in-place upgrades.

The legacy Compose UI lives in `app/src/shared/kotlin/`. Platform adapters live in `app/src/desktopMain/` and `app/src/androidMain/`. Tests using live ADB require an explicitly selected lab emulator. Build the fixture with `.\gradlew.bat :qa:fixture:assembleDebug`. [Architecture and acceptance results](docs/architecture-1.2.2.md) · [Discovery, reconnection and transfer measurements](docs/architecture-1.2.3.md#发布前复验) · [Android wireless debugging tests](qa/android-wireless/README.md) · [Windows mirror tests](qa/windows-mirror/README.md) · [Windows Rust simulated-device tests](qa/windows-rust/README.md)

## 🤝 Contributing and support

When reporting a problem, include the RProbeDesk version, host platform, target Android version and steps to reproduce it. For connection issues, specify whether you used the pairing or connection port. Remove pairing codes and personal information from logs before sharing. [Support](SUPPORT.md) · [Open an issue](https://github.com/rurikacy/RProbeDesk/issues)

Read the contribution guide and code of conduct before contributing. Report security issues through the channel described in the security policy. [Contributing](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md) · [Security policy](SECURITY.md) · [Changelog](CHANGELOG.md)

## 📄 License

RProbeDesk project code is licensed under the GNU Affero General Public License v3. Bundled libraries, the scrcpy server and fonts retain their upstream licenses. [Project license](LICENSE.txt) · [Third-party notices](THIRD-PARTY-NOTICES.md) · [Android components and original licenses](app/src/androidMain/assets/licenses/COMPONENTS.txt) · [Font license](app/src/commonMain/composeResources/files/licenses/jetbrains_mono-OFL.txt)
