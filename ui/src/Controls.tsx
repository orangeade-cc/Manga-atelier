import { FontMenu } from './FontMenu'
import {
  Eye,
  EyeOff,
  Lock,
  Unlock,
  AlignHorizontalJustifyCenter,
  ArrowDownWideNarrow,
  ArrowRight,
  MessageSquare,
  BookmarkCheck,
  RotateCcw,
} from 'lucide-react'
import { supportsTail } from './ShapePicker'
import { COMIC_BUBBLE_SHAPES } from './bubbleGeometry'
import { Slider } from './Slider'
import { invoke } from '@tauri-apps/api/core'
import { view } from './project'
import { withDraft } from './model'
import { generating } from './Generator'
import { defaultArtist } from './prompts'
import { useState, useRef, useLayoutEffect } from 'react'
import {
  ArrowUp,
  ArrowDown,
  Copy,
  Trash2,
  Plus,
  Settings2,
  X,
  Columns2,
  Rows2,
  MessageCircle,
  Type,
  Frame,
  LayoutGrid,
} from 'lucide-react'
import {
  COMIC_LAYOUT_TEMPLATES as library,
  COMIC_LAYOUT_TEMPLATE_CATEGORIES as groups,
} from './templates'
import { applyLayout, newPage, points, shapes, split, style, uid, type Shape } from './layout'
import { arrange, layout } from './project'
import type { Page, Panel, Bubble, Lettering } from './model'

export function PageBar({ pages, i, go }: { pages: Page[]; i: number; go: (p: Page) => void }) {
  const p = pages[i]
  async function insert(copy: boolean) {
    const page = copy
      ? { ...p, review: undefined, id: uid(), title: p.title + ' 副本' }
      : { ...newPage(p), artist: p ? p.artist : defaultArtist() }
    const list = pages.slice()
    list.splice(i + 1, 0, page)
    if (await arrange({ op: 'insert_page', page, before: pages[i + 1]?.id }, list)) go(page)
  }
  async function move(d: number) {
    const list = pages.slice()
    list.splice(i, 1)
    list.splice(i + d, 0, p)
    await arrange({ op: 'move_page', page_id: p.id, before: list[i + d + 1]?.id }, list)
  }
  async function remove() {
    if (generating()) {
      alert('请等生成结束后移除页面')
      return
    }
    if (!confirm('从工程移除第 ' + (i + 1) + ' 页「' + p.title + '」？历史版本和图片仍保留。'))
      return
    const list = pages.filter((t) => t !== p)
    if ((await arrange({ op: 'remove_page', page_id: p.id }, list)) && list.length)
      go(list[Math.min(i, list.length - 1)])
  }
  return (
    <div className="pagebar">
      <button onClick={() => insert(false)}>
        <Plus />
        新页
      </button>
      {p && (
        <>
          <button title="复制本页" onClick={() => insert(true)}>
            <Copy />
          </button>
          <button title="上移页面" disabled={!i} onClick={() => move(-1)}>
            <ArrowUp />
          </button>
          <button title="下移页面" disabled={i === pages.length - 1} onClick={() => move(1)}>
            <ArrowDown />
          </button>
          <button title="移除本页" onClick={remove}>
            <Trash2 />
          </button>
        </>
      )}
    </div>
  )
}

type Tools = { p: Page; pick: (id: string) => void }
export function addBubble({ p, pick }: Tools, text = false, shape?: Lettering['shape']) {
  const b: Bubble = {
    id: uid(),
    center: [0.5, 0.36],
    tail: [0.66, 0.51],
    text: text ? '标题' : '对白',
  }
  for (let i = 0; i < 9; i++) {
    const x = [0.5, 0.76, 0.24][i % 3],
      y = [0.36, 0.64, 0.15][Math.floor(i / 3)]
    if (
      !p.bubbles.some((t) => Math.abs(t.center[0] - x) < 0.2 && Math.abs(t.center[1] - y) < 0.2)
    ) {
      b.center = [x, y]
      b.tail = [x + (x > 0.5 ? -0.15 : 0.15), y + 0.15]
      break
    }
  }
  if (text) b.style = { ...style(b, p), shape: 'text', horizontal: true, size: 54 }
  if (!text) {
    const defaults = JSON.parse(localStorage.getItem('bubble-default') ?? 'null')
    b.style = { ...style(b, p), size: 18 }
    if (defaults) {
      b.style = defaults.style
      b.opacity = defaults.opacity
    }
  }
  if (shape) b.style = { ...style(b, p), shape }
  layout({ ...p, bubbles: [...p.bubbles, b] })
  pick(b.id)
}
export async function sticker(
  file: File,
  p: Page,
  pick: (id: string) => void,
  at: [number, number] = [0.5, 0.5],
) {
  const session = view().active?.session
  if (!session) return
  const url = URL.createObjectURL(file)
  try {
    const img = new Image()
    img.src = url
    await img.decode()
    const ratio = img.naturalWidth / img.naturalHeight
    const canvas = document.createElement('canvas')
    const scale = Math.min(1, 4096 / Math.max(img.naturalWidth, img.naturalHeight))
    canvas.width = Math.max(1, Math.round(img.naturalWidth * scale))
    canvas.height = Math.max(1, Math.round(img.naturalHeight * scale))
    canvas.getContext('2d')!.drawImage(img, 0, 0, canvas.width, canvas.height)
    const bytes = await new Promise<Blob>((yes, no) =>
      canvas.toBlob((b) => (b ? yes(b) : no(Error('贴图转换失败')))),
    )
    const name = await invoke<string>('store_image', await bytes.arrayBuffer(), {
      headers: { 'x-session': String(session) },
    })
    const state = view(),
      base = state.active?.snapshot.book.pages.find((t) => t.id === p.id)
    if (!base || state.active?.session !== session) return
    const current = withDraft(base, state.draft)
    const b: Bubble = {
      id: uid(),
      text: file.name,
      center: at,
      tail: at,
      ratio,
      sticker: name,
    }
    b.style = {
      ...style(b, p),
      shape: 'text',
      size: Math.max(8, Math.min(512, Math.round(Math.min(p.width, p.height * ratio) * 0.32))),
    }
    layout({ ...current, bubbles: [...current.bubbles, b] })
    pick(b.id)
  } catch (e) {
    alert('贴图导入失败 ' + String(e))
  } finally {
    URL.revokeObjectURL(url)
  }
}
export function Toolbox({ p, pick }: Tools) {
  const [tab, setTab] = useState('')
  const [name, setName] = useState('')
  const [gap, setGap] = useState(10)
  const [custom, setCustom] = useState<{ label: string; items: Shape[] }[]>(() =>
    JSON.parse(localStorage.getItem('layouts') ?? '[]'),
  )
  function save() {
    const label = name || '我的模板 ' + (custom.length + 1)
    if (!label?.trim()) return
    const next = [
      ...custom,
      { label, items: p.panels.map(({ rect, polygon, border }) => ({ rect, polygon, border })) },
    ]
    localStorage.setItem('layouts', JSON.stringify(next))
    setCustom(next)
    setName('')
    setTab('mine')
  }
  function apply(items: Shape[]) {
    if (
      items.length < p.panels.length &&
      !confirm('这套模板将移除末尾 ' + (p.panels.length - items.length) + ' 格，可撤销。继续吗？')
    )
      return
    const page = applyLayout(p, items)
    layout(page)
    pick(page.panels[0].id)
    setTab('')
  }
  function add() {
    const f: Panel = { id: uid(), rect: [0.1, 0.1, 0.4, 0.3], prompt: '', negative: '' }
    layout({ ...p, panels: [...p.panels, f] })
    pick(f.id)
  }
  return (
    <>
      <div className="toolbox">
        <button title="页面设置" onClick={() => setTab('page')}>
          <Settings2 />
          页面
        </button>
        <button onClick={() => setTab('narrative')}>
          <LayoutGrid />
          模板
        </button>
        <button onClick={add}>
          <Frame />
          加格
        </button>
        <button title="B" onClick={() => addBubble({ p, pick })}>
          <MessageCircle />
          气泡
        </button>
      </div>
      {tab && (
        <div
          className="veil"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setTab('')
          }}
          onKeyDown={(e) => {
            if (e.key === 'Escape') setTab('')
          }}
        >
          <article className="layouts">
            <h3>
              {tab === 'page' ? '页面设置' : '分镜模板'}
              <div className="grow" />
              <button onClick={() => setTab('')}>
                <X />
              </button>
            </h3>
            {tab === 'page' ? (
              <form
                onSubmit={(e) => {
                  e.preventDefault()
                  const d = new FormData(e.currentTarget)
                  layout({
                    ...p,
                    title: String(d.get('title')),
                    width: Number(d.get('width')),
                    height: Number(d.get('height')),
                  })
                  setTab('')
                }}
              >
                <label>
                  页名
                  <input name="title" defaultValue={p.title} autoFocus />
                </label>
                <label>
                  宽度 px
                  <input
                    type="number"
                    required
                    min={64}
                    max={16384}
                    name="width"
                    defaultValue={p.width}
                  />
                </label>
                <label>
                  高度 px
                  <input
                    type="number"
                    required
                    min={64}
                    max={16384}
                    name="height"
                    defaultValue={p.height}
                  />
                </label>
                <button className="save">应用</button>
              </form>
            ) : (
              <>
                <div className="row">
                  {[...groups, { id: 'mine', label: '我的模板' }].map((g) => (
                    <button
                      key={g.id}
                      className={tab === g.id ? 'active' : ''}
                      onClick={() => setTab(g.id)}
                    >
                      {g.label}
                    </button>
                  ))}
                </div>
                <div className="row">
                  <Slider label="格间距" min={0} max={32} value={gap} change={setGap} unit="px" />{' '}
                  <div className="grow" />
                  <input
                    className="templateName"
                    placeholder="模板名称"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                  />
                  <button disabled={!p.panels.length} onClick={save}>
                    存为模板
                  </button>
                </div>
                <div className="layoutsGrid">
                  {(tab === 'mine'
                    ? custom
                    : library.flatMap((t, i) =>
                        t.category === tab ? [{ label: t.label, items: shapes(i, gap, p) }] : [],
                      )
                  ).map(({ label, items }, i) => (
                    <button key={i} onClick={() => apply(items)}>
                      <svg width="88" height="115" viewBox="0 0 100 140">
                        {items.map((f, j) => (
                          <polygon
                            key={j}
                            strokeWidth={1.6}
                            fill="#e6ebf4"
                            stroke={f.border === 0 ? 'none' : '#52647d'}
                            points={points(f)
                              .map(([x, y]) => [
                                100 * f.rect[0] + x * f.rect[2],
                                140 * f.rect[1] + y * 1.4 * f.rect[3],
                              ])
                              .join(' ')}
                          />
                        ))}
                      </svg>
                      {label}
                    </button>
                  ))}
                </div>
                <small>按画格顺序保留图稿和提示词，气泡位置保持不变。</small>
              </>
            )}
          </article>
        </div>
      )}
    </>
  )
}
function range(
  label: string,
  value: number,
  min: number,
  max: number,
  change: (v: number) => void,
) {
  return (
    <Slider
      label={label}
      value={value}
      min={min}
      max={max}
      editing
      change={change}
      unit={
        label.includes('旋转')
          ? '°'
          : label === '不透明度'
            ? '%'
            : label === '字号' || label === '描边'
              ? 'px'
              : ''
      }
    />
  )
}
export function Options({ p, pick, f, b }: Tools & { f?: Panel; b?: Bubble }) {
  const [saved, mark] = useState('')
  const item = f ?? b
  if (!item) return null
  function update(patch: Partial<Panel>) {
    layout({ ...p, panels: p.panels.map((t) => (t === f ? { ...t, ...patch } : t)) })
  }
  const s = b && style(b, p)
  function set(patch: Partial<Lettering>) {
    layout({
      ...p,
      bubbles: p.bubbles.map((t) => (t === b ? { ...t, style: { ...s!, ...patch } } : t)),
    })
  }
  return (
    <>
      {f && (
        <>
          <div className="row">
            <button onClick={() => layout(split(p, f, true))}>
              <Columns2 />
              左右切分
            </button>
            <button onClick={() => layout(split(p, f, false))}>
              <Rows2 />
              上下切分
            </button>
          </div>
          <details>
            <summary>画格位置与边框</summary>
            {f.rect.map((v, i) =>
              range(
                ['左', '上', '宽', '高'][i],
                Math.round(v * 1000),
                i < 2 ? 0 : 10,
                Math.floor((1 - f.rect[(i + 2) % 4]) * 1000 + 1e-8),
                (n) => {
                  const rect: Panel['rect'] = [...f.rect]
                  rect[i] = n / 1000
                  update({ rect })
                },
              ),
            )}
            {range('边框', f.border ?? 3, 0, 16, (border) => update({ border }))}
          </details>
        </>
      )}
      {b && (
        <>
          <div className="row">
            <button
              className={b.hidden ? 'active' : ''}
              onClick={() =>
                layout({
                  ...p,
                  bubbles: p.bubbles.map((t) => (t === b ? { ...b, hidden: !b.hidden } : t)),
                })
              }
            >
              {b.hidden ? <EyeOff /> : <Eye />}
              {b.hidden ? '显示' : '隐藏'}
            </button>
            <button
              className={b.locked ? 'active' : ''}
              onClick={() =>
                layout({
                  ...p,
                  bubbles: p.bubbles.map((t) => (t === b ? { ...b, locked: !b.locked } : t)),
                })
              }
            >
              {b.locked ? <Lock /> : <Unlock />}
              {b.locked ? '解锁' : '锁定位置'}
            </button>
            <button
              onClick={() =>
                layout({
                  ...p,
                  bubbles: p.bubbles.map((t) =>
                    t === b ? { ...b, center: [0.5, b.center[1]] } : t,
                  ),
                })
              }
            >
              <AlignHorizontalJustifyCenter />
              水平居中
            </button>
          </div>
          {range('不透明度', Math.round((b.opacity ?? 1) * 100), 0, 100, (n) =>
            layout({
              ...p,
              bubbles: p.bubbles.map((t) => (t === b ? { ...b, opacity: n / 100 } : t)),
            }),
          )}
        </>
      )}
      {b?.sticker && s && (
        <>
          {range('宽度', s.size, 6, Math.min(16384, Math.max(p.width * 2, s.size)), (size) =>
            set({ size }),
          )}
        </>
      )}
      {s && !b?.sticker && (
        <>
          <div className="fontAdjust">
            {range('字号', s.size, 6, Math.max(160, s.size), (size) => set({ size }))}
            <div>
              {' '}
              <button
                title="减小字号"
                disabled={s.size <= 6}
                onClick={() => set({ size: s.size - 1 })}
              >
                A−
              </button>
              <button
                title="增大字号"
                disabled={s.size >= 512}
                onClick={() => set({ size: s.size + 1 })}
              >
                A+
              </button>
            </div>
          </div>
          <div className="row">
            <button onClick={() => set({ horizontal: !s.horizontal })}>
              {s.horizontal ? <ArrowRight /> : <ArrowDownWideNarrow />}
              {s.horizontal ? '横排' : '竖排'}
            </button>
            {supportsTail(s.shape) && (
              <button className={s.tail ? 'active' : ''} onClick={() => set({ tail: !s.tail })}>
                <MessageSquare />
                尾巴
              </button>
            )}
          </div>
          <FontMenu style={s} change={set} />
          {range('每行字数', s.wrap ?? 9, 1, 48, (wrap) => set({ wrap }))}
          <details>
            <summary>描边</summary>
            <div className="row">
              描边色
              <input
                type="color"
                value={s.stroke ?? '#101820'}
                onChange={(e) => set({ stroke: e.target.value })}
              />
            </div>
            {range('描边', s.outline ?? 0, 0, 20, (outline) => set({ outline }))}
          </details>
          <div className="row">
            字色
            <input type="color" value={s.color} onChange={(e) => set({ color: e.target.value })} />
            底色
            <input type="color" value={s.fill} onChange={(e) => set({ fill: e.target.value })} />
          </div>
          {s.shape !== 'text' && (
            <div className="line">
              <button
                className="soft"
                title="仅影响今后手动添加的气泡"
                onClick={() => {
                  const value = JSON.stringify({ style: s, opacity: b?.opacity })
                  localStorage.setItem('bubble-default', value)
                  mark(value)
                }}
              >
                <BookmarkCheck />
                {saved === JSON.stringify({ style: s, opacity: b?.opacity })
                  ? '已设为默认'
                  : '设为默认气泡'}
              </button>
              <button
                onClick={() => {
                  localStorage.removeItem('bubble-default')
                  mark('reset')
                }}
              >
                <RotateCcw />
                {saved === 'reset' ? '已恢复' : '恢复初始默认'}
              </button>
            </div>
          )}
        </>
      )}
    </>
  )
}

// 用实际 SVG 对象的范围定位。包含尾尖，四周再留出指针热区。
export function BubbleTools({ p, b, pick }: Tools & { b: Bubble }) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const bar = ref.current!
    const host = bar.parentElement!
    const board = host.querySelector('.board')!
    function place() {
      const item = board.querySelector('[data-balloon-active]')
      if (!item) return
      const bounds = board.getBoundingClientRect(),
        box = item.getBoundingClientRect()
      const h = bar.offsetHeight,
        w = bar.offsetWidth
      const center = (box.left + box.right - w) / 2
      const left = Math.min(bounds.right - w - 10, Math.max(bounds.left + 10, center))
      const freeAbove = box.top - bounds.top > h + 24
      const freeBelow = bounds.bottom - box.bottom > h + 24
      const top = freeAbove ? box.top - h - 18 : freeBelow ? box.bottom + 18 : 0
      const parent = host.getBoundingClientRect()
      bar.classList.toggle('docked', !top)
      bar.style.left = left - parent.left + 'px'
      bar.style.top = top - parent.top + 'px'
      bar.style.visibility =
        top && box.top < bounds.bottom && box.bottom > bounds.top && bounds.width > w + 20
          ? 'visible'
          : 'hidden'
      if (!top && bounds.width > w + 20) {
        // 超长对白没有足够空位时，停靠在画布外的工具栏。
        bar.style.top = parent.height - h - 1 + 'px'
        bar.style.visibility = 'visible'
      }
    }
    place()
    const observer = new ResizeObserver(place)
    observer.observe(board)
    observer.observe(board.querySelector('.paper')!)
    board.addEventListener('scroll', place)
    return () => {
      observer.disconnect()
      board.removeEventListener('scroll', place)
    }
  })
  const s = style(b, p)
  function update(patch: Partial<Lettering>) {
    layout({
      ...p,
      bubbles: p.bubbles.map((t) => (t === b ? { ...t, style: { ...s, ...patch } } : t)),
    })
  }
  return (
    <div className="bubbleTools" ref={ref}>
      <select
        aria-label="框形"
        value={s.shape === 'box' ? 'caption' : s.shape}
        onChange={(e) => update({ shape: e.target.value as Lettering['shape'] })}
      >
        {COMIC_BUBBLE_SHAPES.map((t) => (
          <option key={t.id} value={t.id}>
            {t.label}
          </option>
        ))}
      </select>
      <button onClick={() => update({ horizontal: !s.horizontal })}>
        {s.horizontal ? '横排' : '竖排'}
      </button>
      {supportsTail(s.shape) && (
        <button className={s.tail ? 'active' : ''} onClick={() => update({ tail: !s.tail })}>
          尾巴
        </button>
      )}
      <button title="减小字号" disabled={s.size <= 6} onClick={() => update({ size: s.size - 1 })}>
        A−
      </button>
      <button
        title="增大字号"
        disabled={s.size >= 512}
        onClick={() => update({ size: s.size + 1 })}
      >
        A+
      </button>
      <button
        title="复制气泡"
        onClick={() => {
          const id = uid()
          layout({
            ...p,
            bubbles: [...p.bubbles, { ...b, id, center: [0.5, 0.5], tail: [0.65, 0.65] }],
          })
          pick(id)
        }}
      >
        <Copy />
      </button>
      <button
        title="删除气泡"
        onClick={() => {
          layout({ ...p, bubbles: p.bubbles.filter((t) => t !== b) })
          pick('')
        }}
      >
        <Trash2 />
      </button>
    </div>
  )
}
