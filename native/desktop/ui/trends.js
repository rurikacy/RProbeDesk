export const WINDOW_MS = 120000

export function sampleDelay(onPanel, focused, hidden) {
    if (hidden) return null
    return onPanel && focused ? 500 : 2500
}

export function addSample(history, sample) {
    history.push(sample)
    while (history[0].time < sample.time - WINDOW_MS) history.shift()
}

export function scale(history, key) {
    let min = null, max = null
    for (const point of history) {
        const value = point[key]
        if (!Number.isFinite(value)) continue
        if (min === null || value < min) min = value
        if (max === null || value > max) max = value
    }
    return {min,max,position: value => min === max ? 0.5 : (value-min)/(max-min)}
}

// Keep sampled peaks exact. Each cubic stays inside the range of its endpoints.
function paint(ctx, points, color, width, height) {
    ctx.clearRect(0,0,width,height)
    const fill = ctx.createLinearGradient(0,0,0,height)
    fill.addColorStop(0,color)
    fill.addColorStop(1,'transparent')
    ctx.lineCap = ctx.lineJoin = 'round'
    ctx.lineWidth = 1.8
    ctx.strokeStyle = color
    let path, start, prev
    function finish() {
        if (!path) return
        ctx.stroke(path)
        path.lineTo(prev.x,height)
        path.lineTo(start,height)
        ctx.fillStyle = fill
        ctx.globalAlpha = 0.17
        ctx.fill(path)
        ctx.globalAlpha = 1
        path = null
    }
    for (const p of points) {
        if (!p) {finish();continue}
        if (!path) {
            path = new Path2D()
            path.moveTo(p.x,p.y)
            start = p.x
        } else {
            const dx = (p.x-prev.x)*0.38
            path.bezierCurveTo(prev.x+dx,prev.y,p.x-dx,p.y,p.x,p.y)
        }
        prev = p
    }
    finish()
    const tip = points[points.length-1]
    if (!tip) return
    ctx.fillStyle = color
    for (const radius of [5,2.8]) {
        ctx.globalAlpha = radius===5 ? 0.17 : 1
        ctx.beginPath()
        ctx.arc(tip.x,tip.y,radius,0,2*Math.PI)
        ctx.fill()
    }
}

export function trend(canvas, key) {
    const ctx = canvas.getContext('2d')
    let previous = new Map(), frame
    return (history, animate) => {
        cancelAnimationFrame(frame)
        const width = canvas.clientWidth, height = canvas.clientHeight
        const ratio = window.devicePixelRatio
        const w = Math.round(width*ratio), h = Math.round(height*ratio)
        const resize = canvas.width!==w || canvas.height!==h
        if (resize) {canvas.width=w;canvas.height=h}
        ctx.setTransform(ratio,0,0,ratio,0,0)
        const bounds = scale(history,key)
        const color = getComputedStyle(canvas).color
        const latest = history[history.length-1].time
        const span = Math.min(WINDOW_MS,Math.max(5000,latest-history[0].time))
        const target = new Map()
        const points = []
        let last
        for (const point of history) {
            if (last && point.time-last.time > 5000) {points.push(null);last=null}
            if (!Number.isFinite(point[key])) {points.push(null);last=null;continue}
            const x = 3+(width-9)*(1-(latest-point.time)/span)
            const y = 5+(height-10)*(1-bounds.position(point[key]))
            const from = previous.get(point.time) || previous.get(last?.time) || {x,y}
            points.push({x,y,from})
            target.set(point.time,{x,y})
            last = point
        }
        canvas.parentElement.classList.toggle('no-data',bounds.min===null)
        const duration = animate && !resize && previous.size && !matchMedia('(prefers-reduced-motion: reduce)').matches ? 360 : 0
        previous = target
        const start = performance.now()
        function draw(now) {
            if (!canvas.isConnected) return
            const progress = duration ? Math.min(1,(now-start)/duration) : 1
            const ease = 1-(1-progress)**3
            paint(ctx,progress===1 ? points : points.map(p=>p && ({
                x:p.from.x+(p.x-p.from.x)*ease, y:p.from.y+(p.y-p.from.y)*ease
            })), color,width,height)
            if (progress<1) frame = requestAnimationFrame(draw)
        }
        draw(start)
    }
}
