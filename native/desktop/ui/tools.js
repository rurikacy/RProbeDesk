import {mobile,state,call,t,deviceName,el,button,action,toast,dialog,confirmAction,input,field,select,segmented,toggle,copy,icon} from './common.js'

let terminal, capture
export function resetTools() {
    terminal = {draft:'',history:[],busy:false,stdout:'',stderr:'',code:null}
    capture = {rows:[],after:0,running:false,paused:false,follow:true,buffers:['main','system','crash'],
        level:'',tag:'',pid:'',keyword:'',error:''}
}
resetTools()

export function shell(root,title,{save,render,grouped}) {
    const term = terminal
    const draft = el('textarea',{class:'mono',value:term.draft,spellcheck:false,placeholder:'getprop ro.product.model',
        oninput:e=>term.draft=e.target.value})
    const output = el('div',{class:'output'})
    const status = el('span',{class:'muted'})
    const run = button(t('运行','Run'),()=>execute(draft.value),'play','primary')
    run.title = 'Ctrl + Enter'
    const stop = mobile ? button(t('停止','Stop'),async()=>{
        if (term!==terminal || !term.job || state.session!==term.session) return
        try {await call('shell.cancel',{job:term.job,session:term.session})}
        catch (e) {if (term===terminal && term.busy) toast(e,true)}
    },'stop','danger') : null
    const copyOutput = button(t('复制输出','Copy output'),()=>copy([term.stdout,term.stderr].filter(Boolean).join('\n')),'copy')
    const recent = button(t('最近命令','Recent'),()=>{
        const box = dialog(t('最近命令','Recent'),el('div',{class:'stack'},...term.history.map(cmd=>
            button(cmd,()=>{box.close();fill(cmd)},'shell','recent'))))
    })
    recent.disabled = !term.history.length
    title.append(status)
    term.draw = () => {
        run.disabled = term.busy || !state.session
        if (stop) {run.hidden = term.busy;stop.hidden = !term.busy}
        recent.disabled = !term.history.length
        copyOutput.disabled = !(term.stdout || term.stderr)
        status.textContent = term.busy ? t('执行中…','Running…') : term.cancelled ? t('已取消','Cancelled') :
            term.code==null?'':t('退出码 ','Exit code ')+term.code
        const follow = output.scrollHeight-output.clientHeight-output.scrollTop < 8
        output.replaceChildren(el('pre',{},term.stdout),el('pre',{class:'danger'},term.stderr))
        if (mobile && follow) output.scrollTop = output.scrollHeight
    }
    function fill(command,edit=true) {
        draft.value = term.draft = command
        if (edit) draft.focus()
        else {
            draft.blur()
            draft.scrollIntoView({block:'nearest'})
        }
    }
    async function execute(command) {
        if (term.busy || term!==terminal) return
        if (!state.session) return toast(t('请先连接设备','Connect a device first'))
        if (!command.trim()) return draft.focus()
        fill(command,!mobile)
        term.history = [command,...term.history.filter(c=>c!==command)].slice(0,30)
        const job = mobile ? crypto.getRandomValues(new Uint32Array(4)).join('-') : null
        const session = state.session
        Object.assign(term,{busy:true,job,session,stdout:'',stderr:'',code:null,cancelled:false})
        term.draw()
        const current = () => term===terminal && job===term.job && session===state.session
        const poll = async () => {
            if (!current()) return
            try {
                const part = await call('shell.progress',{job,session})
                if (!current()) return
                if (part) {Object.assign(term,part);term.draw()}
                timer = setTimeout(poll,200)
            } catch { /* The shell request reports transport errors. */ }
        }
        let timer = mobile ? setTimeout(poll,200) : null
        try {
            const reply = await call('shell',mobile ? {command,job,session} : {command})
            if (current()) Object.assign(term,reply)
        } catch (error) {
            if (current()) term.stderr = String(error)
        } finally {
            clearTimeout(timer)
            term.job = null
            term.busy = false
            term.draw()
        }
    }
    draft.onkeydown = e => {
        if (e.ctrlKey && e.key==='Enter') {e.preventDefault();execute(draft.value)}
    }
    function edit(item = {}) {
        const name = el('textarea',{class:'favorite-name-input',rows:2,value:item.name ?? ''})
        const tag = input(item.tag)
        const command = el('textarea',{class:'mono',value:item.text ?? draft.value,spellcheck:false})
        const submit = async () => {
            await save('saveCommand',{id:item.id,name:name.value,text:command.value,tag:tag.value})
            box.close()
            render()
        }
        const remove = async () => {
            if (await confirmAction(t('移除收藏','Remove favorite'),item.name)) {
                await save('removeCommand',{id:item.id})
                box.close()
                render()
            }
        }
        const box = dialog(item.id?t('编辑收藏','Edit favorite'):t('收藏命令','Save command'),
            el('div',{class:'stack'},field(t('名称','Name'),name),field(t('命令','Command'),command),field(t('标签','Tag'),tag)),[
                item.id?action(t('移除','Remove'),remove,'trash','danger'):null,
                item.id?button(t('填入 Shell','Use in Shell'),()=>{box.close();fill(command.value)},'shell'):null,
                button(t('取消','Cancel'),()=>box.close()),button(t('保存','Save'),submit,'save','primary')])
        name.focus()
    }
    const group = state.prefs.groupCommandsByTag
    const favorites = grouped(state.prefs.commands,group?'tag':null,'reorderCommands',item=>[
        el('div',{class:'grow favorite-copy'},el('strong',{},item.name),el('code',{class:'ellipsis',title:item.text},item.text)),
        button(t('运行','Run'),()=>execute(item.text),'','selected'),
        action(t('详情','Details'),()=>edit(item),'edit')])
    root.append(el('div',{class:'shell-grid'},
        el('div',{class:'card stack'},el('div',{class:'row muted'},icon('shell'),
            deviceName() || t('未连接设备','Disconnected')),field(t('设备 Shell 命令','Shell command'),draft),
            el('div',{class:'toolbar'},run,stop,button(t('收藏命令','Save command'),()=>edit(),'bookmark'),recent),
            el('div',{class:'row'},el('span',{class:'grow muted'},t('命令输出','Output')),copyOutput),output),
        el('div',{class:'card stack shell-favorites'},el('div',{class:'toolbar'},el('h2',{class:'grow'},t('收藏','Favorites')),
            segmented([[false,t('不分组','None')],[true,t('按标签','By tag')]],group,async groupCommandsByTag=>{
                await save('settings',{groupCommandsByTag});render()
            })),favorites.length ? favorites : el('p',{class:'muted'},t('暂无收藏命令','No favorites yet')))))
    term.draw()
}

export function logRunning() {return capture.running}
export function interruptLogs() {
    const requested = capture.requested
    capture = {...capture,requested:false,running:false,busy:false,paused:false,pending:null,clearing:null}
    return requested
}
export async function quickLog() {
    if (capture.busy || !state.session || capture.running) return
    const log = capture
    log.busy = true
    try {
        await call('logStart',{buffers:log.buffers})
        Object.assign(log,{rows:[],after:0,running:true,requested:true,paused:false,error:'',pending:null,clearing:null})
    } finally {
        log.busy = false
        if (log===capture) log.render?.()
    }
}

export function logs(root,title,{navigation}) {
    const log = capture
    const box = el('div',{class:'log',tabIndex:0})
    const count = el('span',{class:'muted grow'})
    const levels = 'VDIWEF'
    const level = select([['',t('全部等级','All levels')],...['Verbose','Debug','Info','Warn','Error','Fatal'].map((label,i)=>[levels[i],label+' +'])],
        log.level,e=>{log.level=e.target.value;draw()})
    function filter(key,placeholder) {
        const value = input(log[key],placeholder,'search')
        value.className = 'grow'
        value.oninput = () => {log[key]=value.value;draw()}
        return value
    }
    function matches(row) {
        return (!log.level || (row.level && levels.indexOf(row.level)>=levels.indexOf(log.level))) &&
            row.tag.toLowerCase().includes(log.tag.trim().toLowerCase()) && (!log.pid.trim() || row.pid===log.pid.trim()) &&
            row.text.toLowerCase().includes(log.keyword.trim().toLowerCase())
    }
    function draw() {
        const scroll = box.scrollTop
        const rows = log.rows.filter(matches)
        count.textContent = rows.length+' / '+log.rows.length+t(' 行',' lines')
        box.replaceChildren(...rows.map(r=>el('div',{class:r.level},r.text)))
        if (!rows.length) box.append(el('p',{class:'muted'},log.error || (log.running?t('等待匹配的日志…','Waiting for matching logs…'):
            t('连接设备并开始采集 logcat 日志。','Connect a device and start logcat.'))))
        box.scrollTop = log.follow ? box.scrollHeight : scroll
    }
    function controls() {
        const full = button(t('导出全量日志','Export all logs'),async()=>{
            if (capture!==log || log.exporting || !state.session) return
            log.exporting = full.disabled = true
            const path = '/sdcard/Download/logcat_full.txt'
            try {
                const command = `tmp=$(mktemp ${path}.XXXXXX) || exit 1
trap 'rm -f "$tmp"' EXIT
logcat -d -b all -v threadtime > "$tmp" && mv -f "$tmp" ${path}`
                const {code,stderr} = await call('shell',{command})
                if (code!==0) throw new Error(stderr.trim() || t('全量日志导出失败','Log export failed'))
                toast(t('已导出到设备 ','Saved on device at ')+path)
            } finally {
                log.exporting = false
                if (capture===log && root.isConnected) controls()
            }
        },'download')
        full.disabled = !state.session || !!log.exporting
        const start = button(t('开始采集','Start capture'),quickLog,'play','primary')
        start.disabled = !state.session || log.busy
        const stop = button(t('停止采集','Stop'),async()=>{
            if (capture!==log) return
            log.requested = false
            await call('logStop')
            if (log.clearing) await log.clearing
            if (capture!==log) return
            log.running = log.paused = false
            if (root.isConnected) controls()
            await poll(true)
        },'stop','danger')
        const pause = button(log.paused?t('继续显示','Resume'):t('暂停显示','Pause'),()=>{
            log.paused = !log.paused
            controls()
        },log.paused?'play':'pause')
        const save = button(t('导出筛选结果','Export filtered'),async()=>{
            const text = log.rows.filter(matches).map(row=>row.text).join('\r\n')
            if (!text) return toast(t('没有可导出的记录','No matching entries'))
            const path = await call('logExport',{text})
            if (path) toast(path)
        },'download')
        title.replaceChildren(el('h1',{class:'grow'},t('日志','Logs')),full,log.running?pause:'',log.running?stop:start,save)
        buffers.inert = log.running
        navigation()
    }
    async function poll(force=false,clear=false) {
        if (!force && (log.pending || !log.running || log.paused)) return
        // A clear or stop supersedes any older poll that is still on its way back.
        const token = log.pending = Symbol()
        try {
            const data = await call('logs',mobile && clear ? {after:log.after,clear:true} : {after:log.after})
            if (capture!==log || log.pending!==token) return
            log.after = data.after
            if (!clear && data.rows.length) log.rows = log.rows.concat(data.rows).slice(-1500)
            if (log.running!==data.running || data.error) {
                log.running = data.running
                log.error = data.error
                if (data.error) toast(data.error,true)
                if (root.isConnected) controls()
            }
            if (!root.isConnected) log.render?.()
            else if (data.rows.length || data.error || force) draw()
        } catch (e) {
            if (capture===log && log.pending===token) {log.running=false;toast(e,true);log.render?.()}
        } finally {if (log.pending===token) log.pending=null}
    }
    const buffers = el('div',{class:'toolbar'},el('span',{class:'muted'},t('缓冲区','Buffers')),
        ...['main','system','crash','events','radio','kernel','all'].map(name=>toggle(name,log.buffers.includes(name),e=>{
            if (e.target.checked) {
                log.buffers = name==='all' ? ['all'] : [...log.buffers.filter(k=>k!=='all'),name]
            } else log.buffers = log.buffers.filter(k=>k!==name)
            for (const node of buffers.querySelectorAll('input')) {
                node.checked = log.buffers.includes(node.parentNode.textContent)
            }
        })))
    root.append(el('div',{class:'stack card'},buffers,
        el('div',{class:'toolbar'},level,filter('tag','Tag'),filter('pid','PID'),filter('keyword',t('关键词','Keyword')))),
        el('div',{class:'row'},count,button(t('清空显示','Clear view'),()=>{
            log.rows=[]
            draw()
            if (!log.running) {log.pending=null;return}
            log.clearing = poll(true,true)
            return log.clearing
        },'trash','ghost'),
            toggle(t('跟随最新','Follow'),log.follow,e=>{log.follow=e.target.checked;draw()})),box)
    log.render = () => {if (root.isConnected) {controls();draw()} else navigation()}
    log.render()
    async function step() {
        if (!root.isConnected || log!==capture) return
        await poll()
        setTimeout(step,500)
    }
    step()
}
