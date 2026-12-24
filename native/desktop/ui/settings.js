import {mobile,state,call,t,el,icon,button,action,toast,confirmAction,input,field,segmented,toggle} from './common.js'

export function settings(root,title,{save,render,version,disconnect}) {
    const p = state.prefs
    const heading = (name,zh,en) => el('h2',{class:'row'},icon(name),t(zh,en))
    const card = (...children) => el('section',{class:'card stack'},...children)
    const setting = (key,label,values) => el('div',{class:'setting'},label,segmented(values,p[key],async value=>{
        await save('settings',{[key]:value})
        render()
    }))
    function pathRow(name) {
        const change = async path => {await save('settings',{[name]:path});render()}
        const file = input(p[name],t('使用随附工具','Use bundled tool'))
        file.readOnly = true
        file.title = p[name] || file.placeholder
        return field(name+'.exe',el('div',{class:'row'},file,
            button(t('选择','Browse'),async()=>{
                const path = await call('chooseTool',{name})
                if (path) await change(path)
            },'folder'),action(t('恢复默认','Reset'),()=>change(''),'refresh')))
    }
    const dav = {
        server:input(p.dav.server,'https://','url'),
        account:input(p.dav.account),
        password:input('',p.dav.hasPassword?t('已保存 · 留空保持不变','Saved · leave blank to keep'):'','password'),
        root:input(p.dav.root), profile:input(p.dav.profile)
    }
    dav.password.autocomplete = 'new-password'
    const clear = toggle(t('清除已保存的密码','Clear saved password'),false)
    const config = () => ({dav:{...Object.fromEntries(Object.entries(dav).map(([key,node])=>[key,node.value])),
        clearPassword:clear.querySelector('input').checked}})
    const notice = el('p',{class:'muted',role:'status'})
    title.append(notice)
    let busy = false
    async function sync(op) {
        if (busy) return
        if (op==='davUpload' && !await confirmAction(t('上传资料','Upload workspace'),
            t('将覆盖此 WebDAV 配置中的远程资料。','Replace the workspace in this WebDAV profile?'))) return
        busy = true
        notice.textContent = t('正在处理…','Working…')
        try {
            const result = await call(op,config())
            if (!result) return
            if (result.token) {
                const msg = t('将用以下资料替换本机设备和收藏','Replace local devices and favorites with')+
                    '\n'+result.devices+t(' 台设备，',' devices, ')+result.commands+t(' 条命令',' commands')+
                    (state.session?t('\n当前设备会断开连接。','\nThe current device will be disconnected.'):'')
                if (await confirmAction(t('确认导入','Confirm import'),msg)) {
                    await disconnect()
                    await save('syncApply',{token:result.token})
                    render()
                    toast(t('资料已导入','Workspace imported'))
                }
            } else toast(t('操作成功','Completed'))
        } finally {
            notice.textContent = ''
            busy = false
        }
    }
    const check = button(t('检查更新','Check for updates'),async()=>{
        check.disabled = true
        try {
            const tag = await call('checkUpdate')
            if (!tag) return toast(t('已是最新版本','Up to date'))
            if (!await confirmAction(t('发现新版本 ','Update available ')+tag,
                mobile ? t('下载并校验 Android 安装包？','Download and verify the Android APK?') :
                    t('下载并自动安装 Windows 更新？','Download and install the Windows update automatically?'))) return
            const path = await call('downloadUpdate',{version:tag})
            if (path) toast(mobile ? t('校验通过，请按系统提示安装。','Verified. Follow the system prompts to install.') :
                t('下载完成，正在退出并安装新版本。','Downloaded. The app will close and install the new version.'))
        } finally {check.disabled=false}
    },'refresh')
    root.classList.add('settings')
    const local = el('div',{class:'stack'},
        card(heading('settings','常规','General'),
            setting('language',t('语言','Language'),[['zh','简体中文'],['en','English']]),
            setting('colorMode',t('颜色模式','Appearance'),[['system',t('跟随系统','System')],['light',t('浅色','Light')],['dark',t('深色','Dark')]]),
            !mobile && setting('closeToTray',t('关闭窗口时','On close'),[[true,t('收起到托盘','Minimize to tray')],[false,t('退出程序','Quit')]])),
        !mobile && card(heading('folder','Windows 工具','Windows tools'),pathRow('adb'),pathRow('scrcpy')))
    const transfer = card(el('div',{class:'toolbar'},heading('bookmark','设备与收藏','Devices and favorites'),
                el('div',{class:'row'},button(t('导出到本地','Export to file'),()=>sync('syncExport'),'upload'),
                    button(t('从文件导入','Import from file'),()=>sync('syncImport'),'download'))),
            el('p',{class:'muted'},mobile ?
                t('同步设备、分组、顺序和 Shell 收藏。密码和密钥仅保留在本机。','Sync devices, groups, order and Shell favorites. Passwords and keys stay on this device.') :
                t('同步设备、分组、顺序和 Shell 收藏。密码、密钥和工具路径仅保留在本机。','Sync devices, groups, order and Shell favorites. Passwords, keys and tool paths stay on this PC.')))
    if (mobile) local.append(transfer)
    const sharing = el('div',{class:'stack'},!mobile && transfer,
        card(heading('link','WebDAV 同步','WebDAV sync'),field(t('服务器地址','Server URL'),dav.server),
            el('div',{class:'grid2'},field(t('账号','Account'),dav.account),field(t('应用密码','App password'),dav.password),
                field(t('目录','Directory'),dav.root),field(t('配置名称','Profile'),dav.profile)),
            p.dav.hasPassword ? clear : null,
            el('div',{class:'toolbar dav-actions'},
                button(t('保存设置','Save'),async()=>{await save('settings',config());render();toast(t('已保存','Saved'))},'save','primary'),
                button(t('测试连接','Test'),()=>sync('davTest'),'link'),
                button(t('上传','Upload'),()=>sync('davUpload'),'upload'),
                button(t('下载','Download'),()=>sync('davDownload'),'download'))))
    root.append(
        el('div',{class:'settings-layout'},local,sharing),
        el('section',{class:'card toolbar settings-product'},
            el('img',{src:'icon.png',alt:'',width:42,height:42}),
            el('div',{class:'grow'},
                el('div',{class:'row'},el('h2',{},'RProbeDesk'),el('span',{class:'chip'},version)),
                el('p',{class:'muted'},'Rurikacy · GNU AGPL v3 · '+(mobile?'Android':'Windows x64'))),
            check))
}
