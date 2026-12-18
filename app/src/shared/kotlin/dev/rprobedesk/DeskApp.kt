package dev.rprobedesk

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

internal val deskPages = listOf("设备", "面板", "应用", "文件", "Shell", "日志", "设置")

@Composable
fun DeskApp(host: HostBridge, prefs:DeskPreferences = remember(host) { DeskPreferences(host.settingsDir) },
            dark:Boolean=prefs.colorMode.isDark(isSystemInDarkTheme())) {
    SideEffect { UiLanguage.english=prefs.english }
    val scope = rememberCoroutineScope()
    val sync = remember(prefs) { SyncSettingsState(prefs) }
    val sessions = remember(host, prefs) { DeviceSessionRepository(host, prefs, scope) }
    val desk = sessions.selected
    val session = desk.session
    val workspace = desk.workspace
    DisposableEffect(sessions) { onDispose { sessions.close() } }
    val foreground by host.foreground.collectAsState()
    LaunchedEffect(foreground) { if (!foreground && !host.desktop) host.stopMirror() }
    DisposableEffect(workspace, desk.page, foreground) {
        workspace.displayLogs = foreground && desk.page == "日志"
        onDispose { workspace.displayLogs = false }
    }
    val monitorEnabled = host.desktop || foreground
    for (controller in sessions.devices.values) key(controller) {
        val target = controller.session
        LaunchedEffect(target, monitorEnabled) {
            if (target != null && monitorEnabled) controller.sample(target)
        }
    }
    var editing by remember { mutableStateOf(false) }
    var edited by remember { mutableStateOf<DeskDevice?>(null) }
    var movedDeviceId by remember { mutableStateOf<String?>(null) }
    var discovering by remember { mutableStateOf(false) }
    var pairTarget by remember { mutableStateOf<DiscoveredDevice?>(null) }
    var pairing by remember { mutableStateOf(false) }
    var remove by remember { mutableStateOf<DeskDevice?>(null) }
    var interrupt by remember { mutableStateOf<(() -> Unit)?>(null) }
    val guard: (() -> Unit) -> Unit = { action ->
        if (workspace.busy || desk.snapshotBusy) interrupt = action else action()
    }
    val edit: (DeskDevice?) -> Unit = { edited = it; editing = true }
    val connect: (DeskDevice) -> Unit = { device -> guard { sessions.select(device) } }
    val logs: () -> Unit = {
        if (!workspace.logRunning) workspace.startLogs()
        desk.page = "日志"
    }
    val snack = remember { SnackbarHostState() }
    LaunchedEffect(desk.message,prefs.english) {
        desk.message?.let { m ->
            snack.currentSnackbarData?.dismiss()
            snack.showSnackbar(uiMessage(m), tr("关闭"), SnackbarDuration.Long)
            if (desk.message == m) desk.message = null
        }
    }
    val reducedMotion by host.reducedMotion.collectAsState()
    DeskTheme(reducedMotion,dark,touch=!host.desktop) {
        Surface(Modifier.fillMaxSize(),color=DeskBackground) {
            Box(Modifier.fillMaxSize()) {
                DeskFrame(desk,workspace,logs) {
                    when(desk.page) {
                        "设备" -> DevicePage(desk,workspace,logs,edit,{ pairTarget=null; pairing=true },{ discovering=true },connect,
                            { guard { desk.disconnect() } },{ remove=it },movedDeviceId,{ movedDeviceId=null },
                            { sessions.devices[it]?.session != null })
                        "面板" -> PanelPage(desk)
                        "设置" -> SettingsPage(desk,sync)
                        else -> key(session) { Workspaces(desk.page,workspace) { desk.page="设备" } }
                    }
                }
                SnackbarHost(snack,Modifier.align(Alignment.BottomCenter).widthIn(max=640.dp).padding(12.dp))
            }
        }
        WorkspacePrompts(workspace)
        desk.review?.let { details -> DeskConfirm("核对目标设备", details, "已核对，连接", {desk.reviewDevice(false)}) {desk.reviewDevice(true)} }
        if (editing) DeviceForm(edited, prefs, onDismiss={ editing=false }) { id, name, ip, port, wifi, site ->
            val old = desk.activeDevice
            if (id != null && old?.id == id && (old.ip != ip || old.port != port))
                check(!workspace.busy && !desk.snapshotBusy) { "请先结束当前设备上的任务" }
            prefs.saveDevice(id,name,ip,port,wifi,site)
            edited?.let { before ->
                val mode=prefs.deviceGrouping
                if(mode.groupKey(before)!=mode.groupKey(before.copy(wifi=wifi,site=site))) movedDeviceId=before.id
            }
            if (id != null && edited?.let { it.ip != ip || it.port != port } == true) sessions.devices[id]?.disconnect()
            editing=false
        }
        if(discovering) DiscoverDevices(host,{ discovering=false },manualAdd={ discovering=false; edit(null) }) { device ->
            if(device.pairing) {
                discovering=false; pairTarget=device; pairing=true
            } else try {
                val id=prefs.saveDevice(null,device.name,device.ip,device.port)
                discovering=false
                connect(prefs.devices.first { it.id==id })
            } catch(e:Exception) { desk.message=e.localizedMessage }
        }
        if (pairing) PairForm(desk,pairTarget, { ip, port ->
            val id = prefs.saveDevice(null, "", ip, port)
            connect(prefs.devices.first { it.id == id })
        }) { pairing=false }
        remove?.let { device -> DeskConfirm("移除设备记录", "${device.label}\n${device.address}", "移除", { remove=null }) {
            remove=null
            val action = {
                try {
                    sessions.remove(device.id)
                    prefs.removeDevice(device.id)
                } catch (e: Exception) { desk.message=e.message }
            }
            if (desk.activeDevice?.id == device.id) guard(action) else action()
        } }
        interrupt?.let { action -> DeskConfirm("结束当前任务？", "${desk.activeDevice?.label.orEmpty()}\n${if (desk.snapshotBusy) "保存设备截图" else workspace.status}", "结束并继续", { interrupt=null }) {
            interrupt=null
            action()
        } }
    }
}

