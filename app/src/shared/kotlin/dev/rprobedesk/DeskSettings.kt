package dev.rprobedesk

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.material.MaterialTheme
import androidx.compose.material.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import dev.rprobedesk.resources.Res
import dev.rprobedesk.resources.rprobe_brand
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okio.buffer
import okio.source
import org.jetbrains.compose.resources.painterResource
import java.io.File
import java.util.Properties

internal data class FileImport(val name:String,val profile:SyncProfile,val before:Properties)

internal class SyncSettingsState(private val prefs:DeskPreferences) {
    var status by mutableStateOf("")
    var busy by mutableStateOf(false)
    var fileStatus by mutableStateOf("")
        private set
    var fileImport by mutableStateOf<FileImport?>(null)
        private set
    var config by mutableStateOf(prefs.davConfig().copy(password=try { prefs.davPassword() } catch (_:Exception) {
        status="请重新输入 WebDAV 密码"; ""
    }))
    private var saved=config
    fun save() {
        if(saved!=config) { prefs.saveDav(config); saved=config }
    }
    private fun apply(desk:DeskController,profile:SyncProfile,before:Properties) {
        check(!desk.workspace.busy && !desk.snapshotBusy && !desk.mirrorBusy && desk.connecting==null) { "请在设备任务完成后重新同步" }
        prefs.applySync(profile,before)
        if(desk.session!=null) desk.disconnect()
    }

    private fun fileTask(desk:DeskController,action:suspend ()->Unit) {
        if(busy) return
        busy=true
        fileStatus=""
        desk.scope.launch {
            try { action() }
            catch(e:CancellationException) { throw e }
            catch(e:Exception) { fileStatus=e.localizedMessage ?: "文件同步失败" }
            finally { busy=false }
        }
    }

    fun exportFile(desk:DeskController) = fileTask(desk) {
        val doc=desk.host.pickSave("RProbeDesk-sync.properties") ?: return@fileTask
        val records=prefs.exportSync()
        withContext(Dispatchers.IO) {
            desk.host.cacheDir.mkdirs()
            val stage=File.createTempFile("sync-",".properties",desk.host.cacheDir)
            try {
                stage.writeBytes(encodeSyncFile(records))
                doc.writeFrom(stage)
            } finally { stage.delete() }
        }
        fileStatus="已导出到 ${doc.name}"
    }

    fun chooseImport(desk:DeskController) = fileTask(desk) {
        val before=prefs.exportSync()
        val doc=desk.host.pickOpen(".properties") ?: return@fileTask
        val profile=withContext(Dispatchers.IO) {
            doc.openInput().source().buffer().use { prefs.inspectSync(readSyncFile(it)) }
        }
        fileImport=FileImport(doc.name,profile,before)
    }

    fun cancelImport() { fileImport=null }
    fun confirmImport(desk:DeskController) {
        val pending=fileImport ?: return
        fileImport=null
        fileTask(desk) {
            apply(desk,pending.profile,pending.before)
            fileStatus="已导入设备资料和 Shell 收藏"
        }
    }

    fun run(action:String,desk:DeskController) {
        if(busy) return
        busy=true
        status="正在$action…"
        val input=config
        val before=prefs.exportSync()
        desk.scope.launch {
            try {
                save()
                val remote=withContext(Dispatchers.IO) {
                    val dav=WebDav(input)
                    when(action) {
                        "测试连接" -> { dav.test(); null }
                        "上传到云端" -> { dav.upload(before); null }
                        else -> prefs.inspectSync(dav.download())
                    }
                }
                if(remote!=null) apply(desk,remote,before)
                status=when(action) { "测试连接" -> "连接成功"; "上传到云端" -> "已上传设备资料和 Shell 收藏"; else -> "已下载并应用云端配置" }
            } catch(e:CancellationException) { throw e }
            catch(e:Exception) { status=e.localizedMessage ?: "云同步失败" }
            finally { busy=false }
        }
    }
}

@Composable
internal fun SettingsPage(desk:DeskController,cloud:SyncSettingsState) {
    var confirm by remember { mutableStateOf<String?>(null) }
    DisposableEffect(cloud) { onDispose { try { cloud.save() } catch(e:Exception) { desk.message=e.localizedMessage } } }
    val spacing=Arrangement.spacedBy(10.dp)
    DeskScrollColumn(Modifier.fillMaxSize(),verticalArrangement=spacing) {
        DeskTitle("设置")
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            if(maxWidth >= 544.dp * LocalDensity.current.fontScale.coerceAtLeast(1f)) {
                Row(Modifier.fillMaxWidth(),horizontalArrangement=spacing) {
                    Column(Modifier.weight(1f),verticalArrangement=spacing) {
                        GeneralSettings(desk)
                        if(!desk.host.desktop) FileSettings(desk,cloud)
                    }
                    Column(Modifier.weight(1f),verticalArrangement=spacing) {
                        SettingsHeading("文件","同步与备份")
                        if(desk.host.desktop) FileSettings(desk,cloud)
                        WebDavSettings(desk,cloud) { confirm=it }
                    }
                }
            } else Column(verticalArrangement=spacing) {
                GeneralSettings(desk)
                SettingsHeading("文件","同步与备份")
                FileSettings(desk,cloud)
                WebDavSettings(desk,cloud) { confirm=it }
            }
        }
        UpdateSettings(desk)
    }
    cloud.fileImport?.let { pending ->
        val counts="${pending.profile.deviceIds.size} 台设备、${pending.profile.commandCount} 条 Shell 收藏"
        DeskConfirm("导入同步文件","${pending.name}\n$counts\n导入会替换本机的设备资料和 Shell 收藏，并断开当前设备。",
            "确认导入",cloud::cancelImport) { cloud.confirmImport(desk) }
    }
    confirm?.let { action ->
        val detail=if(action=="上传到云端") "将本机设备资料及 Shell 收藏写入云端，替换同名配置。"
            else "使用云端设备资料及 Shell 收藏替换本地记录，并断开当前设备。"
        DeskConfirm(action,"${cloud.config.root}/${cloud.config.profile}\n$detail",action,{confirm=null}) {
            confirm=null; cloud.run(action,desk)
        }
    }
}

@Composable
private fun SettingsHeading(icon:String,label:String) {
    Row(verticalAlignment=androidx.compose.ui.Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(8.dp)) {
        DeskIcon(icon,if(icon=="文件") DeskBlue else DeskAccent)
        Text(tr(label),style=MaterialTheme.typography.subtitle1,color=DeskInk)
    }
}

@Composable
private fun SettingChoice(label:String,choices:@Composable ()->Unit) {
    Column(verticalArrangement=Arrangement.spacedBy(6.dp)) {
        Text(tr(label),style=androidx.compose.material.MaterialTheme.typography.body2,color=DeskMuted)
        Tools { choices() }
    }
}

@Composable
private fun GeneralSettings(desk:DeskController) {
    SettingsHeading("设置","外观与交互")
    Column(Modifier.fillMaxWidth().deskPanel().padding(12.dp),verticalArrangement=Arrangement.spacedBy(8.dp)) {
        SettingChoice("颜色模式") {
            DeskColorMode.entries.forEach { mode ->
                DeskButton(mode.label,tint=DeskSelection,selected=desk.prefs.colorMode==mode) {
                    try { desk.prefs.setColorMode(mode) } catch(e:Exception) { desk.message=e.localizedMessage }
                }
            }
        }
        androidx.compose.material.Divider(color=DeskBorder)
        SettingChoice("语言") {
            for ((name,english) in listOf("中文" to false,"English" to true)) {
                DeskButton(name,tint=DeskSelection,selected=desk.prefs.english==english) {
                    try { desk.prefs.setEnglish(english) } catch(e:Exception) { desk.message=e.localizedMessage }
                }
            }
        }
    }
    if(desk.host.desktop) {
        SettingsHeading("Shell","主控工具")
        ToolChooser(desk,"adb")
        ToolChooser(desk,"scrcpy")
        Column(Modifier.fillMaxWidth().deskPanel().padding(12.dp),verticalArrangement=Arrangement.spacedBy(8.dp)) {
            Text(tr("关闭主窗口时"),fontWeight=FontWeight.Medium)
            Tools {
                for((label,tray) in listOf("最小化到托盘" to true,"退出程序" to false)) {
                    DeskButton(label,tint=DeskSelection,selected=desk.prefs.closeToTray==tray) {
                        try { desk.prefs.setCloseToTray(tray) } catch(e:Exception) { desk.message=e.localizedMessage }
                    }
                }
            }
        }
    }
}

internal class UpdateSettingsState {
    var available by mutableStateOf<String?>(null)
    var busy by mutableStateOf(false)
    var status by mutableStateOf("")
    var failed by mutableStateOf(false)

    fun run(desk: DeskController) {
        if (busy) return
        busy = true
        failed = false
        val host = desk.host
        val version = available
        status = if (version == null) "正在检查更新" else "正在下载安装包"
        desk.scope.launch {
            try {
                if (version == null) {
                    available = withContext(Dispatchers.IO) { checkRelease(host.appVersion) }
                    status = available?.let { "发现新版本 $it" } ?: "当前已是最新版本"
                } else {
                    val directory = if (host.desktop) File(System.getProperty("java.io.tmpdir"), "RProbeDesk-updates")
                        else File(host.cacheDir, "updates")
                    val file = withContext(Dispatchers.IO) {
                        downloadRelease(version, host.desktop, directory) { bytes, size ->
                            status = if (size != null && size > 0) "正在下载安装包 · ${bytes * 100 / size}%"
                                else "正在下载安装包 · ${byteCount(bytes)}"
                        }
                    }
                    host.installUpdate(file)
                    status = "已打开系统安装程序"
                }
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) {
                failed = true
                status = e.localizedMessage ?: "更新失败，请重试"
            }
            finally { busy = false }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun UpdateSettings(desk: DeskController) {
    val update = desk.updates
    Column(Modifier.fillMaxWidth().deskPanel().padding(12.dp), verticalArrangement=Arrangement.spacedBy(8.dp)) {
        val installing = update.available != null
        val taskActive = desk.workspace.busy || desk.snapshotBusy || desk.mirrorBusy || desk.connecting != null
        FlowRow(Modifier.fillMaxWidth(),horizontalArrangement=Arrangement.SpaceBetween,
            verticalArrangement=Arrangement.spacedBy(8.dp),itemVerticalAlignment=Alignment.CenterVertically) {
            Row(verticalAlignment=Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(10.dp)) {
                Image(painterResource(Res.drawable.rprobe_brand),contentDescription=null,modifier=Modifier.size(42.dp))
                Column {
                    Text("RProbeDesk",style=MaterialTheme.typography.subtitle1)
                    Text(uiMessage("当前版本 ${desk.host.appVersion}"),style=MaterialTheme.typography.body2,color=DeskMuted)
                    Text("Rurikacy · GNU AGPL v3",style=MaterialTheme.typography.body2,color=DeskMuted)
                }
            }
            DeskButton(if (installing) "下载并安装更新" else "检查更新", !update.busy && !(installing && taskActive), tint=DeskSelection) {
                update.run(desk)
            }
        }
        if (update.status.isNotBlank()) Text(uiMessage(update.status), color=if(update.failed) DeskError else DeskMuted)
    }
}

@Composable
private fun FileSettings(desk:DeskController,cloud:SyncSettingsState) {
    Column(Modifier.fillMaxWidth().deskPanel().padding(12.dp),verticalArrangement=Arrangement.spacedBy(8.dp)) {
        Text(tr("文件同步"),style=MaterialTheme.typography.subtitle1)
        Text(tr("通过文件转移设备资料、分组方式、设备顺序及 Shell 收藏与排序。"),style=MaterialTheme.typography.body2,color=DeskMuted)
        Tools {
            DeskButton("导出同步文件",!cloud.busy,tint=DeskSelection) { cloud.exportFile(desk) }
            DeskButton("导入同步文件",!cloud.busy,tint=DeskSelection) { cloud.chooseImport(desk) }
        }
        if(cloud.fileStatus.isNotBlank()) Text(uiMessage(cloud.fileStatus),color=DeskMuted)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WebDavSettings(desk:DeskController,cloud:SyncSettingsState,confirm:(String)->Unit) {
    Column(Modifier.fillMaxWidth().deskPanel().padding(12.dp),verticalArrangement=Arrangement.spacedBy(8.dp)) {
        Text(tr("WebDAV 云同步"),style=MaterialTheme.typography.subtitle1)
        Text(tr("同步设备资料、分组方式、设备顺序及 Shell 收藏与排序。坚果云请使用第三方应用密码。"),style=MaterialTheme.typography.body2,color=DeskMuted)
        val c=cloud.config
        DeskInput(c.server,"WebDAV 服务器地址",{cloud.config=cloud.config.copy(server=it)},enabled=!cloud.busy)
        if(c.server.startsWith("http://",ignoreCase=true)) Text(tr("HTTP 会明文传输账户与密码。"),color=DeskError)
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val columns=if(maxWidth>=310.dp*LocalDensity.current.fontScale) 2 else 1
            FlowRow(Modifier.fillMaxWidth(),maxItemsInEachRow=columns,horizontalArrangement=Arrangement.spacedBy(8.dp),
                verticalArrangement=Arrangement.spacedBy(8.dp)) {
                DeskInput(c.account,"WebDAV 账户",{cloud.config=cloud.config.copy(account=it)},Modifier.weight(1f),enabled=!cloud.busy)
                DeskInput(c.password,"WebDAV 密码",{cloud.config=cloud.config.copy(password=it)},Modifier.weight(1f),visual=PasswordVisualTransformation(),enabled=!cloud.busy)
                DeskInput(c.root,"远程根目录",{cloud.config=cloud.config.copy(root=it)},Modifier.weight(1f),enabled=!cloud.busy)
                DeskInput(c.profile,"同步配置名",{cloud.config=cloud.config.copy(profile=it)},Modifier.weight(1f),enabled=!cloud.busy)
            }
        }
        Tools {
            DeskButton("测试连接",!cloud.busy,tint=DeskSelection) { cloud.run("测试连接",desk) }
            PrimaryButton("上传到云端",!cloud.busy) { confirm("上传到云端") }
            DeskButton("从云端下载",!cloud.busy,tint=DeskSelection) { confirm("从云端下载") }
        }
        if(cloud.status.isNotBlank()) Text(uiMessage(cloud.status),color=DeskMuted)
    }
}
