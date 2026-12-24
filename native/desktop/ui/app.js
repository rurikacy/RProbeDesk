import {mobile,state,call,t,deviceName,el,icon,button,action,toast,dialog,confirmAction,input,field,select,segmented,copy} from './common.js'
import {renderApps,renderFiles,resetWorkspaces,dropApk,backInFiles} from './workspaces.js'
import {panel,scheduleMonitor} from './panel.js'
import {shell,logs,resetTools,quickLog,logRunning,interruptLogs} from './tools.js'
import {settings} from './settings.js'

const $ = selector => document.querySelector(selector)
const titles = {
    devices:['设备','Devices'],panel:['面板','Dashboard'],apps:['应用','Apps'],
    files:['文件','Files'],shell:['Shell','Shell'],logs:['日志','Logs'],settings:['设置','Settings']
}
const mode = matchMedia('(prefers-color-scheme: dark)')
const compact = matchMedia('(max-width:759px), (max-height:500px)')
let systemBarsDark
let version, connecting, recovery, mirror = false
let dialing
const parked = new Set()
let search = '', filter = {site:'',wifi:''}

function applyPrefs(prefs) {
    state.prefs = prefs
    document.documentElement.lang = t('zh-CN','en')
    const dark = prefs.colorMode === 'dark' || (prefs.colorMode === 'system' && mode.matches)
    document.documentElement.classList.toggle('dark',dark)
    if (mobile && dark !== systemBarsDark) {
        systemBarsDark = dark
        call('theme',{dark})
    }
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
    if (dialing) {
        dialing.cancelled = true
        await call('disconnect',{cancelAttempt:dialing.id})
        return
    }
    if (recovery) {
        const session = recovery
        recovery = connecting = null
        await call('disconnect',{session})
        reset()
        render()
        return
    }
    if (!state.session) return
    const id = state.session
    await call('disconnect')
    if (mobile && recovery===id) recovery = connecting = null
    reset()
    render()
}
async function disconnectForImport() {
    await disconnect()
    if (mobile) {
        await call('disconnect',{clearParked:true})
        parked.clear()
    }
}

let mirrorPending
let mirrorRevision = 0
async function changeMirror(stop = false) {
    const id = state.session
    if (!id || mirrorPending === id) return
    mirrorPending = id
    mirrorRevision++
    try {
        const active = await call(stop ? 'mirrorStop' : 'mirror')
        if (state.session === id) mirror = !stop && active === true
    } catch (error) {
        if (state.session === id) toast(error,true)
    } finally {
        mirrorRevision++
        if (mirrorPending === id) mirrorPending = null
        if (state.session === id) navigation()
    }
}

function navigation() {
    const phone = mobile && compact.matches
    const nav = $('nav')
    const oldSelection = $('aside button.selected')?.getBoundingClientRect()
    const caption = (zh,en) => el('small',{},t(zh,en))
    function link(key) {
        const name = t(...titles[key])
        const label = phone && key==='panel' ? t('面板','Panel') : name
        const b = button(label,()=>open(key),key==='files'?'folder':key,state.page===key?'selected':'ghost')
        if (mobile) {
            b.setAttribute('aria-label',name)
            if (state.page===key) b.setAttribute('aria-current','page')
        }
        if (key === 'devices' && !phone) b.append(el('span',{class:'counter'},state.prefs.devices.length))
        return b
    }
    const keyboard = mobile ? button(t('虚拟键盘','Keyboard'), async () => {
        keyboard.disabled = true
        try { await call('keyboard') }
        catch (error) { toast(error, true) }
        finally { keyboard.disabled = !state.session }
    }, 'keyboard', 'ghost') : null
    if (keyboard) keyboard.disabled = !state.session
    const cast = button(mirror?t('关闭镜像','Stop mirror'):t('打开镜像','Open mirror'),async()=>{
        cast.disabled = true
        await changeMirror(mirror)
    },'monitor','ghost')
    const log = button(logRunning()?t('查看日志','View logs'):t('开始采集','Start logging'),async()=>{
        open('logs')
        if (!logRunning()) await quickLog()
    },'logs','ghost')
    cast.disabled = log.disabled = !state.session
    if (mirrorPending === state.session) cast.disabled = true
    const status = connecting ? (recovery?t('正在重连','Reconnecting'):t('正在连接','Connecting')) + ' · ' + connecting :
        state.active ? deviceName() + (state.active.name ? '  ·  ' + state.active.address : '') : t('未连接设备','Disconnected')
    const indicator = el('span',{class:'indicator '+(connecting?'busy':state.session?'online':'')})
    const target = el('span',{class:'ellipsis',title:status},status)
    const stop = state.session || recovery || dialing ?
        action(dialing?t('取消连接','Cancel connection'):t('断开','Disconnect'),disconnect,'close','ghost') : null
    if (phone) {
        nav.replaceChildren(...['devices','panel','apps','files','shell','logs'].map(link),keyboard)
        $('#bottom').replaceChildren()
        const preferences = link('settings')
        for (const control of [preferences,cast]) {
            control.setAttribute('aria-label',control.textContent)
            control.replaceChildren(control.querySelector('svg'))
            control.classList.add('icon-btn')
        }
        if (mirror) cast.classList.add('selected')
        target.classList.add('grow')
        $('#top').replaceChildren(el('img',{src:'icon.png',width:26,height:26,alt:'RProbeDesk'}),
            indicator,target,stop || '',cast,preferences)
        return
    }
    nav.replaceChildren(
        caption('工作空间','Workspace'),link('devices'),link('panel'),caption('调试工具','Tools'),
        link('apps'),link('files'),link('shell'),link('logs'),...(mobile ? [keyboard] : []),el('hr'),caption('快捷访问','Shortcuts'),cast,log)
    $('#bottom').replaceChildren(link('settings'),
        el('small',{class:'row'},icon('shell'),el('span',{},mobile?t('Android 主控','Android'):t('Windows 主控','Windows')),el('span',{},version)))
    const selected = $('aside button.selected')
    if (oldSelection && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
        const dy = oldSelection.top-selected.getBoundingClientRect().top
        if (Math.abs(dy)>1) selected.animate([
            {transform:Math.abs(dy)<160 ? `translateY(${dy}px)` : 'scale(.94)',opacity:.55},
            {transform:'none',opacity:1}
        ],{pseudoElement:'::before',duration:155,easing:'cubic-bezier(.2,.75,.2,1)'})
    }
    $('#top').replaceChildren(icon('monitor'),el('span',{class:'muted'},t('工作空间','Workspace')),icon('chevronRight'),
        t(...titles[state.page]),el('div',{class:'grow'}),indicator,target,stop || '')
}
function render() {
    navigation()
    const page = state.page
    const title = $('#title')
    title.dataset.view = page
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
    view(root,title,{save,render,grouped,navigation,changeMirror,version,disconnect:page==='settings'?disconnectForImport:disconnect})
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
        mobile ? t('保留当前连接，停止当前任务、日志采集和镜像。','Keep the connection and stop current tasks, logging and mirroring.') :
            t('将断开当前设备并停止采集和镜像。','This will disconnect the current device and stop logs and mirroring.'))) return
    if (connecting) return
    if (!mobile && state.session) await disconnect()
    const session = state.session
    const attempt = mobile ? {id:crypto.getRandomValues(new Uint32Array(3)).join('-')} : null
    if (mobile) {
        dialing = attempt
        if (state.active) parked.add(state.active.id)
        parked.delete(d.id)
        reset()
    }
    connecting = d.label
    render()
    let info
    try {
        info = await call('connect',{session,attempt:attempt?.id,id:d.id,address:d.ip,port:d.port,lastModel:d.model,deviceDigest:d.digest,verifiedEndpoint:d.verifiedEndpoint})
        if (attempt?.cancelled) return
        if (info.confirm || info.review) {
            const answer = await verify(info)
            if (!answer) return
            info = await call('confirm',answer)
        }
        if (attempt?.cancelled) return
        await save('markConnected',{id:d.id,digest:info.deviceDigest || '',model:info.model,verifiedEndpoint:d.address})
        if (attempt?.cancelled) return
        state.session = info.session
        state.active = state.prefs.devices.find(item=>item.id===d.id)
        state.page = 'panel'
        $('#scroll').scrollTop = 0
    } catch (e) {
        if (!attempt?.cancelled) throw e
    } finally {
        dialing = null
        connecting = null
        if (info && !state.session) await call('disconnect',{session:info.session})
        render()
    }
}

function deviceForm(d={}, pairing=false) {
    const ip = input(d.ip,'192.168.1.10')
    const port = input(d.port || (pairing?'':5555),'5555','number')
    const code = input('',t('仅配对时需要','Only for pairing'))
    code.inputMode = 'numeric'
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
    const connected = active || parked.has(d.id)
    const release = async () => {
        if (active) await disconnect()
        else if (parked.has(d.id)) {
            await call('disconnect',{parked:d.id})
            parked.delete(d.id)
            render()
        }
    }
    const edit = async () => {
        if (connected && !await confirmAction(t('编辑设备','Edit device'),t('编辑前需要断开此设备。','Disconnect this device before editing?'))) return
        await release()
        box.close()
        deviceForm(d)
    }
    const remove = async () => {
        if (!await confirmAction(t('移除设备','Remove device'),d.label+' · '+d.address)) return
        await release()
        await save('removeDevice',{id:d.id})
        box.close()
        render()
    }
    const box = dialog(d.label,el('div',{class:'stack'},
        el('code',{},d.address),d.model ? el('p',{},d.model) : null,
        el('p',{class:'muted'},d.last?t('上次连接  ','Last connected  ')+new Date(d.last).toLocaleString():t('尚未连接过','Never connected')),
        button(t('复制地址','Copy address'),()=>{box.close();return copy(d.address)},'copy'),
        parked.has(d.id) ? button(t('断开','Disconnect'),async()=>{await release();box.close()},'close') : null,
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
    const visibleTop = Math.max(top,$('.device-bar')?.getBoundingClientRect().bottom ?? top)
    const rows = [...list.children], row = rows[index]
    const boxes = rows.map(child=>child.getBoundingClientRect())
    const active = boxes[index], first = boxes[0], last = boxes[boxes.length-1]
    const offsetRow = (item,dy) => {item.style.transform = dy ? 'translateY('+dy+'px)' : ''}
    let y = event.clientY, target = index, frame
    list.classList.add('reordering')
    let hold
    if (mobile) {
        hold = setTimeout(()=>{
            hold = null
            if (!list.isConnected) return finish()
            row.classList.add('lifted')
        },450)
    }

    // Use the original midpoints, never the animated positions of the neighbours.
    function position() {
        const delta = y-event.clientY + area.scrollTop-start
        const dy = Math.max(first.top-active.top,Math.min(delta,last.bottom-active.bottom))
        offsetRow(row,dy)
        let next = index
        while (next+1<rows.length && active.bottom+dy > boxes[next+1].top+boxes[next+1].height/2) next++
        while (dy<0 && next>0 && active.top+dy < boxes[next-1].top+boxes[next-1].height/2) next--
        if (target===next) return
        target = next
        rows.forEach((child,i)=>{
            if (i!==index) offsetRow(child,i>index && i<=target ? -active.height : i<index && i>=target ? active.height : 0)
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
        if (hold) clearTimeout(hold)
        for (const [type,handler] of Object.entries(handlers)) window.removeEventListener(type,handler)
        cancelAnimationFrame(frame)
        if (grip.hasPointerCapture(event.pointerId)) grip.releasePointerCapture(event.pointerId)
        try {
            if (!frame || !list.isConnected) return
            if (e?.type==='pointerup') {
                y = e.clientY
                position()
            } else {
                target = index
                rows.forEach(child=>offsetRow(child,0))
            }
            row.classList.remove('lifted')
            const offset = target>index ? boxes[target].bottom-active.bottom : boxes[target].top-active.top
            offsetRow(row,offset)
            const settled = Promise.allSettled((list.getAnimations?.({subtree:true}) || [])
                .filter(a=>a.transitionProperty==='transform').map(a=>a.finished))
            if (target===index) await settled
            else await move(index,target,settled)
        } finally {
            rows.forEach(child=>offsetRow(child,0))
            row.classList.remove('lifted')
            list.classList.remove('reordering')
        }
    }
    function track(e) {
        if (e.pointerId!==event.pointerId) return
        if (hold) {
            if (Math.hypot(e.clientX-event.clientX,e.clientY-event.clientY)>8) finish()
            return
        }
        y = e.clientY
        if (!frame && Math.abs(y-event.clientY)>=4) {
            row.classList.add('lifted')
            tick()
        }
    }
    // Older WebViews ignore the signal option of addEventListener.
    const handlers = {pointermove:track,pointerup:finish,pointercancel:finish,lostpointercapture:finish,blur:finish,resize:finish,
        keydown:e=>{if (e.key==='Escape') finish()}}
    if (mobile) {
        handlers['android-back'] = finish
        handlers.pointerdown = e=>{if (e.pointerId!==event.pointerId) finish()}
    }
    for (const [type,handler] of Object.entries(handlers)) window.addEventListener(type,handler)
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
            const grip = action(mobile ? t('长按后拖动排序','Hold to reorder') :
                t('拖动排序，也可用上下键','Drag to reorder or use arrow keys'),null,'grip','ghost grip')
            const row = el('div',{class:'record'+(op==='reorderDevices' && state.active?.id===item.id?' active':'')},grip,...draw(item))
            grip.onkeydown = e => {
                if (['ArrowUp','ArrowDown'].includes(e.key)) {
                    e.preventDefault()
                    if (!$('.records.reordering')) move(index,index+(e.key==='ArrowDown'?1:-1))
                }
            }
            grip.onpointerdown = e=>dragRecord(e,list,index,move)
            if (mobile) {
                // WebView decides touch-action at touchstart. Block scrolling only after the hold.
                grip.addEventListener('touchmove',e=>{
                    if (row.classList.contains('lifted') && e.cancelable) e.preventDefault()
                },{passive:false})
                grip.oncontextmenu = e=>e.preventDefault()
            }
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
                button(connecting===d.label?t('连接中…','Connecting…'):parked.has(d.id)?t('切换','Switch'):t('连接','Connect'),()=>connect(d),'','selected')
            connectButton.disabled = !!connecting
            const tags = ['site','wifi'].filter(key=>key!==grouping).map(key=>
                d[key]?el('span',{class:'chip ellipsis '+key,title:d[key]},d[key]):null)
            return [
                !mobile && el('span',{class:'glyph'},icon('devices')),
                el('div',{class:'grow',title:d.label},el('strong',{class:'ellipsis'},d.label),
                    el('code',{class:'ellipsis'},d.name ? d.address : d.model || t('未命名','Unnamed')),
                    mobile && tags.some(Boolean) && el('div',{class:'row device-tags'},...tags)),
                ...(mobile ? [] : tags.map(tag=>el('div',{class:'meta'},tag))),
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

function updateParked(info) {
    const ids = info?.parked || []
    if (ids.length===parked.size && ids.every(id=>parked.has(id))) return false
    parked.clear()
    for (const id of ids) parked.add(id)
    return true
}
async function status() {
    const id = state.session
    const revision = mirrorRevision
    if ((!id && !parked.size) || connecting || (mobile && document.hidden)) return
    const info = await call('status')
    if (id !== state.session || connecting) return
    if (mobile && (!id || info) && updateParked(info) && state.page==='devices') render()
    if (!id) return
    if (!info) {
        await recover(id, state.active)
    } else if (revision === mirrorRevision && mirrorPending !== id && mirror !== info.mirror) {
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
    const delays = [1000,3000,7000]
    for (let i=0; i<delays.length; i++) {
        const delay = delays[i]
        await new Promise(done=>setTimeout(done,delay))
        while (mobile && document.hidden && recovery===id) {
            await new Promise(done=>document.addEventListener('visibilitychange',done,{once:true}))
        }
        if (recovery!==id) return
        if (document.hidden) continue
        let info
        try {
            info = await call('reconnect',{session:id,rediscover:delay>1000})
        } catch {
            if (mobile && document.hidden) i--
            continue
        }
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
    if (mobile) updateParked(info)
    if (info?.session) {
        const active = state.prefs.devices.find(d=>d.id===info.id && (!mobile || d.address===info.serial))
        if (info.confirm || info.review || !active) await call('disconnect',{session:info.session})
        else {state.active=active;state.session=info.session;mirror=info.mirror}
    }
    render()
    if (!mobile) await window.__TAURI__.event.listen('tauri://drag-drop',({payload})=>{
        if (state.page==='apps' && payload.paths.length===1) dropApk(payload.paths[0])
    })
    setInterval(status,2000)
}
if (mobile) {
    document.addEventListener('visibilitychange',status)
    // Android 11 can ship a WebView older than replaceChildren and inert.
    if (!Element.prototype.replaceChildren) Object.defineProperty(Element.prototype,'replaceChildren',{
        value(...nodes) {this.textContent = '';this.append(...nodes)}
    })
    if (!('inert' in HTMLElement.prototype)) Object.defineProperty(HTMLElement.prototype,'inert',{
        set(value) {this.toggleAttribute('inert',value)}, get() {return this.hasAttribute('inert')}
    })
    compact.addEventListener('change',()=>{if (state.prefs.devices) navigation()})
    window.addEventListener('android-back',()=>{
        const modals = document.querySelectorAll('dialog[open]')
        if (modals.length) return modals[modals.length-1].close()
        if ($('.records.reordering')) return
        if (state.page==='files' && backInFiles()) return
        if (state.page!=='devices') return open('devices')
        call('background')
    })
}
window.onunhandledrejection = e => {e.preventDefault();toast(e.reason,true)}
window.onerror = message => toast(message,true)
start().catch(e=>$('#page').replaceChildren(el('div',{class:'card danger'},String(e))))
