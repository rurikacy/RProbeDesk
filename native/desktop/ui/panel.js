import {mobile,state,t,deviceName,el,button,icon,input,call,copy,toast} from './common.js'
import {addSample,sampleDelay,trend,WINDOW_MS} from './trends.js'

const labels = {
    '硬件与显示':'Hardware & display','Android 与构建':'Android & build','网络与安装策略':'Network & installation policy',
    '电源':'Power','电池':'Battery','电池温度':'Battery temperature','Wi-Fi 链路':'Wi-Fi link','内核与安全':'Kernel & security',
    'Android 系统属性':'Android system properties','内存原始读数':'Memory readings','电池原始读数':'Battery readings','系统功能':'System features',
    '设备':'Device','地址':'Address','型号':'Model','制造商':'Manufacturer','硬件平台':'Platform','分辨率':'Resolution',
    '显示密度 (dpi)':'Display density (dpi)','产品代号':'Product','Android 用户':'Android user','安全补丁':'Security patch',
    '构建编号':'Build ID','构建类型':'Build type','构建指纹':'Build fingerprint','启动验证状态':'Verified boot',
    '加密状态':'Encryption','系统调试标志':'Debuggable','降级更新应用':'App downgrades','MAC 随机化':'MAC randomization',
    '已关闭（设备 MAC）':'Off (device MAC)','已开启（持久随机）':'Persistent','已开启（非持久随机）':'Non-persistent',
    '已开启（自动，当前使用随机 MAC）':'Automatic (randomized)','自动（实际状态未知）':'Automatic (status unknown)',
    '已开启（当前使用随机 MAC）':'Randomized','未知（当前网络未提供策略）':'Unknown (policy unavailable)',
    'ADB 显式请求时允许（可调试系统，仍需满足签名等条件）':'Debuggable system. Explicit request and signature checks required.',
    '普通 ADB 安装仅允许显式请求降级已安装的可调试应用':'Only debuggable apps with an explicit request',
    '未知（无法读取系统调试状态）':'Unknown (debug status unavailable)','支持':'Supported','未知':'Unknown',
    '整机 CPU 不可读':'Unavailable','/proc/stat · 建立基线':'Collecting baseline'
}
const has = (obj,key) => Object.prototype.hasOwnProperty.call(obj,key)
const translate = key => has(labels,key) ? t(key,labels[key]) : key

function groups(sample,details) {
    const facts = sample.facts
    const pick = keys => Object.fromEntries(keys.filter(key=>facts[key]).map(key=>[key,facts[key]]))
    return {
        '硬件与显示':pick(['型号','ABI','制造商','SoC','硬件平台','分辨率','显示密度 (dpi)','产品代号']),
        'Android 与构建':pick(['Android','Android 用户','SDK','安全补丁','构建编号','构建类型','构建指纹']),
        '网络与安装策略':{...pick(['IP','MAC','系统调试标志','启动验证状态','加密状态']),
            'MAC 随机化':details['Wi-Fi 链路']?.['MAC 随机化'],'降级更新应用':details['内核与安全']?.['降级更新应用']},
        '电源':{'电池':sample.power,'电池温度':sample.temp}
    }
}

// One sampler per connection. Deadlines use the start time so ADB latency is
// included in the period and slow devices never receive overlapping probes.
let monitor, timer
function currentMonitor() {
    if (monitor?.id !== state.session) monitor = {id:state.session,history:[],started:-Infinity}
    if (monitor.view && !monitor.view.root.isConnected) monitor.view = null
    return monitor
}
const delay = () => sampleDelay(state.page==='panel',document.hasFocus(),document.hidden)
export function scheduleMonitor() {
    clearTimeout(timer)
    const m = currentMonitor()
    const interval = delay()
    if (!m.id || m.busy || interval===null) return
    const due = m.started+interval
    timer = setTimeout(()=>poll(due),Math.max(0,due-performance.now()))
}
async function poll(due) {
    const m = currentMonitor()
    if (!m.id || m.busy || document.hidden) return
    m.busy = true
    // Absorb normal timer jitter, but never replay missed samples after a pause.
    const now = performance.now()
    m.started = now-due < 50 ? due : now
    try {
        const next = await call('panel')
        if (m !== currentMonitor()) return
        next.time = Date.now()
        addSample(m.history,next)
        m.view?.draw(next)
    } catch (e) {
        if (m === currentMonitor()) m.view?.error(e)
    } finally {
        m.busy = false
        scheduleMonitor()
    }
}
window.addEventListener('focus',scheduleMonitor)
window.addEventListener('blur',scheduleMonitor)
document.addEventListener('visibilitychange',scheduleMonitor)

export function panel(root,title,{save,changeMirror}) {
    const id = state.session
    const active = () => root.isConnected && state.session === id
    const titleText = el('h2',{class:'ellipsis'},deviceName())
    const platform = el('code',{class:'muted'})
    const time = el('span',{class:'sample-time'},t('正在采样…','Sampling…'))
    const m = currentMonitor()
    const history = m.history
    let sample, details = {}

    const screenshot = button(t('截图','Screenshot'),async()=>{
        screenshot.disabled = true
        try {
            const path = await call('screenshot')
            if (path) toast(t('截图已保存','Screenshot saved') + ' · ' + path)
        } finally { screenshot.disabled = false }
    },'camera')
    const mirror = button(mobile?t('打开镜像','Mirror'):t('打开镜像','Open mirror'),async()=>{
        mirror.disabled = true
        try { await changeMirror() } finally { mirror.disabled = false }
    },'monitor','primary')
    const copyInfo = button(t('复制设备信息','Copy device info'),()=>{
        const info = {'设备':deviceName(),'地址':state.active.address,...Object.assign({},...Object.values(groups(sample,details)))}
        copy(Object.entries(info).filter(([,v])=>v).map(([k,v])=>translate(k)+'  '+translate(v)).join('\n'))
    },'copy')
    copyInfo.disabled = true
    root.classList.add('dashboard')
    title.querySelector('h1').classList.remove('grow')
    const identity = el('div',{class:'panel-identity row grow'},titleText,platform)
    title.append(identity,time,screenshot,copyInfo,mirror)

    const meters = el('div',{class:'panel-metrics'})
    const trends = el('div',{class:'panel-trends card'})
    const meter = (name,tint,key) => {
        const value = el('b',{},'—')
        const ring = el('div',{class:'ring','aria-hidden':'true'})
        const note = el('small')
        const tile = el('div',{class:'card metric'},el('strong',{},name),value,ring,note)
        tile.style.setProperty('--tint',tint)
        meters.append(tile)
        let chart
        if (key) {
            const canvas = el('canvas',{'aria-label':name+t('，最近两分钟相对趋势',' relative trend over the last two minutes')})
            canvas.style.color = tint
            chart = trend(canvas,key)
            trends.append(el('div',{class:'chart'},
                el('div',{class:'row'},el('strong',{class:'grow'},name),
                    el('small',{class:'muted'},t('近 2 分钟','Last 2 min'))),
                el('div',{class:'plot','data-empty':t('暂无数据','No data')},canvas)))
        }
        return (percent,description) => {
            const text = percent == null ? '—' : Math.round(percent)+'%'
            if (value.textContent!==text) value.textContent = text
            ring.style.setProperty('--amount',Math.min(100,Math.max(0,percent ?? 0))+'%')
            note.textContent = description || '—'
            note.title = note.textContent
            chart?.(history,delay()===500)
        }
    }
    const cpu = meter('CPU','var(--accent)','cpu')
    const load = meter(t('系统负载','System load'),'var(--amber)','load')
    const gpu = meter('GPU','var(--success)','gpu')
    const memory = meter(t('内存','Memory'),'var(--sky)','memory')
    const disk = meter(t('数据分区','Data partition'),'var(--accent)')
    const battery = meter(t('电池','Battery'),'var(--success)')

    const query = input('',t('搜索参数','Search parameters'),'search')
    const sections = el('div',{class:'stack panel-sections'})
    function showSections() {
        if (!sample) return
        const base = groups(sample,details)
        const search = query.value.trim().toLowerCase()
        const match = key => (key+' '+translate(key)).toLowerCase().includes(search)
        sections.replaceChildren()
        for (const [name,values] of Object.entries({...base,...details})) {
            const all = !search || match(name)
            const items = Object.entries(values).filter(([k,v])=>v && (all || match(k) || match(v)))
            if (!items.length) continue
            const expanded = !!search || (state.prefs.panelGroups?.[name] ?? has(base,name))
            const fields = el('div',{class:'facts'})
            const block = el('details',{open:expanded},el('summary',{},translate(name),
                el('small',{class:'muted'},items.length)),fields)
            function rows() {
                if (fields.childElementCount) return
                for (const [key,value] of items) fields.append(el('div',{class:'row'},
                    el('span',{title:key},translate(key)),el('span',{class:'mono'},translate(value))))
            }
            if (expanded) rows()
            block.ontoggle = () => {
                if (block.open) rows()
                if (!search && block.isConnected && block.open !== (state.prefs.panelGroups?.[name] ?? has(base,name))) {
                    save('settings',{panelGroup:name,expanded:block.open})
                }
            }
            sections.append(block)
        }
        if (!sections.childElementCount) sections.append(el('p',{class:'muted'},t('没有匹配的参数','No matching parameters')))
    }
    query.oninput = showSections
    const refresh = button(t('刷新参数','Refresh details'),async()=>{
        refresh.disabled = true
        try {
            const data = await call('details')
            if (active()) {details = data;showSections()}
        } catch (e) {if (active()) toast(e,true)}
        finally {refresh.disabled = false}
    },'refresh')
    root.append(meters,trends,el('div',{class:'row'},el('div',{class:'search'},icon('search'),query),refresh),sections)

    m.view = {
        root,
        draw(next) {
            next.power = next.batteryText || '—'
            if (state.prefs.language === 'en') next.power = next.power.replace('充电中','Charging').replace('放电中','Discharging').replace('未充电','Not charging').replace('已充满','Full')
            next.temp = next.temperature == null ? '—' : next.temperature.toFixed(1)+' °C'+(next.testBattery?t('（测试电池）',' (test battery)'):'')
            const refreshFacts = next.power !== sample?.power || next.temp !== sample?.temp
            sample = next
            titleText.textContent = state.active.name || next.facts['型号'] || deviceName()
            platform.textContent = 'Android '+next.facts.Android+(next.facts.SDK?' · SDK '+next.facts.SDK:'')
            time.textContent = new Date(next.time).toTimeString().slice(0,8)
            time.title = t('最近采样','Last sample')
            time.className = 'sample-time'
            copyInfo.disabled = false
            cpu(next.cpu,translate(next.cpuSource))
            load(next.load != null && next.cores ? 100*next.load/next.cores : null,
                next.load == null ? null : next.load.toFixed(2)+(next.cores?' · '+next.cores+t(' 核',' cores'):''))
            gpu(next.gpu,t('图形处理器','Graphics processor'))
            memory(next.memory,next.memoryText)
            disk(next.disk,next.diskText)
            battery(next.battery,[next.power.split(' · ')[1],next.temp].filter(Boolean).join(' · '))
            if (refreshFacts) showSections()
        },
        error(e) {
            time.textContent = String(e)
            time.className = 'danger'
        }
    }
    const latest = history[history.length-1]
    if (latest && Date.now()-latest.time < WINDOW_MS) m.view.draw(latest)
    refresh.click()
}
