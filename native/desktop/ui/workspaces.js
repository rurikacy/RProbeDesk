import {mobile, state, call, t, deviceName, el, icon, button, action, confirmAction, dialog, toast, input, field, segmented, copy} from './common.js'

let apps, files, prompt
export function resetWorkspaces() {
    prompt?.close()
    for (const page of [apps, files]) {
        if (!page?.job) continue
        call('files.cancel',{job:page.job}).catch(() => {})
        toast(t('连接已结束，请核实原设备上的操作结果','Connection closed. Verify the result on the previous device.'),true)
    }
    apps = {list:null, catalog:{}, user:null, query:'', filter:'all'}
    files = {list:null, dir:'/sdcard', recent:[], history:[]}
}
resetWorkspaces()

async function request(page, op, data) {
    // WebView origins without randomUUID still provide getRandomValues.
    const job = crypto.randomUUID?.() ?? 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g,key=>{
        const n = crypto.getRandomValues(new Uint8Array(1))[0] & 15
        return (key==='x' ? n : (n & 3) | 8).toString(16)
    })
    const poll = async () => {
        try {
            const status = await call('files.progress',{job})
            if (page.job !== job || (page !== apps && page !== files)) return
            page.progress = status
            page.status?.()
            timer = setTimeout(poll,300)
        } catch { /* The original request reports transport errors. */ }
    }
    page.job = job
    let timer = setTimeout(poll,300)
    try {
        return await call(op, {job, target:deviceName(), en:state.prefs.language === 'en', ...data})
    } finally {
        clearTimeout(timer)
        page.job = page.progress = null
        page.status?.()
    }
}

function ask(title, label, value, placeholder, submit, recent = []) {
    const box = input(value, placeholder)
    const choices = recent.map(path => button(path, () => {
        box.value = path
        box.focus()
    }, 'folder', 'ghost'))
    const accept = () => {
        if (!box.value.trim()) return box.focus()
        prompt.close()
        submit(box.value)
    }
    prompt = dialog(title, el('div',{class:'stack'},field(label,box),
        choices.length ? el('div',{class:'ws-recent'},choices) : null), [
        button(t('取消','Cancel'), () => prompt.close()),
        button(t('继续','Continue'), accept, 'arrowRight','primary')
    ])
    box.addEventListener('keydown', e => {
        if (e.key !== 'Enter' || e.isComposing) return
        e.preventDefault()
        accept()
    })
    box.select()
}

async function task(page, label, run) {
    if (page.busy) return
    page.busy = label
    page.error = ''
    page.status?.()
    try {
        await run()
    } catch (e) {
        if (page === apps || page === files) {
            if (String(e) === '已取消') return toast(t('已取消','Cancelled'))
            page.error = String(e).slice(0,1200)
            toast(page.error,true)
        } else if (String(e).includes('暂存')) {
            toast(String(e),true)
        }
    } finally {
        page.busy = ''
        page.status?.()
    }
}

function status(page, panel, message) {
    page.status = () => {
        panel.inert = !!page.busy
        message.hidden = !page.busy && !page.error
        message.className = page.busy ? 'ws-progress' : 'ws-error'
        if (!page.progress) {
            message.textContent = page.busy || page.error || ''
            return
        }
        const {phase, done, total, cancelled} = page.progress
        const label = {read:t('读取 APK','Reading APK'),upload:t('上传','Uploading'),download:t('下载','Downloading')}[phase]
        const cancel = button(t('取消','Cancel'),() => call('files.cancel',{job:page.job}).catch(e => toast(e,true)), 'close')
        cancel.disabled = cancelled
        const text = label + ' · ' + bytes(done) + (total ? ' / ' + bytes(total) : '')
        message.replaceChildren(el('div',{class:'row'}, text,
            el('progress',{class:'grow',max:total || 1,value:total ? done : null}),cancel))
    }
    page.status()
}

async function loadApps(page) {
    const {user, apps:list} = await call('apps.list')
    if (page !== apps) return
    const previous = page.user === user ? page.catalog : {}
    page.catalog = Object.create(null)
    const pending = []
    for (const app of list) {
        const saved = previous[app.name]
        if (saved?.version === app.version) page.catalog[app.name] = saved
        if (!page.catalog[app.name]?.icon && !app.icon) pending.push(app)
    }
    Object.assign(page, {user, list})
    page.draw?.()
    const query = page.catalogQuery = Symbol()
    loadCatalog(page, query, pending).catch(() => {
        if (page === apps && page.catalogQuery === query)
            toast(t('部分应用图标未能读取，请刷新重试','Some app icons could not be loaded. Refresh to retry.'))
    })
}

async function loadCatalog(page, query, pending) {
    for (let i = 0; i < pending.length; i += 120) {
        const batch = pending.slice(i,i+120)
        const entries = await call('apps.catalog',{user:page.user, packages:batch.map(app => app.name)})
        if (page !== apps || page.catalogQuery !== query) return
        for (const app of batch) {
            const info = entries[app.name]
            if (!info) continue
            page.catalog[app.name] = {...info, version:app.version}
            page.rows?.get(app.name)?.()
        }
        // The current search can gain matches when localized names arrive.
        if (page.query.trim()) page.draw?.()
    }
}

function install(source = {}) {
    const page = apps
    return task(page, t('正在准备并安装 APK…','Preparing APK installation…'), async () => {
        const pkg = await request(page,'apps.install',{user:page.user,...source})
        if (!pkg || page !== apps) return
        toast(t('安装成功','Installed') + ' · ' + pkg)
        await loadApps(page)
    })
}

export function dropApk(path) {
    if (!state.session) return toast(t('请先连接设备','Connect a device first'),true)
    if (!/\.apk$/i.test(path)) return toast(t('请选择 APK 文件','Choose an APK file'),true)
    if (apps.busy) return toast(apps.busy)
    return install({path})
}

async function appAction(page, app, op, label) {
    const warning = op === 'uninstall' ? t('\n将从此用户移除应用及其数据。','\nThis removes the app and its data for this user.')
        : op === 'freeze' ? t('\n冻结后无法启动，应用数据保留。','\nThis disables the app and keeps its data.') : ''
    const user = page.user
    const target = deviceName() + ' · ' + t('Android 用户 ','Android user ') + user
    if (!await confirmAction(label + ' · ' + (page.catalog[app.name]?.label || app.name),
        target + '\n' + app.name + warning) || page !== apps) return
    await task(page, label + ' · ' + app.name, async () => {
        const result = await call('apps.action',{user, name:app.name, action:op})
        if (page !== apps) return
        page.list = result.apps
        page.draw()
        toast(t('已完成','Done') + ' · ' + label)
    })
}

function appCard(page, app) {
    const glyph = el('div',{class:'ws-glyph'})
    const title = el('strong',{class:'ws-label'})
    const fallback = () => glyph.replaceChildren(icon('package'))
    const decorate = () => {
        const info = page.catalog[app.name]
        title.textContent = title.title = info?.label || app.label || app.name
        const png = info?.icon || app.icon
        if (!png) return fallback()
        glyph.replaceChildren(el('img',{alt:'',loading:'lazy',decoding:'async',draggable:false,
            onerror:fallback,src:'data:image/png;base64,' + png}))
    }
    page.rows.set(app.name,decorate)
    decorate()
    const run = (op, title, glyph, cls) => button(title, () => appAction(page,app,op,title),glyph,cls)
    const launch = run('launch',t('启动','Launch'),'play','ws-launch')
    launch.disabled = app.frozen || app.launchable === false
    const extra = el('div',{class:'row ws-extra', hidden:true},
        app.frozen ? run('enable',t('解冻','Enable'),'check') : run('freeze',t('冻结','Freeze'),'freeze'),
        run('uninstall',t('卸载','Uninstall'),'trash','danger'))
    const more = action(t('更多操作','More actions'), () => {
        extra.hidden = !extra.hidden
        more.setAttribute('aria-expanded',String(!extra.hidden))
    },'more')
    const kind = app.system ? t('系统应用','System') : t('用户应用','User')
    return el('article',{class:'ws-app'},
        el('div',{class:'row'},
            glyph,
            el('div',{class:'grow'},title,
                el('code',{class:'ws-label muted',title:app.name},app.name))),
        el('div',{class:'row ws-meta'},kind + ' · ' + t('版本 ','Version ') + app.version,
            app.frozen ? el('span',{class:'ws-frozen'},t('已冻结','Frozen')) : null),
        el('div',{class:'row ws-actions'},launch,run('stop',t('停止','Stop'),'stop'),
            el('span',{class:'grow'}),action(t('复制包名','Copy package name'),() => copy(app.name),'copy','ghost'),more), extra)
}

export function renderApps(root) {
    const page = apps
    const search = el('input',{type:'search',value:page.query,class:'grow',
        placeholder:t('搜索名称或包名','Search by name or package'),
        oninput:e => {page.query = e.target.value; page.draw()}})
    const filters = el('div')
    const count = el('span',{class:'muted'})
    const message = el('div',{role:'status'})
    const grid = el('div',{class:'ws-apps'})
    const refresh = () => task(page,t('读取应用…','Reading apps…'),() => loadApps(page))
    const fromUrl = () => ask(t('从链接安装','Install from URL'), t('APK 直链','Direct APK URL'),
        '', 'https://…/app.apk', url => install({url}))
    const panel = el('div',{class:'card stack ws-panel'},
        el('div',{class:'toolbar'},search,
            button(t('安装 APK','Install APK'),() => install(),'package','primary'),
            button(t('从链接安装','Install from URL'),fromUrl,'link'),
            button(t('刷新','Refresh'),refresh,'refresh','ws-refresh')),
        el('div',{class:'toolbar'},filters,el('span',{class:'grow'}),count),grid)
    root.append(message,panel)
    status(page,panel,message)
    const modes = [['all',t('全部','All')],['system',t('系统应用','System')],['user',t('用户应用','User')],['frozen',t('仅已冻结','Frozen')]]
    page.draw = () => {
        filters.replaceChildren(segmented(modes,page.filter,key => {page.filter = key; page.draw()}))
        if (!page.list) return
        const text = page.query.trim().toLowerCase()
        const shown = page.list.filter(app => {
            if (page.filter === 'system' && !app.system || page.filter === 'user' && app.system ||
                page.filter === 'frozen' && !app.frozen) return false
            return app.name.toLowerCase().includes(text) || (page.catalog[app.name]?.label || app.label || '').toLowerCase().includes(text)
        })
        count.textContent = t('Android 用户 ','Android user ') + page.user + ' · ' + shown.length + ' / ' + page.list.length
        page.rows = new Map()
        grid.replaceChildren(...shown.map(app => appCard(page,app)))
        if (!shown.length) grid.append(el('div',{class:'muted'},t('没有匹配的应用','No matching apps')))
    }
    page.draw()
    if (!page.list && !page.busy) refresh()
}

function bytes(size) {
    if (size < 1024) return size + ' B'
    const i = Math.min(Math.floor(Math.log2(size)/10),3)
    return (size / Math.pow(1024,i)).toFixed(1) + [' B',' KiB',' MiB',' GiB'][i]
}

async function readFiles(page, path, back = false) {
    const dir = path.replace(/\/+$/,'') || '/'
    const list = await call('files.list',{dir})
    if (page !== files) return
    if (mobile && dir!==page.dir) {
        if (!back) {
            if (page.history[page.history.length-1]===dir) page.history.pop()
            else page.history.push(page.dir)
        }
        if (state.page==='files') document.querySelector('#scroll').scrollTop = 0
    }
    page.recent = [dir,...page.recent.filter(p => p !== dir)].slice(0,32)
    Object.assign(page,{list,dir})
    page.draw()
}

export function backInFiles() {
    const page = files
    if (!state.session || !page.history.length || page.busy) return false
    const previous = page.history.pop()
    task(page,t('读取目录…','Reading folder…'),() => readFiles(page,previous,true))
    return true
}

function transfer(page, op, label, data = {}) {
    const dir = page.dir
    return task(page,label + '…',async () => {
        const path = await request(page,'files.'+op,{dir,...data})
        if (!path || page !== files) return
        toast(t('已完成','Done') + ' · ' + path)
        if (op !== 'download') await readFiles(page,dir)
    })
}

function fileRow(page, item, browse) {
    const {name,directory,regular,link,size,modified} = item
    const kind = directory ? t('目录','Folder') : regular ? bytes(size) : t('特殊文件','Special file')
    const detail = (link ? t('链接','Link') : kind) + ' · ' + new Date(modified*1000).toLocaleString()
    const download = t('下载','Download')
    const move = t('移动','Move')
    const moveTo = () => ask(move + ' · ' + name, t('目标目录','Destination folder'),page.dir,
        '/sdcard/Download', destination => transfer(page,'move',move,{name,destination}),page.recent)
    const row = el(directory ? 'button' : 'div',{class:'row ws-file'},
        el('span',{class:'ws-glyph'},icon(directory?'folder':'file')),
        el('span',{class:'grow'},el('strong',{class:'ws-label',title:name},name),
            el('span',{class:'muted ws-meta'},detail)))
    if (directory) {
        row.onclick = () => browse((page.dir === '/' ? '' : page.dir) + '/' + name)
        row.append(icon('chevronRight'))
    } else if (regular) {
        row.append(action(download,() => transfer(page,'download',download,{name,size}),'download'),action(move,moveTo,'move'))
    }
    return row
}

export function renderFiles(root) {
    const page = files
    const browse = path => task(page,t('读取目录…','Reading folder…'),() => readFiles(page,path))
    const up = button(t('上一级','Up'),() => browse(page.dir.slice(0,page.dir.lastIndexOf('/')) || '/'),'back')
    const jump = () => ask(t('转到路径','Go to path'),t('设备绝对路径','Absolute device path'),
        page.dir,'/sdcard',browse,page.recent)
    const upload = t('上传','Upload')
    const count = el('span',{class:'muted'})
    const crumbs = el('div',{class:'toolbar ws-crumbs'})
    const grid = el('div',{class:'ws-files'})
    const message = el('div',{role:'status'})
    const panel = el('div',{class:'card stack ws-panel'},crumbs,
        el('div',{class:'toolbar'},up,button(t('转到路径','Go to path'),jump,'folder'),
            button(upload,() => transfer(page,'upload',upload),'upload','primary'),
            button(t('刷新','Refresh'),() => browse(page.dir),'refresh','ws-refresh'),el('span',{class:'grow'}),count),grid)
    root.append(message,panel)
    status(page,panel,message)
    page.draw = () => {
        up.disabled = page.dir === '/'
        crumbs.replaceChildren(button(t('根目录','Root'),() => browse('/'),'home','ghost'))
        const parts = page.dir.split('/').filter(Boolean)
        parts.forEach((part,i) => crumbs.append(icon('chevronRight'),
            button(part,() => browse('/' + parts.slice(0,i+1).join('/')),'','ghost')))
        if (mobile) crumbs.scrollLeft = crumbs.scrollWidth
        if (!page.list) return
        count.textContent = page.list.length + t(' 项',' items')
        grid.replaceChildren(...page.list.map(item => fileRow(page,item,browse)))
        if (!page.list.length) grid.append(el('div',{class:'muted'},t('目录为空','Empty folder')))
    }
    page.draw()
    if (!page.list && !page.busy) browse(page.dir)
}
