import {state,call,t,deviceName,el,icon,button,action,toast,dialog,confirmAction,input,field,select,segmented} from './common.js'
import {renderApps,renderFiles,resetWorkspaces,dropApk} from './workspaces.js'
import {panel,scheduleMonitor} from './panel.js'
import {shell,logs,resetTools,quickLog,logRunning,interruptLogs} from './tools.js'
import {settings} from './settings.js'

const $ = selector => document.querySelector(selector)
const titles = {
    devices:['设备','Devices'],panel:['面板','Dashboard'],apps:['应用','Apps'],
    files:['文件','Files'],shell:['Shell','Shell'],logs:['日志','Logs'],settings:['设置','Settings']
}
const mode = matchMedia('(prefers-color-scheme: dark)')
let version, connecting, recovery, mirror = false
let search = '', filter = {site:'',wifi:''}

function applyPrefs(prefs) {
    state.prefs = prefs
    document.documentElement.lang = t('zh-CN','en')
    document.documentElement.classList.toggle('dark',prefs.colorMode === 'dark' || (prefs.colorMode === 'system' && mode.matches))
}
mode.onchange = () => applyPrefs(state.prefs)
async function save(op, values) {
    applyPrefs(await call(op, values))
    if (state.active) state.active = state.prefs.devices.find(d=>d.id === state.active.id) || state.active
}
function open(page) {
    state.page = page
    $('#scroll').scrollTop = 0
    render()
}
function reset() {
    state.session = state.active = null
    mirror = false
    resetTools()
    resetWorkspaces()
}
async function disconnect() {
    if (recovery) {
        const session = recovery
        recovery = connecting = null
        await call('disconnect',{session})
        reset()
        render()
        return
    }
    if (!state.session) return
    await call('disconnect')
    reset()
    render()
}

function navigation() {
    const nav = $('nav')
    const oldSelection = $('aside button.selected')?.getBoundingClientRect()
    const caption = (zh,en) => el('small',{},t(zh,en))
    function link(key) {
        const b = button(t(...titles[key]),()=>open(key),key==='files'?'folder':key,state.page===key?'selected':'ghost')
        if (key === 'devices') b.append(el('span',{class:'counter'},state.prefs.devices.length))
        return b
    }
    const cast = button(mirror?t('关闭镜像','Stop mirror'):t('打开镜像','Open mirror'),async()=>{
        cast.disabled = true
        try {
            await call(mirror?'mirrorStop':'mirror')
            mirror = !mirror
        } finally { navigation() }
    },'monitor','ghost')
    const log = button(logRunning()?t('查看日志','View logs'):t('开始采集','Start logging'),async()=>{
        open('logs')
        if (!logRunning()) await quickLog()
    },'logs','ghost')
    cast.disabled = log.disabled = !state.session
    nav.replaceChildren(
        caption('工作空间','Workspace'),link('devices'),link('panel'),caption('调试工具','Tools'),
        link('apps'),link('files'),link('shell'),link('logs'),el('hr'),caption('快捷访问','Shortcuts'),cast,log)
    $('#bottom').replaceChildren(link('settings'),
        el('small',{class:'row'},icon('shell'),el('span',{},t('Windows 主控','Windows')),el('span',{},version)))
    const selected = $('aside button.selected')
    if (oldSelection && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
        const dy = oldSelection.top-selected.getBoundingClientRect().top
        if (Math.abs(dy)>1) selected.animate([
            {transform:Math.abs(dy)<160 ? `translateY(${dy}px)` : 'scale(.94)',opacity:.55},
            {transform:'none',opacity:1}
        ],{pseudoElement:'::before',duration:155,easing:'cubic-bezier(.2,.75,.2,1)'})
    }
    const status = connecting ? (recovery?t('正在重连','Reconnecting'):t('正在连接','Connecting')) + ' · ' + connecting :
        state.active ? deviceName() + (state.active.name ? '  ·  ' + state.active.address : '') : t('未连接设备','Disconnected')
    $('#top').replaceChildren(icon('monitor'),el('span',{class:'muted'},t('工作空间','Workspace')),icon('chevronRight'),
        t(...titles[state.page]),el('div',{class:'grow'}),el('span',{class:'indicator '+(connecting?'busy':state.session?'online':'')}),
        el('span',{class:'ellipsis',title:status},status),state.session || recovery ? action(t('断开','Disconnect'),disconnect,'close','ghost') : '')
}
function render() {
    navigation()
    const page = state.page
    const title = $('#title')
    title.inert = false
    title.replaceChildren(el('h1',{class:'grow'},t(...titles[page])))
    const previous = $('#page')
    const root = el('section',{id:'page','data-view':page})
    if (previous.dataset.view!==page) root.classList.add('enter')
    previous.replaceWith(root)
    scheduleMonitor()
    if (!state.session && ['apps','files','panel'].includes(page)) {
        root.append(el('div',{class:'card empty'},icon('devices'),
            el('h2',{},recovery ? t('正在核对原设备并重连…','Verifying the original device…') : t('请先连接设备','Connect a device first')),
            recovery ? button(t('取消重连','Cancel reconnection'),disconnect,'close') :
                button(t('前往设备','View devices'),()=>open('devices'),'arrowRight','primary')))
        return
    }
    const view = {devices,panel,apps:renderApps,files:renderFiles,shell,logs,settings}[page]
    view(root,title,{save,render,grouped,navigation,version,disconnect})
}

function verify(info) {
    return new Promise(resolve => {
        const code = input('','00000000')
        code.maxLength = 8
        code.inputMode = 'numeric'
        const accept = () => {
            if (info.confirm && !/^\d{8}$/.test(code.value)) return code.focus()
            box.close('verified')
        }
        const box = dialog(t('核对目标设备','Verify device'),el('div',{class:'stack'},
            info.review ? el('p',{class:'message'},info.review) : el('strong',{},info.model,' · ',info.serial),
            info.confirm ? field(t('输入目标设备通知栏中的八位数字','Enter the 8 digits from the device notification'),code) : null
        ),[button(t('取消','Cancel'),()=>box.close()),button(t('确认连接','Confirm connection'),accept,'check','primary')])
        box.onclose = () => resolve(box.returnValue==='verified' ? {session:info.session,code:code.value,accept:true} : null)
        if (info.confirm) {
            code.focus()
            code.onkeydown = e => {if (e.key === 'Enter') accept()}
        }
    })
}
async function connect(d) {
    if (connecting) return
    if (state.active?.id === d.id) return open('panel')
    if (state.session && !await confirmAction(t('切换设备','Switch device'),
        t('将断开当前设备并停止采集和镜像。','This will disconnect the current device and stop logs and mirroring.'))) return
    if (state.session) await disconnect()
    connecting = d.label
    render()
    let info
    try {
        info = await call('connect',{id:d.id,address:d.ip,port:d.port,lastModel:d.model,deviceDigest:d.digest,verifiedEndpoint:d.verifiedEndpoint})
        if (info.confirm || info.review) {
            const answer = await verify(info)
            if (!answer) return
            info = await call('confirm',answer)
        }
        await save('markConnected',{id:d.id,digest:info.deviceDigest || '',model:info.model,verifiedEndpoint:d.address})
        state.session = info.session
        state.active = state.prefs.devices.find(item=>item.id===d.id)
        state.page = 'panel'
        $('#scroll').scrollTop = 0
    } finally {
        connecting = null
        if (info && !state.session) await call('disconnect',{session:info.session})
        render()
    }
}

function deviceForm(d={}, pairing=false) {
    const ip = input(d.ip,'192.168.1.10')
    const port = input(d.port || (pairing?'':5555),'5555','number')
    const code = input('',t('仅配对时需要','Only for pairing'))
    code.maxLength = 6
    const name = input(d.name), site = input(d.site), wifi = input(d.wifi)
    const body = el('div',{class:'stack'},
        el('div',{class:'grid2'},field(t('IP 地址','IP address'),ip),field(pairing?t('配对或连接端口','Pairing or connection port'):t('连接端口','Connection port'),port)),
        pairing ? field(t('六位配对码','Six-digit pairing code'),code) : null,
        pairing ? el('p',{class:'muted'},t('配对成功后请改用无线调试主页的连接端口。直接连接时配对码留空。','Use the connection port after pairing. Leave the code empty for a direct connection.')) : null,
        field(t('设备备注','Device name'),name),el('div',{class:'grid2'},field(t('场地','Site'),site),field('WiFi',wifi)))
    async function submit(start) {
        if (box.busy) return
        box.busy = true
        box.querySelector('footer').inert = true
        try {
            if (pairing && code.value.trim()) {
                await call('pair',{address:ip.value.trim(),port:Number(port.value),code:code.value.trim()})
                box.close()
                toast(t('配对成功，请选择连接端口','Paired. Choose the connection port.'))
                discover(ip.value.trim())
                return
            }
            await save('saveDevice',{id:d.id,ip:ip.value,port:port.value,name:name.value,site:site.value,wifi:wifi.value})
            box.close()
            search = filter.site = filter.wifi = ''
            render()
            if (start) await connect(state.prefs.devices.find(item=>item.id===state.prefs.selected))
        } finally {
            box.busy = false
            box.querySelector('footer').inert = false
        }
    }
    const box = dialog(pairing?t('配对设备','Pair device'):d.id?t('编辑设备','Edit device'):t('添加设备','Add device'),body,[
        button(t('取消','Cancel'),()=>box.close()),
        !pairing ? button(t('保存','Save'),()=>submit(false),'save') : null,
        button(pairing?t('配对或连接','Pair or connect'):t('保存并连接','Save and connect'),()=>submit(true),'link','primary')
    ])
    if (d.ip && pairing) code.focus()
    else if (d.id) name.focus()
    else ip.focus()
}
function discover(preferredIp) {
    const body = el('div',{class:'stack'},el('p',{class:'muted'},t('正在发现局域网中的无线调试服务…','Searching for local wireless debugging services…')))
    const box = dialog(t('发现设备','Discover devices'),body,[
        button(t('手动配对','Pair manually'),()=>{box.close();deviceForm({ip:preferredIp},true)}),
        button(t('关闭','Close'),()=>box.close())
    ],true)
    async function refresh() {
        if (!box.open) return
        try {
            const results = await call('discover')
            if (!box.open) return
            results.sort((a,b)=>Number(b.address===preferredIp)-Number(a.address===preferredIp))
            body.replaceChildren(el('p',{class:'muted'},t('请在目标设备上开启无线调试，需要配对时打开配对码弹窗。','Enable wireless debugging on the device. Open the pairing code prompt if needed.')))
            if (!results.length) body.append(el('p',{},t('正在搜索可用设备…','Searching for devices…')))
            for (const row of results) {
                const choose = () => {
                    box.close()
                    const d = {ip:row.address,port:row.port}
                    const saved = state.prefs.devices.find(item=>item.ip===d.ip && item.port===d.port)
                    if (row.pairing) deviceForm(d,true)
                    else if (saved) connect(saved)
                    else deviceForm(d)
                }
                body.append(el('div',{class:'row card'},icon('wifi'),
                    el('div',{class:'grow'},el('b',{},row.address,' · ',row.port),el('div',{class:'muted ellipsis'},row.name)),
                    button(row.pairing?t('配对','Pair'):t('连接','Connect'),choose,'','selected')))
            }
        } catch (e) {body.replaceChildren(el('p',{class:'danger'},String(e)))}
        if (box.open) setTimeout(refresh,2000)
    }
    refresh()
}

function deviceActions(d) {
    const active = state.active?.id === d.id
    const edit = async () => {
        if (active && !await confirmAction(t('编辑设备','Edit device'),t('编辑前需要断开此设备。','Disconnect this device before editing?'))) return
        if (active) await disconnect()
        box.close()
        deviceForm(d)
    }
    const remove = async () => {
        if (!await confirmAction(t('移除设备','Remove device'),d.label+' · '+d.address)) return
        if (active) await disconnect()
        await save('removeDevice',{id:d.id})
        box.close()
        render()
    }
    const box = dialog(d.label,el('div',{class:'stack'},
        el('code',{},d.address),d.model ? el('p',{},d.model) : null,
        el('p',{class:'muted'},d.last?t('上次连接  ','Last connected  ')+new Date(d.last).toLocaleString():t('尚未连接过','Never connected')),
        button(t('复制地址','Copy address'),async()=>{await navigator.clipboard.writeText(d.address);box.close();toast(t('已复制','Copied'))},'copy'),
        button(t('编辑','Edit'),edit,'edit'),button(t('移除','Remove'),remove,'trash','danger')))
}
function filterDialog() {
    const picker = (key) => select([['',t('全部','All')],...[...new Set(state.prefs.devices.map(d=>d[key]).filter(Boolean))].map(s=>[s,s])],filter[key])
    const site = picker('site'), wifi = picker('wifi')
    const box = dialog(t('筛选设备','Filter devices'),el('div',{class:'stack'},field(t('场地','Site'),site),field('WiFi',wifi)),[
        button(t('重置','Reset'),()=>{filter={site:'',wifi:''};box.close();render()}),
        button(t('应用筛选','Apply'),()=>{filter={site:site.value,wifi:wifi.value};box.close();render()},'check','primary')])
}

// Native WebView file drops are reserved for APKs. Reorder using the handle within one group.
function dragRecord(event,list,index,move) {
    if (event.button!==0 || !event.isPrimary || list.childElementCount<2 || $('.records.reordering')) return
    const grip = event.currentTarget
    grip.setPointerCapture(event.pointerId)
    const area = $('#scroll'), start = area.scrollTop
    const {top,bottom} = area.getBoundingClientRect()
    const visibleTop = $('.device-bar')?.getBoundingClientRect().bottom ?? top
    const rows = [...list.children], row = rows[index]
    const boxes = rows.map(child=>child.getBoundingClientRect())
    const active = boxes[index], first = boxes[0], last = boxes.at(-1)
    const events = new AbortController(), options = {signal:events.signal}
    let y = event.clientY, target = index, frame
    list.classList.add('reordering')

    // Use the original midpoints, never the animated positions of the neighbours.
    function position() {
        const delta = y-event.clientY + area.scrollTop-start
        const dy = Math.max(first.top-active.top,Math.min(delta,last.bottom-active.bottom))
        row.style.translate = `0 ${dy}px`
        let next = index
        while (next+1<rows.length && active.bottom+dy > boxes[next+1].top+boxes[next+1].height/2) next++
        while (dy<0 && next>0 && active.top+dy < boxes[next-1].top+boxes[next-1].height/2) next--
        if (target===next) return
        target = next
        rows.forEach((child,i)=>{
            if (i!==index) child.style.translate = i>index && i<=target ? `0 ${-active.height}px`
                : i<index && i>=target ? `0 ${active.height}px` : ''
        })
    }
    function tick() {
        if (!list.isConnected) return finish()
        const offset = area.scrollTop-start
        if (y<visibleTop+36 && first.top-offset<visibleTop) area.scrollTop -= 10
        else if (y>bottom-36 && last.bottom-offset>bottom) area.scrollTop += 10
        position()
        frame = requestAnimationFrame(tick)
    }
    async function finish(e) {
        if (e?.pointerId!=null && e.pointerId!==event.pointerId) return
        events.abort()
        cancelAnimationFrame(frame)
        if (grip.hasPointerCapture(event.pointerId)) grip.releasePointerCapture(event.pointerId)
        try {
            if (!frame || !list.isConnected) return
            if (e?.type==='pointerup') {
                y = e.clientY
                position()
            } else {
                target = index
                rows.forEach(child=>child.style.translate='')
            }
            row.classList.remove('lifted')
            const offset = target>index ? boxes[target].bottom-active.bottom : boxes[target].top-active.top
            row.style.translate = `0 ${offset}px`
            const settled = Promise.allSettled(list.getAnimations({subtree:true})
                .filter(a=>a.transitionProperty==='translate').map(a=>a.finished))
            if (target===index) await settled
            else await move(index,target,settled)
        } finally {
            rows.forEach(child=>child.style.translate='')
            row.classList.remove('lifted')
            list.classList.remove('reordering')
        }
    }
    window.addEventListener('pointermove',e=>{
        if (e.pointerId!==event.pointerId) return
        y = e.clientY
        if (!frame && Math.abs(y-event.clientY)>=4) {
            row.classList.add('lifted')
            tick()
        }
    },options)
    for (const type of ['pointerup','pointercancel','lostpointercapture','blur','resize']) window.addEventListener(type,finish,options)
    window.addEventListener('keydown',e=>{ if (e.key==='Escape') finish() },options)
}

function grouped(items,key,op,draw) {
    const groups = new Map()
    for (const item of items) {
        const name = item[key] || ''
        if (!groups.has(name)) groups.set(name,[])
        groups.get(name).push(item)
    }
    const parts = []
    for (const [name, group] of groups) {
        const list = el('div',{class:'records'})
        const move = async (from,to,settled) => {
            if (from===to || to<0 || to>=group.length) return
            const ids = group.map(item=>item.id)
            ids.splice(to,0,ids.splice(from,1)[0])
            list.inert = true
            try {
                await Promise.all([save(op,{ids}),settled])
                if (list.isConnected) render()
            } finally { list.inert = false }
        }
        group.forEach((item,index)=>{
            const grip = action(t('拖动排序，也可用上下键','Drag to reorder or use arrow keys'),null,'grip','ghost grip')
            const row = el('div',{class:'record'+(state.active?.id===item.id?' active':'')},grip,...draw(item))
            grip.onkeydown = e => {
                if (['ArrowUp','ArrowDown'].includes(e.key)) {
                    e.preventDefault()
                    if (!$('.records.reordering')) move(index,index+(e.key==='ArrowDown'?1:-1))
                }
            }
            grip.onpointerdown = e=>dragRecord(e,list,index,move)
            list.append(row)
        })
        const header = key ? el('div',{class:'row group-title'},icon('bookmark'),el('b',{},name || t('未设置','Unassigned')),
            el('span',{class:'grow'}),el('span',{class:'muted'},group.length,t(op==='reorderDevices'?' 台设备':' 条命令',op==='reorderDevices'?' devices':' commands'))) : null
        parts.push(el('div',{},header,list))
    }
    return parts
}

function devices(root, title) {
    const add = () => deviceForm()
    title.append(button(t('发现设备','Discover'),()=>discover(),'wifi','primary'),
        button(t('配对','Pair'),()=>deviceForm({},true),'link'),button(t('添加','Add'),add,'plus'))
    const grouping = state.prefs.deviceGrouping
    const query = input(search,t('搜索备注、IP 或端口','Search name, IP or port'),'search')
    const list = el('div',{class:'stack'})
    const controls = el('div',{class:'toolbar card device-bar'},el('div',{class:'search'},icon('search'),query),
        button(t('筛选','Filter'),filterDialog,'filter',filter.site || filter.wifi?'selected':''),
        el('span',{class:'muted'},t('分组','Group')),
        segmented([['none',t('不分组','None')],['site',t('按场地','Site')],['wifi',t('按 WiFi','WiFi')]],grouping,async deviceGrouping=>{
            await save('settings',{deviceGrouping});render()
        }))
    function draw() {
        search = query.value
        const filtered = state.prefs.devices.filter(d=>
            (!filter.site || d.site===filter.site) && (!filter.wifi || d.wifi===filter.wifi) &&
            [d.name,d.address,d.model,d.wifi,d.site].join(' ').toLowerCase().includes(search.trim().toLowerCase()))
        const parts = grouped(filtered,grouping==='none'?null:grouping,'reorderDevices',d=>{
            const active = state.active?.id === d.id
            const connectButton = active ? button(t('断开','Disconnect'),disconnect) :
                button(connecting===d.label?t('连接中…','Connecting…'):t('连接','Connect'),()=>connect(d),'','selected')
            connectButton.disabled = !!connecting
            return [
                el('span',{class:'glyph'},icon('devices')),
                el('div',{class:'grow',title:d.label},el('strong',{class:'ellipsis'},d.label),
                    el('code',{class:'ellipsis'},d.name ? d.address : d.model || t('未命名','Unnamed'))),
                ...['site','wifi'].filter(key=>key!==grouping).map(key=>el('div',{class:'meta'},
                    d[key]?el('span',{class:'chip ellipsis '+key,title:d[key]},d[key]):null)),
                connectButton,action(t('更多','More'),()=>deviceActions(d),'more')]
        })
        list.replaceChildren(...parts)
        if (!parts.length) list.append(el('div',{class:'card empty'},icon('devices'),
            el('h2',{},state.prefs.devices.length?t('没有符合条件的设备','No matching devices'):t('还没有设备','No saved devices')),
            state.prefs.devices.length ? button(t('清除筛选','Clear filters'),()=>{filter.site=filter.wifi=search='';render()}) :
                button(t('添加设备','Add device'),add,'plus','primary')))
    }
    query.oninput = draw
    draw()
    root.append(controls,list)
    root.inert = title.inert = !!connecting
}

async function status() {
    const id = state.session
    if (!id || connecting) return
    const info = await call('status')
    if (id !== state.session) return
    if (!info) {
        await recover(id, state.active)
    } else if (mirror !== info.mirror) {
        mirror = info.mirror
        navigation()
    }
}
async function recover(id, device) {
    recovery = id
    connecting = device.label
    const resume = interruptLogs()
    state.session = state.active = null
    mirror = false
    resetWorkspaces()
    render()
    for (const delay of [1000,3000,7000]) {
        await new Promise(done=>setTimeout(done,delay))
        if (recovery!==id) return
        if (document.hidden) continue
        let info
        try {
            info = await call('reconnect',{session:id,rediscover:delay>1000})
        } catch {continue}
        if (recovery!==id) {
            await call('disconnect',{session:info.session})
            return
        }
        recovery = connecting = null
        state.session = info.session
        state.active = device
        if (info.port!==device.port) {
            try {
                await save('markConnected',{id:device.id,ip:device.ip,port:info.port,verifiedEndpoint:info.serial})
            } catch (e) {await disconnect();throw e}
        }
        render()
        toast(t('已重新连接','Reconnected')+' · '+device.label)
        if (resume) await quickLog()
        return
    }
    if (recovery===id) {
        await disconnect()
        toast(t('设备连接已中断，请手动核对设备并连接。','Disconnected. Verify the device and reconnect.'),true)
    }
}
async function start() {
    version = await call('version')
    applyPrefs(await call('load'))
    const info = await call('status')
    if (info) {
        const active = state.prefs.devices.find(d=>d.id===info.id)
        if (info.confirm || info.review || !active) await call('disconnect',{session:info.session})
        else {state.active=active;state.session=info.session;mirror=info.mirror}
    }
    render()
    await window.__TAURI__.event.listen('tauri://drag-drop',({payload})=>{
        if (state.page==='apps' && payload.paths.length===1) dropApk(payload.paths[0])
    })
    setInterval(status,2000)
}
window.onunhandledrejection = e => {e.preventDefault();toast(e.reason,true)}
window.onerror = message => toast(message,true)
start().catch(e=>$('#page').replaceChildren(el('div',{class:'card danger'},String(e))))
