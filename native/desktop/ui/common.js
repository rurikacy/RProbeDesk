export const mobile = /Android/i.test(navigator.userAgent)
document.documentElement.classList.toggle('mobile',mobile)
export const state = { prefs: {}, session: null, active: null, page: 'devices' }
export const t = (zh, en) => state.prefs.language === 'en' ? en : zh
export const deviceName = () => state.active?.label || state.active?.address || ''

export function call(op, data = {}) {
    return window.__TAURI__.core.invoke('run', {
        op, data: { session: state.session, ...data }
    })
}

export function el(tag, attrs = {}, ...children) {
    const node = document.createElement(tag)
    for (const [key, value] of Object.entries(attrs)) {
        if (value == null || value === false) continue
        if (key.startsWith('on')) node.addEventListener(key.slice(2), value)
        else if (key === 'class') node.className = value
        else if (key.startsWith('aria-') || key.startsWith('data-') || key === 'role') node.setAttribute(key, value)
        else node[key] = value
    }
    node.append(...children.flat().filter(c => c != null && c !== false))
    return node
}

const paths = {
    devices:'M7 2h10a2 2 0 012 2v16a2 2 0 01-2 2H7a2 2 0 01-2-2V4a2 2 0 012-2M10 5h4m-3 14h2',
    panel:'M2 12h5l3-6 4 12 3-6h5M5 3h14a3 3 0 013 3v12a3 3 0 01-3 3H5a3 3 0 01-3-3V6a3 3 0 013-3',
    apps:'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
    folder:'M2 6a2 2 0 012-2h5l2 3h9a2 2 0 012 2v9a2 2 0 01-2 2H4a2 2 0 01-2-2z',
    shell:'M4 5l7 7-7 7m9-1h8',
    keyboard:'M2 5h20v14H2zM5 9h1m2 0h1m2 0h1m2 0h1m2 0h1M5 12h1m2 0h1m2 0h1m2 0h1m2 0h1M8 15h8',
    logs:'M6 2h12a2 2 0 012 2v16a2 2 0 01-2 2H6a2 2 0 01-2-2V4a2 2 0 012-2M8 7h8M8 12h8M8 17h5',
    monitor:'M4 3h16a2 2 0 012 2v11a2 2 0 01-2 2H4a2 2 0 01-2-2V5a2 2 0 012-2M12 18v4m-4 0h8',
    settings:'M3 6h4m4 0h10M3 12h10m4 0h4M3 18h4m4 0h10M7 6a2 2 0 104 0 2 2 0 10-4 0M13 12a2 2 0 104 0 2 2 0 10-4 0M7 18a2 2 0 104 0 2 2 0 10-4 0',
    search:'M18 10.5a7.5 7.5 0 11-15 0 7.5 7.5 0 0115 0M16 16l5 5',
    refresh:'M20 9a8.5 8.5 0 10-.6 8M20 3v6h-6',
    plus:'M12 4v16M4 12h16', play:'M6 4l14 8-14 8z', stop:'M5 5h14v14H5z',
    more:'M5 12h.1m6.9 0h.1m6.9 0h.1', upload:'M12 16V3m-5 5 5-5 5 5M4 15v5h16v-5',
    download:'M12 3v13m-5-5 5 5 5-5M4 16v5h16v-5',
    file:'M5 2h9l5 5v15H5zM14 2v6h5', move:'M3 12h18m-6-6 6 6-6 6',
    back:'M20 12H4l7-7m-7 7 7 7', chevronRight:'M9 6l6 6-6 6',
    home:'M3 11l9-8 9 8M5 10v11h5v-7h4v7h5V10',
    link:'M10 13a5 5 0 007 0l3-3a5 5 0 00-7-7l-2 2M14 11a5 5 0 00-7 0l-3 3a5 5 0 007 7l2-2',
    trash:'M3 6h18M9 6V3h6v3m-10 0 1 15h12l1-15M10 10v7m4-7v7',
    close:'M5 5l14 14M5 19 19 5', check:'M4 12l5 5L20 6',
    copy:'M9 9h12v12H9zM5 15H3V3h12v2',
    edit:'M4 16 17 3l4 4L8 20l-5 1zM14 6l4 4',
    save:'M4 3h13l4 4v14H3V3zM8 3v6h8V3M7 21v-8h10v8',
    filter:'M3 5h18l-7 8v6l-4 2v-8z', info:'M22 12a10 10 0 11-20 0 10 10 0 0120 0M12 11v6m0-10v.3',
    package:'M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 12v10M7 4.5l9 5',
    pause:'M8 5v14m8-14v14', freeze:'M12 2v20M3 7l18 10M3 17 21 7M9 4l3 3 3-3M9 20l3-3 3 3',
    wifi:'M2 9a15 15 0 0120 0M5 13a10.5 10.5 0 0114 0M9 17a4.5 4.5 0 016 0M12 20h.1',
    bookmark:'M5 3h14v18l-7-5-7 5z', camera:'M3 7h4l2-3h6l2 3h4v13H3zM16 13a4 4 0 11-8 0 4 4 0 018 0',
    grip:'M9 5h.1M15 5h.1M9 12h.1M15 12h.1M9 19h.1M15 19h.1'
}
paths.arrowRight = paths.move
export function icon(name) {
    const ns = 'http://www.w3.org/2000/svg'
    const svg = document.createElementNS(ns,'svg')
    const path = document.createElementNS(ns,'path')
    svg.setAttribute('viewBox','0 0 24 24')
    svg.setAttribute('aria-hidden','true')
    svg.setAttribute('data-icon',name)
    path.setAttribute('d',paths[name] || paths.info)
    path.setAttribute('stroke-width', ['more','grip'].includes(name) ? 3.6 : 1.8)
    svg.append(path)
    return svg
}

export function button(label, onclick, iconName = '', className = '') {
    return el('button', {type:'button', class:className, onclick}, iconName ? icon(iconName) : null, label)
}
export function action(label, fn, name, cls = '') {
    const b = button('',fn,name,'icon-btn ' + cls)
    b.title = label
    b.setAttribute('aria-label',label)
    return b
}
export function toast(message, isError = false) {
    const item = el('div', {class:'notice' + (isError ? ' error' : ''), role:'status'}, String(message))
    const dialogs = document.querySelectorAll('dialog[open]')
    const parent = dialogs[dialogs.length-1]
    if (parent) parent.querySelector('header').after(item)
    else document.querySelector('#notices').append(item)
    item.onclick = () => item.remove()
    setTimeout(() => item.remove(), isError ? 9000 : 3800)
}

export function dialog(title, body, actions = [], wide = false) {
    const box = el('dialog', {class:wide ? 'wide' : ''},
        el('header',{class:'row'},el('h2',{class:'grow'},title),action(t('关闭','Close'),()=>box.close(),'close','ghost')),
        body, actions.length ? el('footer',{class:'row'},...actions) : null)
    document.body.append(box)
    box.addEventListener('close', () => box.remove(), {once:true})
    box.showModal()
    return box
}
export function confirmAction(title, message) {
    return new Promise(resolve => {
        const box = dialog(title, el('p',{class:'message'},message),[
            button(t('取消','Cancel'),()=>box.close()),
            button(t('确认','Confirm'),()=>box.close('yes'),'','primary')
        ])
        box.onclose = () => resolve(box.returnValue === 'yes')
    })
}
export const field = (label, input) => el('label',{class:'field'},label,input)
export const input = (value = '',placeholder = '',type = 'text') => el('input',{value,placeholder,type})
export function select(values, current, change) {
    const picker = el('select',{onchange:change}, ...values.map(([value,label])=>el('option',{value},label)))
    picker.value = current
    return picker
}
export function toggle(label, checked, onchange) {
    return el('label',{class:'toggle'},el('input',{type:'checkbox', checked, onchange}),label)
}
export function segmented(values,current,change) {
    return el('div',{class:'segments'},...values.map(([id,label])=>
        button(label,()=>change(id),'',id===current?'selected':'')))
}
export async function copy(text) {
    if (mobile) await call('copy',{text})
    else await navigator.clipboard.writeText(text)
    toast(t('已复制到剪贴板','Copied to clipboard'))
}
