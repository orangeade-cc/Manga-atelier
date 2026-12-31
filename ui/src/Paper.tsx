import { stack } from './layers'
import { BubbleVector } from './ShapePicker'
import { buildComicBubbleRenderModel } from './bubbleGeometry'
import { useEffect, useRef, useState, type PointerEvent } from 'react'
import { paint } from './stroke'
import { style, points } from './layout'
import { invoke } from '@tauri-apps/api/core'
import { draggingBubble, edit, layout } from './project'
import { viewport, type Framing, type Bubble, type Page, type Panel, type Point } from './model'

type Source = { url: string; w: number; h: number }
const pool = new Map<string, Promise<Source>>()
// A page can be visible in both the rail and overview. Skip queued decodes only
// after the last consumer has scrolled away.
const miniUsers = new Map<string, number>()
const miniKey = (session: number, name: string) => session + ':thumb:' + name
const miniRequests: Array<() => void> = []
let preparing = 0
async function limited<T>(mini: boolean, task: () => Promise<T>) {
  if (!mini) return task()
  if (preparing < 3) preparing++
  else await new Promise<void>((wake) => miniRequests.push(wake))
  try {
    return await task()
  } finally {
    const next = miniRequests.shift()
    if (next) next()
    else preparing--
  }
}
const weights = new Map<string, number>()
export function cacheInfo() {
  return { count: weights.size, bytes: Array.from(weights.values()).reduce((a, b) => a + b, 0) }
}
function track(key: string, size: number) {
  const entry = pool.get(key)
  if (!entry) return
  weights.set(key, size)
  const limit = Number(localStorage.getItem('cache-max') ?? 96) * 1048576
  while (cacheInfo().bytes > limit && weights.size > 1) {
    const first = weights.keys().next().value!
    weights.delete(first)
    const stale = pool.get(first)
    pool.delete(first)
    stale?.then(
      (img) => URL.revokeObjectURL(img.url),
      () => {},
    )
  }
}
export function clearImages() {
  weights.clear()
  for (const loading of pool.values())
    loading.then(
      (img) => URL.revokeObjectURL(img.url),
      () => {},
    )
  pool.clear()
}
export function asset(session: number, name: string, mini = false) {
  const key = mini ? miniKey(session, name) : session + ':' + name
  if (!pool.has(key))
    pool.set(
      key,
      limited(mini, async () => {
        if (mini && !miniUsers.has(key)) {
          pool.delete(key)
          throw new DOMException('Thumbnail offscreen', 'AbortError')
        }
        const data = await invoke<ArrayBuffer>('image_bytes', { session, name })
        const ext = name.split('.').pop()?.toLowerCase()
        const url = URL.createObjectURL(
          new Blob([data], { type: 'image/' + (ext === 'jpg' ? 'jpeg' : ext) }),
        )
        const img = new Image()
        img.src = url
        try {
          await img.decode()
          const w = img.naturalWidth,
            h = img.naturalHeight
          if (mini && Math.max(w, h) > 380) {
            const canvas = document.createElement('canvas')
            const factor = 380 / Math.max(w, h)
            canvas.width = Math.max(1, Math.round(w * factor))
            canvas.height = Math.max(1, Math.round(h * factor))
            const ctx = canvas.getContext('2d')!
            ctx.imageSmoothingQuality = 'high'
            ctx.drawImage(img, 0, 0, canvas.width, canvas.height)
            const thumb = await new Promise<Blob | null>((done) =>
              canvas.toBlob(done, 'image/webp', 0.86),
            )
            if (thumb) {
              URL.revokeObjectURL(url)
              track(key, thumb.size + canvas.width * canvas.height * 4)
              return { url: URL.createObjectURL(thumb), w: canvas.width, h: canvas.height }
            }
          }
          track(key, data.byteLength + w * h * 4)
          return { url, w, h }
        } catch (error) {
          URL.revokeObjectURL(url)
          throw error
        }
      }),
    )
  return pool.get(key)!
}
export function Illustration({
  mini = false,
  aspect = 1,
  framing = [1, 0.5, 0.5],
  adjust,
  name,
  session,
  crop = [0, 0, 1, 1],
}: {
  name: string
  mini?: boolean
  session: number
  crop?: number[]
  aspect?: number
  framing?: Framing
  adjust?: (f: Framing) => void
}) {
  const pan = useRef<{ x: number; y: number; f: Framing } | null>(null)
  const [source, set] = useState<Source | null>()
  useEffect(() => {
    let live = true
    const key = miniKey(session, name)
    if (mini) miniUsers.set(key, (miniUsers.get(key) ?? 0) + 1)
    asset(session, name, mini).then(
      (img) => {
        if (live) set(img)
      },
      () => {
        if (live) set(null)
      },
    )
    return () => {
      live = false
      if (mini) {
        const users = (miniUsers.get(key) ?? 1) - 1
        if (users) miniUsers.set(key, users)
        else miniUsers.delete(key)
      }
    }
  }, [name, session, mini])
  if (!source) return <span>{source === null ? '素材缺失 · ' + name : '载入中'}</span>
  const { w, h, url } = source
  const v = viewport(crop[2] * w, crop[3] * h, aspect, framing)
  function end() {
    if (pan.current) {
      pan.current = null
      draggingBubble(false)
    }
  }
  return (
    <svg
      width="100%"
      height="100%"
      viewBox={[crop[0] * w + v.left, crop[1] * h + v.top, v.width, v.height].join(' ')}
      style={{ cursor: adjust ? 'grab' : undefined }}
      onPointerDown={(e) => {
        if (!adjust || e.button !== 0) return
        e.currentTarget.setPointerCapture(e.pointerId)
        pan.current = { x: e.clientX, y: e.clientY, f: framing }
        draggingBubble(true)
      }}
      onPointerMove={(e) => {
        const start = pan.current
        if (!start || !adjust) return
        const box = e.currentTarget.getBoundingClientRect()
        const unit = Math.min(v.width / box.width, v.height / box.height)
        const [z, x, y] = start.f
        adjust([
          z,
          v.dx > 1e-6 ? clamp(x - ((e.clientX - start.x) * unit) / v.dx) : x,
          v.dy > 1e-6 ? clamp(y - ((e.clientY - start.y) * unit) / v.dy) : y,
        ])
      }}
      onLostPointerCapture={end}
      onPointerUp={end}
      onPointerCancel={end}
      preserveAspectRatio="xMidYMid slice"
    >
      <image width={w} height={h} href={url} />
    </svg>
  )
}
type Props = {
  page: Page
  session: number
  selected?: string
  select?: (id: string) => void
  anchor?: string
  selectAnchor?: (id: string) => void
  guideView?: boolean
  group?: string[]
  mini?: boolean
  geometry?: boolean
  drop?: (id: string, files: File[]) => void
  adjust?: (f: Framing) => void
}
const clamp = (v: number) => Math.min(1, Math.max(0, v))
export function Balloon({
  page,
  b,
  group,
  session,
  embedded,
  chosen,
  select,
}: {
  page: Page
  b: Bubble
  group?: string[]
  session?: number
  embedded?: string
  chosen: boolean
  select?: Props['select']
}) {
  const resize = useRef<{
    center: Point
    dx: number
    dy: number
    x: number
    y: number
    width: number
    rotation: number
    ratio: number
  } | null>(null)
  const rotate = useRef<{ angle: number; rotation: number } | null>(null)
  const [typing, type] = useState(false)
  useEffect(() => {
    if (!chosen) type(false)
  }, [chosen])
  const guide = useRef<HTMLDivElement | null>(null)
  useEffect(() => () => guide.current?.remove(), [])
  const drag = useRef<{ x: number; y: number; b: Bubble; page: Page; tail: boolean } | null>(null)
  const w = page.width,
    h = page.height,
    x = b.center[0] * w,
    y = b.center[1] * h,
    tx = b.tail[0] * w,
    ty = b.tail[1] * h
  const [link, setLink] = useState('')
  useEffect(() => {
    let live = true
    if (b.sticker && session)
      asset(session, b.sticker)
        .then((a) => {
          if (live) setLink(a.url)
        })
        .catch(() => {
          if (live) setLink('')
        })
    return () => {
      live = false
    }
  }, [b.sticker, session])
  if (b.hidden) return null
  const columns = b.text
    .split('\n')
    .flatMap((l) => l.match(new RegExp('.{1,' + (b.style?.wrap ?? 9) + '}', 'gu')) || [''])
  const s = style(b, page),
    font = s.size,
    horiz = s.horizontal
  const short = font * (1.45 + columns.length * 0.7),
    long = font * (1.35 + Math.max(...columns.map((c) => [...c].length)) * 0.57)
  const rx = horiz ? long : short,
    ry = horiz ? short : long
  const vector =
    s.shape !== 'text'
      ? buildComicBubbleRenderModel(x, y, rx, ry, s.shape === 'box' ? 'caption' : s.shape, b.id, {
          enabled: s.tail && Math.hypot((tx - x) / rx, (ty - y) / ry) > 1,
          tx,
          ty,
        })
      : null
  function angle(e: PointerEvent<SVGGElement>) {
    const r = e.currentTarget.ownerSVGElement!.getBoundingClientRect()
    return (
      (Math.atan2(
        e.clientY - r.top - r.height * b.center[1],
        e.clientX - r.left - r.width * b.center[0],
      ) *
        180) /
      Math.PI
    )
  }
  function down(e: PointerEvent<SVGGElement>) {
    if (!select || b.locked || e.button !== 0) return
    e.stopPropagation()
    select(b.id)
    e.currentTarget.setPointerCapture(e.pointerId)
    const handle = (e.target as Element).closest('[data-scale]')
    if (b.sticker && handle) {
      const [dx, dy] = handle.getAttribute('data-scale')!.split(',').map(Number)
      resize.current = {
        center: b.center,
        dx,
        dy,
        x: e.clientX,
        y: e.clientY,
        width: font,
        rotation: s.rotation,
        ratio: b.ratio ?? 1,
      }
      draggingBubble(true)
      return
    }
    if ((e.target as Element).closest('[data-rotate]')) {
      rotate.current = { angle: angle(e), rotation: s.rotation }
      draggingBubble(true)
      return
    }
    drag.current = {
      x: e.clientX,
      y: e.clientY,
      b,
      page,
      tail: (e.target as Element).tagName === 'circle',
    }
    draggingBubble(true)
  }
  function move(e: PointerEvent<SVGGElement>) {
    if (resize.current) {
      const start = resize.current
      const box = e.currentTarget.ownerSVGElement!.getBoundingClientRect()
      const theta = (start.rotation * Math.PI) / 180
      const cos = Math.cos(theta),
        sin = Math.sin(theta)
      const ax = cos * start.dx - (sin * start.dy) / start.ratio
      const ay = sin * start.dx + (cos * start.dy) / start.ratio
      const delta =
        ((((e.clientX - start.x) * w) / box.width) * ax +
          (((e.clientY - start.y) * h) / box.height) * ay) /
        (ax * ax + ay * ay)
      const size = Math.max(6, Math.min(16384, Math.round(start.width + delta)))
      const shift = (size - start.width) / 2
      const center: Point = [
        clamp(start.center[0] + (ax * shift) / w),
        clamp(start.center[1] + (ay * shift) / h),
      ]
      layout({
        ...page,
        bubbles: page.bubbles.map((t) =>
          t.id === b.id ? { ...t, center, style: { ...s, size } } : t,
        ),
      })
      return
    }
    if (rotate.current) {
      const raw = rotate.current.rotation + angle(e) - rotate.current.angle
      const step = e.shiftKey ? 15 : 1,
        rotation = ((Math.round(raw / step) * step + 900) % 360) - 180
      layout({
        ...page,
        bubbles: page.bubbles.map((t) => (t.id === b.id ? { ...t, style: { ...s, rotation } } : t)),
      })
      return
    }
    const start = drag.current
    if (!start) return
    const box = e.currentTarget.ownerSVGElement!.getBoundingClientRect()
    const d = [(e.clientX - start.x) / box.width, (e.clientY - start.y) / box.height]
    guide.current?.remove()
    if (
      !start.tail &&
      !e.altKey &&
      JSON.parse(localStorage.getItem('ui6') ?? '{}').snap !== false
    ) {
      const lines = document.createElement('div')
      lines.className = 'snap6'
      for (const axis of [0, 1]) {
        const line = document.createElement('i')
        const extent = axis ? box.height : box.width
        const radius = axis ? ry / page.height : rx / page.width
        const center = start.b.center[axis] + d[axis]
        let distance = 5 / extent
        let target: number | undefined,
          delta = 0
        const candidates = [
          0,
          0.5,
          1,
          ...page.bubbles
            .filter((t) => t.id !== b.id && !t.hidden && !group?.includes(t.id))
            .map((t) => t.center[axis]),
          ...page.panels.flatMap((f) => [f.rect[axis], f.rect[axis] + f.rect[axis + 2]]),
        ]
        for (const t of candidates)
          for (const offset of [0, -radius, radius]) {
            const diff = t - center - offset
            if (Math.abs(diff) < distance) {
              distance = Math.abs(diff)
              target = t
              delta = diff
            }
          }
        if (target !== undefined) {
          d[axis] += delta
          line.style[axis ? 'top' : 'left'] = target * 100 + '%'
        } else line.hidden = true
        if (line.hidden) line.style.display = 'none'
        lines.append(line)
      }
      e.currentTarget.ownerSVGElement!.parentElement?.append(lines)
      guide.current = lines
    }
    const shift = ([u, v]: Point): Point => [clamp(u + d[0]), clamp(v + d[1])]
    if (!start.tail && group?.includes(b.id) && group.length > 1) {
      layout({
        ...page,
        bubbles: start.page.bubbles.map((t) =>
          group.includes(t.id) && !t.locked
            ? { ...t, center: shift(t.center), tail: shift(t.tail) }
            : t,
        ),
      })
      return
    }
    edit({
      page: page.id,
      id: b.id,
      field: 'position',
      value: {
        center: start.tail ? start.b.center : shift(start.b.center),
        tail: shift(start.b.tail),
      },
    })
  }
  function end() {
    guide.current?.remove()
    if (drag.current || rotate.current || resize.current) {
      resize.current = null
      rotate.current = null
      drag.current = null
      draggingBubble(false)
    }
  }
  return (
    <g
      data-object={select ? b.id : undefined}
      data-balloon-active={chosen ? 'yes' : undefined}
      opacity={b.opacity ?? 1}
      onDoubleClick={() => {
        if (select && !b.locked && !b.sticker) {
          select(b.id)
          type(true)
        }
      }}
      onPointerDown={down}
      onPointerMove={move}
      onLostPointerCapture={end}
      onPointerUp={(event) => {
        if (resize.current) move(event)
        end()
      }}
      onPointerCancel={end}
    >
      {b.sticker ? (
        <g transform={'translate(' + x + ' ' + y + ') rotate(' + s.rotation + ')'}>
          <rect
            x={-font / 2}
            y={-font / (2 * (b.ratio ?? 1))}
            width={font}
            height={font / (b.ratio ?? 1)}
            fill="transparent"
            stroke={chosen ? '#315fdf' : 'none'}
            strokeWidth={3}
            style={{ pointerEvents: select ? 'all' : 'none', cursor: 'move' }}
          />
          {(embedded || link) && (
            <image
              href={embedded || link}
              x={-font / 2}
              y={-font / (2 * (b.ratio ?? 1))}
              width={font}
              height={font / (b.ratio ?? 1)}
              pointerEvents="none"
            />
          )}
        </g>
      ) : (
        <>
          {vector ? (
            <BubbleVector
              model={vector}
              fill={s.fill}
              color={chosen ? '#1474ed' : '#161920'}
              weight={font * 0.13}
            />
          ) : (
            <rect
              x={x - rx}
              y={y - ry}
              width={rx * 2}
              height={ry * 2}
              fill="transparent"
              stroke={chosen ? '#1474ed' : 'none'}
              strokeWidth={font * 0.1}
              style={{ pointerEvents: select ? 'all' : 'none', cursor: 'move' }}
            />
          )}
          <g transform={'rotate(' + s.rotation + ' ' + x + ' ' + y + ')'}>
            {columns.map((col, i) => (
              <text
                key={i}
                x={horiz ? x : x + ((columns.length - 1) / 2 - i) * font * 1.3}
                y={horiz ? y + (i - (columns.length - 1) / 2) * font * 1.3 : y}
                fill={s.color}
                style={{ writingMode: horiz ? 'horizontal-tb' : 'vertical-rl' }}
                textAnchor="middle"
                dominantBaseline="central"
                fontFamily={s.font || 'Segoe UI, Microsoft YaHei UI, sans-serif'}
                stroke={s.outline ? (s.stroke ?? '#101820') : 'none'}
                strokeWidth={s.outline ?? 0}
                paintOrder="stroke fill"
                strokeLinejoin="round"
                fontSize={font}
                fontWeight={s.bold == null ? 600 : s.bold ? 700 : 400}
                fontStyle={s.italic ? 'italic' : 'normal'}
                textDecoration={s.underline ? 'underline' : 'none'}
              >
                {col}
              </text>
            ))}
          </g>
          {chosen && vector?.supportsTail && s.tail && (
            <circle
              cx={tx}
              cy={ty}
              r={font * 0.39}
              fill="#315fdf"
              stroke="transparent"
              strokeWidth={18}
              vectorEffect="non-scaling-stroke"
            />
          )}
        </>
      )}
      {chosen && select && !b.locked && b.sticker && (
        <g transform={'translate(' + x + ' ' + y + ') rotate(' + s.rotation + ')'}>
          <rect
            x={-font / 2}
            y={-font / (2 * (b.ratio ?? 1))}
            width={font}
            height={font / (b.ratio ?? 1)}
            fill="none"
            stroke="#087af0"
            vectorEffect="non-scaling-stroke"
            pointerEvents="none"
          />
          {[
            [1, 0],
            [1, 1],
            [0, 1],
            [-1, 1],
            [-1, 0],
            [-1, -1],
            [0, -1],
            [1, -1],
          ].map(([dx, dy], i) => {
            const direction = (i + Math.round(s.rotation / 45) + 8) % 4
            return (
              <rect
                key={i}
                data-scale={[dx, dy].join(',')}
                x={(dx * font) / 2 - 8}
                y={(dy * font) / (2 * (b.ratio ?? 1)) - 8}
                width={16}
                height={16}
                rx={2}
                fill="white"
                stroke="#087af0"
                strokeWidth={1.5}
                vectorEffect="non-scaling-stroke"
                style={{
                  pointerEvents: 'all',
                  cursor: ['ew-resize', 'nwse-resize', 'ns-resize', 'nesw-resize'][direction],
                }}
              >
                <title>等比缩放</title>
              </rect>
            )
          })}
        </g>
      )}
      {chosen && select && !b.locked && (
        <g
          data-rotate="true"
          transform={
            'translate(' +
            x +
            ' ' +
            y +
            ') rotate(' +
            s.rotation +
            ') translate(' +
            (b.sticker ? font / 2 + 28 : rx + 12) +
            ' ' +
            -(b.sticker ? font / 2 / (b.ratio ?? 1) + 28 : ry + 12) +
            ')'
          }
          style={{ pointerEvents: 'all', cursor: 'alias' }}
          onDoubleClick={(e) => {
            e.stopPropagation()
            layout({
              ...page,
              bubbles: page.bubbles.map((t) =>
                t.id === b.id ? { ...t, style: { ...s, rotation: 0 } } : t,
              ),
            })
          }}
        >
          <title>旋转 · Shift 15° · 双击复位</title>
          <circle
            r="14"
            fill="white"
            stroke="#087af0"
            strokeWidth="2"
            style={{ cursor: 'alias' }}
          />
          <path
            d="M 5 -4 A 7 7 0 1 0 6 4 M 5 -10 L 6 -3 L -1 -4"
            stroke="#087af0"
            strokeWidth="2"
            fill="none"
            style={{ pointerEvents: 'none' }}
          />
        </g>
      )}
      {typing && chosen && select && !b.locked && (
        <foreignObject
          x={Math.max(0, Math.min(page.width - 250, x - 125))}
          y={Math.max(0, Math.min(page.height - 110, y - 55))}
          width={250}
          height={110}
          style={{ pointerEvents: 'auto' }}
          onPointerDown={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
        >
          <textarea
            autoFocus
            className="letterInput"
            onFocus={(e) => e.target.select()}
            value={b.text}
            onBlur={() => {
              type(false)
            }}
            onKeyDown={(e) => {
              if (
                !e.nativeEvent.isComposing &&
                (e.key === 'Escape' || (e.ctrlKey && e.key === 'Enter'))
              )
                e.currentTarget.blur()
            }}
            onChange={(e) =>
              edit({ page: page.id, id: b.id, field: 'text', value: e.target.value })
            }
            style={{
              width: '100%',
              height: '100%',
              fontSize: Math.min(32, s.size),
              fontFamily: s.font,
              resize: 'none',
              pointerEvents: 'auto',
            }}
          />
        </foreignObject>
      )}
    </g>
  )
}

function Handles({ page, f }: { page: Page; f: Panel }) {
  const start = useRef<{ x: number; y: number; rect: Panel['rect']; dir: string } | null>(null)
  const [x, y, w, h] = f.rect
  function end() {
    if (start.current) {
      start.current = null
      draggingBubble(false)
    }
  }
  return (
    <div
      className="handles"
      style={{
        left: x * 100 + '%',
        top: y * 100 + '%',
        width: w * 100 + '%',
        height: h * 100 + '%',
      }}
      onPointerDown={(e) => {
        if (e.button !== 0) return
        e.currentTarget.setPointerCapture(e.pointerId)
        start.current = {
          x: e.clientX,
          y: e.clientY,
          rect: f.rect,
          dir: (e.target as HTMLElement).dataset.dir ?? '',
        }
        draggingBubble(true)
      }}
      onPointerMove={(e) => {
        const s = start.current
        if (!s) return
        const box = e.currentTarget.parentElement!.getBoundingClientRect()
        const dx = (e.clientX - s.x) / box.width,
          dy = (e.clientY - s.y) / box.height
        const [x, y, w, h] = s.rect
        const l = s.dir.includes('w') ? Math.max(0, Math.min(x + w - 0.02, x + dx)) : x
        const t = s.dir.includes('n') ? Math.max(0, Math.min(y + h - 0.02, y + dy)) : y
        const r = s.dir.includes('e') ? Math.min(1, Math.max(x + 0.02, x + w + dx)) : x + w
        const b = s.dir.includes('s') ? Math.min(1, Math.max(y + 0.02, y + h + dy)) : y + h
        const rect: Panel['rect'] = s.dir
          ? [l, t, r - l, b - t]
          : [Math.max(0, Math.min(1 - w, x + dx)), Math.max(0, Math.min(1 - h, y + dy)), w, h]
        layout({ ...page, panels: page.panels.map((p) => (p.id === f.id ? { ...p, rect } : p)) })
      }}
      onLostPointerCapture={end}
      onPointerUp={end}
      onPointerCancel={end}
    >
      {['nw', 'ne', 'sw', 'se'].map((dir) => (
        <i
          key={dir}
          data-dir={dir}
          style={{
            left: dir.includes('w') ? 0 : '100%',
            top: dir.includes('n') ? 0 : '100%',
            cursor: dir + '-resize',
          }}
        />
      ))}
    </div>
  )
}
function Anchors({
  f,
  page,
  anchor,
  selectAnchor,
}: {
  f: Panel
  page: Page
  anchor?: string
  selectAnchor: (id: string) => void
}) {
  const [x, y, w, h] = f.rect
  const drag = useRef<string>('')
  function end() {
    if (drag.current) {
      drag.current = ''
      draggingBubble(false)
    }
  }
  const items = f.anchors ?? []
  const selected = items.find((t) => t.id === anchor) ?? items[0]
  return (
    <div
      className="anchors"
      style={{
        left: x * 100 + '%',
        top: y * 100 + '%',
        width: w * 100 + '%',
        height: h * 100 + '%',
      }}
    >
      {items.map(
        (a, i) =>
          a.enabled && (
            <button
              key={a.id}
              title={a.role.name}
              onClick={() => selectAnchor(a.id)}
              className={a === selected ? 'chosen' : ''}
              style={{ left: a.center[0] * 100 + '%', top: a.center[1] * 100 + '%' }}
              onPointerDown={(e) => {
                if (e.button !== 0) return
                selectAnchor(a.id)
                drag.current = a.id
                e.currentTarget.setPointerCapture(e.pointerId)
                draggingBubble(true)
              }}
              onPointerMove={(e) => {
                if (drag.current !== a.id) return
                const r = e.currentTarget.parentElement!.getBoundingClientRect()
                edit({
                  page: page.id,
                  id: f.id,
                  field: 'anchors',
                  value: items.map((t) =>
                    t === a
                      ? {
                          ...t,
                          center: [
                            clamp((e.clientX - r.left) / r.width),
                            clamp((e.clientY - r.top) / r.height),
                          ],
                        }
                      : t,
                  ),
                })
              }}
              onLostPointerCapture={end}
              onPointerUp={end}
              onPointerCancel={end}
            >
              {i + 1}
            </button>
          ),
      )}
    </div>
  )
}
export function Paper({
  group,
  guideView,
  anchor,
  selectAnchor,
  page,
  session,
  selected,
  select,
  mini,
  drop,
  adjust,
  geometry,
}: Props) {
  const order = stack(page)
  const depth = (id: string) => 2 * order.indexOf(id) + 2
  const move = useRef<{
    x: number
    y: number
    id: string
    rect: Panel['rect']
    started: boolean
  } | null>(null)
  function release() {
    if (move.current?.started) draggingBubble(false)
    move.current = null
  }
  const ink = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const canvas = ink.current
    if (!canvas) return
    const ctx = canvas.getContext('2d')!
    ctx.clearRect(0, 0, page.width, page.height)
    for (const s of page.ink ?? []) paint(ctx, s)
  }, [page.ink, page.width, page.height])
  const frame = page.panels.find((t) => t.id === selected)
  return (
    <div
      className={mini ? 'paper mini' : 'paper'}
      style={{ aspectRatio: page.width + '/' + page.height }}
    >
      {page.whole && page.full?.image && (
        <Illustration
          mini={mini}
          key={page.full.image}
          name={page.full.image}
          session={session}
          crop={page.full.crop}
          framing={page.full.framing}
          aspect={page.width / page.height}
          adjust={adjust}
        />
      )}
      {page.panels.map(({ id, rect: [x, y, w, h], image, crop, framing, prompt }, i) => (
        <div
          key={id}
          data-object={select ? id : undefined}
          className={
            'frame ' + (page.whole ? 'wholeFrame ' : '') + (selected === id ? 'selected' : '')
          }
          onPointerDown={(e) => {
            if (!select || !geometry || e.button !== 0) return
            e.currentTarget.setPointerCapture(e.pointerId)
            move.current = {
              x: e.clientX,
              y: e.clientY,
              id,
              rect: page.panels[i].rect,
              started: false,
            }
            select(id)
          }}
          onPointerMove={(e) => {
            const state = move.current
            if (!state || state.id !== id) return
            const dx = e.clientX - state.x,
              dy = e.clientY - state.y
            if (!state.started && Math.hypot(dx, dy) < 3) return
            if (!state.started) {
              state.started = true
              draggingBubble(true)
            }
            const box = e.currentTarget.parentElement!.getBoundingClientRect()
            const [sx, sy, w, h] = state.rect
            const rect: Panel['rect'] = [
              Math.max(0, Math.min(1 - w, sx + dx / box.width)),
              Math.max(0, Math.min(1 - h, sy + dy / box.height)),
              w,
              h,
            ]
            layout({ ...page, panels: page.panels.map((t) => (t.id === id ? { ...t, rect } : t)) })
          }}
          onPointerUp={release}
          onPointerCancel={release}
          onLostPointerCapture={release}
          onClick={() => select?.(id)}
          onDragOver={(e) => {
            if (drop) {
              e.preventDefault()
              e.currentTarget.classList.add('over')
            }
          }}
          onDragLeave={(e) => e.currentTarget.classList.remove('over')}
          onDrop={(e) => {
            e.preventDefault()
            e.currentTarget.classList.remove('over')
            drop?.(page.whole && page.full ? page.full.id : id, Array.from(e.dataTransfer.files))
          }}
          style={{
            zIndex: depth(id),
            cursor: geometry ? 'move' : undefined,
            clipPath:
              'polygon(' +
              points(page.panels[i])
                .map(([a, b]) => a + '% ' + b + '%')
                .join(',') +
              ')',
            border: 0,
            left: x * 100 + '%',
            top: y * 100 + '%',
            width: w * 100 + '%',
            height: h * 100 + '%',
          }}
        >
          {page.whole ? null : image ? (
            <Illustration
              key={image}
              session={session}
              mini={mini}
              name={image}
              crop={crop}
              framing={framing}
              aspect={(w * page.width) / (h * page.height)}
              adjust={selected === id ? adjust : undefined}
            />
          ) : (
            <span>{!mini && (prompt || '空画格')}</span>
          )}
          <svg
            viewBox="0 0 100 100"
            width="100%"
            height="100%"
            preserveAspectRatio="none"
            style={{ pointerEvents: 'none' }}
          >
            <polygon
              points={points(page.panels[i]).join(' ')}
              fill="none"
              vectorEffect="non-scaling-stroke"
              stroke={selected === id ? '#315fdf' : '#161920'}
              strokeWidth={
                page.whole && !guideView && page.full?.image && selected !== id
                  ? 0
                  : selected === id
                    ? 5
                    : (page.panels[i].border ?? 3) * (mini ? 0.55 : 1.15)
              }
            />
          </svg>
          {selected === id && <b>{i + 1}</b>}
        </div>
      ))}
      {!!page.ink?.length && (
        <canvas
          style={{
            zIndex: Math.min(
              depth('') + 2 * order.length + 1,
              ...page.bubbles.map((t) => depth(t.id) - 1),
            ),
          }}
          className="ink"
          width={page.width}
          height={page.height}
          ref={ink}
        />
      )}
      {frame && selectAnchor && (
        <Anchors f={frame} page={page} anchor={anchor} selectAnchor={selectAnchor} />
      )}
      {geometry && frame && <Handles page={page} f={frame} />}
      {page.bubbles.map((b) => (
        <svg
          key={b.id}
          className="letter"
          style={{ zIndex: depth(b.id) }}
          viewBox={'0 0 ' + page.width + ' ' + page.height}
        >
          <Balloon
            key={b.id}
            group={group}
            session={session}
            page={page}
            b={b}
            chosen={selected === b.id}
            select={select}
          />
        </svg>
      ))}
    </div>
  )
}
