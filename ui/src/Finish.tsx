import { embeddedFonts } from './fonts'
import { stack } from './layers'
import { reviewed } from './workspace'
import { Slider } from './Slider'
import { paint } from './stroke'
import { useEffect, useRef, useState, type PointerEvent } from 'react'

import { invoke } from '@tauri-apps/api/core'
import { Brush, Eraser, X, Download } from 'lucide-react'
import { Balloon, asset } from './Paper'
import { points } from './layout'
import { targets, viewport, type Stroke, type Page, type Point } from './model'
import * as project from './project'

export function canvas(w: number, h: number) {
  const c = document.createElement('canvas')
  c.width = w
  c.height = h
  return c
}
function layer(p: Page, strokes: Stroke[]) {
  const c = canvas(p.width, p.height),
    ctx = c.getContext('2d')!
  for (const s of strokes) paint(ctx, s)
  return c
}
async function decoded(url: string) {
  const img = new Image()
  img.src = url
  await img.decode()
  return img
}
export async function raster(p: Page, session: number) {
  const c = canvas(p.width, p.height)
  const context = c.getContext('2d')
  if (!context || p.width * p.height > 40000000) throw Error('画幅超出导出限制')
  const ctx = context
  ctx.fillStyle = 'white'
  ctx.fillRect(0, 0, p.width, p.height)
  const order = stack(p)
  const panels = targets(p)
  const foreground = p.bubbles.map((t) => t.id)
  const inkIndex = Math.min(...foreground.map((id) => order.indexOf(id)))
  let inkDrawn = false
  const drawInk = () => {
    if (!inkDrawn && p.ink?.length) ctx.drawImage(layer(p, p.ink), 0, 0)
    inkDrawn = true
  }
  for (const id of [...(p.whole && p.full ? [p.full.id] : []), ...order]) {
    if (order.indexOf(id) >= inkIndex) drawInk()
    const f = panels.find((f) => f.id === id)
    if (f) {
      const [x, y, w, h] = f.rect.map((n, i) => n * (i % 2 ? p.height : p.width))
      ctx.save()
      ctx.beginPath()
      for (const [a, b] of points(f)) ctx.lineTo(x + (w * a) / 100, y + (h * b) / 100)
      ctx.closePath()
      ctx.clip()
      ctx.fillStyle = 'white'
      ctx.fillRect(x, y, w, h)
      if (f.image) {
        const source = await asset(session, f.image)
        const img = await decoded(source.url)
        const [cx, cy, cw, ch] = f.crop ?? [0, 0, 1, 1]
        const v = viewport(cw * source.w, ch * source.h, w / h, f.framing ?? [1, 0.5, 0.5])
        ctx.drawImage(
          img,
          cx * source.w + v.left,
          cy * source.h + v.top,
          v.width,
          v.height,
          x,
          y,
          w,
          h,
        )
      }
      if (f.border !== 0) {
        ctx.lineWidth = (f.border ?? 3) * 2
        ctx.strokeStyle = '#161920'
        ctx.stroke()
      }
      ctx.restore()
      continue
    }
    const bubbles = p.bubbles.filter((t) => t.id === id && !t.hidden)
    if (!bubbles.length) continue
    const { renderToStaticMarkup } = await import('react-dom/server')
    const embedded = new Map<string, string>()
    for (const b of bubbles) {
      if (!b.sticker || b.hidden) continue
      const src = await asset(session, b.sticker)
      const sticker = canvas(src.w, src.h)
      sticker.getContext('2d')!.drawImage(await decoded(src.url), 0, 0)
      embedded.set(b.id, sticker.toDataURL('image/png'))
    }
    const fontCss = await embeddedFonts(bubbles.map((b) => b.style?.font))
    const svg = renderToStaticMarkup(
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width={p.width}
        height={p.height}
        fontFamily="Segoe UI, Microsoft YaHei UI, sans-serif"
      >
        {fontCss && <style dangerouslySetInnerHTML={{ __html: fontCss }} />}
        {bubbles.map((b) => (
          <Balloon key={b.id} embedded={embedded.get(b.id)} b={b} page={p} chosen={false} />
        ))}
      </svg>,
    )
    const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml;charset=utf-8' }))
    try {
      ctx.drawImage(await decoded(url), 0, 0)
    } finally {
      URL.revokeObjectURL(url)
    }
  }
  drawInk()
  return c
}
function pixelated(original: HTMLCanvasElement, grid: number) {
  const { width: w, height: h } = original
  const c = canvas(w, h),
    ctx = c.getContext('2d')!
  const data = original.getContext('2d')!.getImageData(0, 0, w, h).data
  for (let y = 0; y < h; y += grid)
    for (let x = 0; x < w; x += grid) {
      const endX = Math.min(w, x + grid),
        endY = Math.min(h, y + grid),
        n = (endX - x) * (endY - y)
      let r = 0,
        g = 0,
        b = 0
      for (let j = y; j < endY; j++)
        for (let i = x; i < endX; i++) {
          const k = (j * w + i) * 4
          r += data[k]
          g += data[k + 1]
          b += data[k + 2]
        }
      ctx.fillStyle =
        'rgb(' + Math.round(r / n) + ',' + Math.round(g / n) + ',' + Math.round(b / n) + ')'
      ctx.fillRect(x, y, grid, grid)
    }
  return c
}
function composite(
  out: HTMLCanvasElement,
  base: HTMLCanvasElement,
  pixels: HTMLCanvasElement,
  mask: HTMLCanvasElement,
) {
  const ctx = out.getContext('2d')!
  ctx.globalCompositeOperation = 'copy'
  ctx.drawImage(pixels, 0, 0)
  ctx.globalCompositeOperation = 'destination-in'
  ctx.drawImage(mask, 0, 0)
  ctx.globalCompositeOperation = 'destination-over'
  ctx.drawImage(base, 0, 0)
  ctx.globalCompositeOperation = 'source-over'
}
export function renderMask(base: HTMLCanvasElement, mask: Stroke[], grid: number) {
  const out = canvas(base.width, base.height)
  const stencil = canvas(base.width, base.height)
  for (const s of mask) paint(stencil.getContext('2d')!, s)
  composite(out, base, pixelated(base, grid), stencil)
  return out
}
export async function png(c: HTMLCanvasElement) {
  const blob = await new Promise<Blob>((yes, no) =>
    c.toBlob((b) => (b ? yes(b) : no(Error('PNG 编码失败')))),
  )
  return new Uint8Array(await blob.arrayBuffer())
}
function filename(p: Page, i: number) {
  const title = Array.from(p.title || p.id)
    .slice(0, 72)
    .join('')
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, '_')
  return String(i + 1).padStart(3, '0') + '_' + title + '.png'
}
async function save(p: Page, name: string, session: number, replace: boolean) {
  const base = await raster(p, session)
  const raw = await png(base)
  let masked = raw
  if (p.mask?.length) {
    const out = canvas(p.width, p.height)
    composite(out, base, pixelated(base, p.grid ?? 14), layer(p, p.mask))
    masked = await png(out)
  }
  const label = new TextEncoder().encode(name)
  const packet = new Uint8Array(label.length + 5 + raw.length + masked.length)
  packet.set(label)
  new DataView(packet.buffer).setUint32(label.length + 1, raw.length, true)
  packet.set(raw, label.length + 5)
  packet.set(masked, label.length + 5 + raw.length)
  await invoke('write_pair', packet, {
    headers: { 'x-session': String(session), 'x-replace': replace ? 'yes' : 'no' },
  })
}
export function Publish({
  pages,
  session,
  index,
  dir,
}: {
  pages: Page[]
  session: number
  index: number
  dir: string
}) {
  const [opened, open] = useState(false),
    [busy, setBusy] = useState(false),
    [message, set] = useState('')
  const [single, one] = useState(false)
  const [picked, choose] = useState('')
  useEffect(() => {
    function launch(e: Event) {
      const id = (e as CustomEvent).detail
      choose(id)
      one(!!id)
      open(true)
      set('')
    }
    window.addEventListener('publish', launch)
    return () => window.removeEventListener('publish', launch)
  }, [])
  const list = pages
    .map((p, i) => ({ p, name: filename(p, i) }))
    .filter((_, i) => !single || (picked ? pages[i].id === picked : index === i))
  async function start() {
    setBusy(true)
    try {
      const existing = await invoke<string[]>('existing', {
        session,
        names: list.map((t) => t.name),
      })
      if (existing.length && !confirm('备份并替换下列文件？\n' + existing.join('\n'))) return
      let i = 0
      for (const { p, name } of list) {
        set('正在导出 ' + ++i + ' / ' + list.length + '　' + name)
        await save(
          p,
          name,
          session,
          existing.some((path) => path.endsWith('/' + name) || path.endsWith('\\' + name)),
        )
      }
      set('已导出 ' + list.length + ' 页，共 ' + list.length * 2 + ' 张 PNG。')
    } catch (e) {
      set('导出停止 · ' + String(e))
    } finally {
      setBusy(false)
    }
  }
  return (
    <>
      <button
        onClick={() => {
          choose('')
          open(true)
          set('')
        }}
      >
        <Download />
        导出 PNG
      </button>
      {opened && (
        <div className="veil">
          <article className="publish">
            <h3>
              导出采用稿
              <div className="grow" />
              <button disabled={busy} onClick={() => open(false)}>
                <X />
              </button>
            </h3>
            <p>{dir} 下的「成稿」和「打码稿」</p>
            <button
              disabled={busy}
              className={!single ? 'active' : ''}
              onClick={() => {
                one(false)
                set('')
              }}
            >
              整话
            </button>
            <button
              disabled={busy}
              className={single ? 'active' : ''}
              onClick={() => {
                one(true)
                set('')
              }}
            >
              当前页
            </button>
            <div className="taskList">
              {list.map(({ p, name }) => (
                <div key={p.id}>
                  {name}　
                  <small>
                    {p.width} × {p.height}　{targets(p).some((t) => !t.image) ? '有空格　' : ''}
                    {p.mask?.length ? (p.grid ?? 14) + ' px' : '无打码笔迹'}　
                    {reviewed(p) === 'passed'
                      ? '✓ 已通过'
                      : reviewed(p) === 'rework'
                        ? '⚑ 返修'
                        : '待检查'}
                  </small>
                </div>
              ))}
            </div>
            <button disabled={busy} className="save" onClick={start}>
              导出两套 PNG
            </button>
            <p>{message}</p>
          </article>
        </div>
      )}
    </>
  )
}
export type Pen = { mode: 'edit' | 'mask' | 'ink'; size: number; erase: boolean; color: string }
type Settings = { pen: Pen; set: (s: Pen) => void; p: Page }
export function PenBar({ pen, set, p }: Settings) {
  function grid(n: number) {
    if (n >= 2 && n <= 256)
      project.edit({ field: 'mask', page: p.id, id: p.id, value: { mask: p.mask ?? [], grid: n } })
  }
  return (
    <div className="penbar">
      <button className={!pen.erase ? 'active' : ''} onClick={() => set({ ...pen, erase: false })}>
        <Brush />
        画笔
      </button>
      <button className={pen.erase ? 'active' : ''} onClick={() => set({ ...pen, erase: true })}>
        <Eraser />
        擦除
      </button>
      <Slider
        label="笔径"
        min={2}
        max={320}
        value={pen.size}
        change={(size) => set({ ...pen, size })}
        unit="px"
      />{' '}
      {pen.mode === 'mask' ? (
        <>
          <span>马赛克格宽 (px)</span>
          <input
            type="number"
            aria-label="格宽"
            min={2}
            max={256}
            key={p.id + '-' + p.grid}
            defaultValue={p.grid ?? 14}
            onBlur={(e) => {
              grid(Math.round(+e.target.value))
              e.target.value = String(p.grid ?? 14)
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur()
            }}
          />
        </>
      ) : (
        <>
          <span>画笔颜色</span>
          <input
            aria-label="画笔颜色"
            type="color"
            value={pen.color}
            onChange={(e) => set({ ...pen, color: e.target.value })}
          />
        </>
      )}
      <button onClick={() => set({ ...pen, mode: 'edit' })}>完成</button>
    </div>
  )
}
export function Surface({
  pen,
  set,
  p,
  session,
  source,
  onStroke,
}: Settings & { session: number; source?: HTMLCanvasElement; onStroke?: (s: Stroke) => void }) {
  const el = useRef<HTMLCanvasElement>(null)
  const cursor = useRef<HTMLDivElement>(null)
  const stroke = useRef<Stroke | null>(null)
  const [error, fail] = useState('')
  const layers = useRef<{
    base: HTMLCanvasElement
    pixels?: HTMLCanvasElement
    drawing: HTMLCanvasElement
  } | null>(null)
  const mask = pen.mode === 'mask'
  function draw() {
    const l = layers.current,
      out = el.current
    if (!out || !l) return
    if (l.pixels) composite(out, l.base, l.pixels, l.drawing)
    else {
      const ctx = out.getContext('2d')!
      ctx.drawImage(l.base, 0, 0)
      ctx.drawImage(l.drawing, 0, 0)
    }
  }
  // 画笔落下后只更新笔迹，避免每一笔都重新解码原图并计算马赛克。
  const backdrop = { ...p, mask: undefined, ink: mask ? p.ink : undefined }
  const baseKey = JSON.stringify(backdrop)
  const strokes = (mask ? p.mask : p.ink) ?? []
  const currentStrokes = useRef(strokes)
  currentStrokes.current = strokes
  useEffect(() => {
    let live = true
    layers.current = null
    fail('')
    ;(source ? Promise.resolve(source) : raster(backdrop, session))
      .then((base) => {
        if (!live) return
        layers.current = {
          base,
          pixels:
            mask && (!source || currentStrokes.current.length)
              ? pixelated(base, p.grid ?? 14)
              : undefined,
          drawing: layer(p, currentStrokes.current),
        }
        draw()
      })
      .catch((e) => {
        if (live) fail(String(e))
      })
    return () => {
      live = false
    }
  }, [baseKey, mask, session, source])
  useEffect(() => {
    if (!layers.current || stroke.current) return
    if (mask && strokes.length && !layers.current.pixels)
      layers.current.pixels = pixelated(layers.current.base, p.grid ?? 14)
    layers.current.drawing = layer(p, strokes)
    draw()
  }, [p, mask])
  useEffect(() => {
    const c = el.current
    function wheel(e: WheelEvent) {
      if (!e.ctrlKey) {
        e.preventDefault()
        set({ ...pen, size: Math.max(2, Math.min(320, pen.size + (e.deltaY > 0 ? -4 : 4))) })
      }
    }
    c?.addEventListener('wheel', wheel, { passive: false })
    return () => c?.removeEventListener('wheel', wheel)
  }, [pen])
  function move(e: PointerEvent<HTMLCanvasElement>) {
    const box = e.currentTarget.getBoundingClientRect(),
      x = e.clientX - box.left,
      y = e.clientY - box.top
    if (cursor.current)
      Object.assign(cursor.current.style, {
        display: 'block',
        left: x + 'px',
        top: y + 'px',
        width: (pen.size * box.width) / p.width + 'px',
        height: (pen.size * box.height) / p.height + 'px',
      })
    const t = stroke.current
    if (!t || !layers.current) return
    if (mask && !layers.current.pixels)
      layers.current.pixels = pixelated(layers.current.base, p.grid ?? 14)
    const point: Point = [
      Math.max(0, Math.min(1, x / box.width)),
      Math.max(0, Math.min(1, y / box.height)),
    ]
    const prev = t.points.at(-1)
    t.points.push(point)
    paint(layers.current.drawing.getContext('2d')!, {
      ...t,
      points: prev ? [prev, point] : [point],
    })
    draw()
  }
  function end() {
    const t = stroke.current
    if (!t) return
    stroke.current = null
    project.draggingBubble(false)
    if (!t.points.length) return
    if (onStroke) {
      onStroke(t)
      return
    }
    if (mask)
      project.edit({
        field: 'mask',
        page: p.id,
        id: p.id,
        value: { grid: p.grid ?? 14, mask: [...(p.mask ?? []), t] },
      })
    else project.layout({ ...p, ink: [...(p.ink ?? []), t] })
  }
  useEffect(
    () => () => {
      if (stroke.current) project.draggingBubble(false)
    },
    [],
  )
  return (
    <div className="surface">
      <canvas
        ref={el}
        width={p.width}
        height={p.height}
        onPointerDown={(e) => {
          if (!layers.current || stroke.current || e.button !== 0) return
          e.currentTarget.setPointerCapture(e.pointerId)
          project.draggingBubble(true)
          stroke.current = {
            size: pen.size,
            erase: pen.erase,
            color: mask ? undefined : pen.color,
            points: [],
          }
          move(e)
        }}
        onPointerMove={move}
        onPointerUp={end}
        onLostPointerCapture={end}
        onPointerCancel={end}
        onPointerLeave={() => {
          if (cursor.current) cursor.current.style.display = 'none'
        }}
      />
      <div ref={cursor} className="brushCursor" />
      {error && <div className="error">{error}</div>}
    </div>
  )
}
