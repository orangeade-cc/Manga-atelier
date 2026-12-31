import { Save, PenTool } from 'lucide-react'
import * as project from './project'
import { raster, renderMask } from './Finish'
import { useLayoutEffect } from 'react'
import {
  LayoutGrid,
  ChevronLeft,
  ChevronRight,
  Minus,
  Maximize,
  Minimize2,
  Expand,
  Hand,
  Grid2X2,
  Eraser,
  ImagePlus,
  ScanFace,
  Sticker,
  Trash2,
  BookmarkPlus,
  Eye,
} from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { FolderOpen, Plus, X, Undo2, Download } from 'lucide-react'
import type { Page, Stroke, Panel } from './model'
import { Surface, canvas, png, type Pen } from './Finish'
import { Slider } from './Slider'

type Item = {
  path?: string
  version?: string
  page?: Page
  pageId?: string
  name: string
  file?: File
  image?: string
  key?: number
  extra?: Item[]
}
type Args = {
  pageId?: string
  jump?: (id: string) => void
  pages?: Page[]
  session?: number
  close?: () => void
  hasPanel?: boolean
  useFile?: (file: File, kind: string) => Promise<void>
}
let db: Promise<IDBDatabase> | undefined
function library() {
  return (db ??= new Promise<IDBDatabase>((resolve, reject) => {
    const req = indexedDB.open('atelier-personal', 1)
    req.onupgradeneeded = () =>
      req.result.createObjectStore('images', { keyPath: 'key', autoIncrement: true })
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  }))
}
async function files(add: File[] = [], remove?: number) {
  const conn = await library()
  return new Promise<Item[]>((resolve, reject) => {
    const tx = conn.transaction('images', 'readwrite')
    const store = tx.objectStore('images')
    for (const file of add) store.add({ file, name: file.name })
    if (remove != null) store.delete(remove)
    const request = store.getAll()
    tx.oncomplete = () => resolve(request.result.reverse())
    tx.onabort = () => reject(tx.error)
  })
}
function mime(n: string) {
  return (
    (
      { jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp', svg: 'image/svg+xml' } as Record<
        string,
        string
      >
    )[n.split('.').pop()!.toLowerCase()] ?? 'image/png'
  )
}
async function get(item: Item, session?: number) {
  if (item.page)
    return new File([await png(await raster(item.page, session!))], item.name + '.png', {
      type: 'image/png',
    })
  if (item.path)
    return new File(
      [await invoke<ArrayBuffer>('viewer_read', { path: item.path })],
      item.name.split(/[\\/]/).at(-1)!,
      { type: mime(item.name) },
    )
  if (item.file) return item.file
  const bytes = await invoke<ArrayBuffer>('image_bytes', { session, name: item.image })
  return new File([bytes], item.image!, {
    type: 'image/' + item.image!.split('.').pop()!.replace('jpg', 'jpeg'),
  })
}
function Tile({ item, session, choose }: { item: Item; session?: number; choose: (t: Item) => void }) {
  const ref = useRef<HTMLButtonElement>(null),
    [src, set] = useState('')
  useEffect(() => {
    let url = '',
      live = true
    const observer = new IntersectionObserver(([e]) => {
      if (!e.isIntersecting) return
      observer.disconnect()
      void get(item, session)
        .then((f) => {
          if (live) {
            url = URL.createObjectURL(f)
            set(url)
          }
        })
        .catch(() => {})
    })
    observer.observe(ref.current!)
    return () => {
      live = false
      observer.disconnect()
      if (url) URL.revokeObjectURL(url)
    }
  }, [item.image, item.version, item.path, item.pageId, item.file, session])
  return (
    <button className="tile" ref={ref} onClick={() => choose(item)} title={item.name}>
      <div>{src && <img src={src} loading="lazy" />}</div>
      <span>{item.name}</span>
    </button>
  )
}
function typeFiles(list: FileList | null) {
  return Array.from(list ?? []).filter((f) => /\.(png|jpe?g|webp|svg)$/i.test(f.name))
}
type Note = { mask: Stroke[]; grid: number }
type Notes = Map<string, Note>
function idOf(t: Item) {
  return t.page
    ? 'page:' + t.page.id
    : (t.path ?? JSON.stringify([t.pageId, t.name, t.key, t.image, t.file?.lastModified]))
}
function noteFor(item: Item, edits: Notes): Note {
  return item.page
    ? { mask: item.page.mask ?? [], grid: item.page.grid ?? 14 }
    : (edits.get(idOf(item)) ?? { mask: [], grid: 14 })
}
async function original(item: Item, session?: number) {
  if (item.page) return raster(item.page, session!)
  const file = await get(item, session)
  const img = new window.Image(),
    url = URL.createObjectURL(file)
  try {
    img.src = url
    await img.decode()
    if (img.naturalWidth * img.naturalHeight > 40000000) throw Error('图片超过 4000 万像素')
    const c = canvas(img.naturalWidth, img.naturalHeight)
    c.getContext('2d')!.drawImage(img, 0, 0)
    return c
  } finally {
    URL.revokeObjectURL(url)
  }
}
function encodeHeader(name: string, version?: string) {
  return Array.from(new TextEncoder().encode(JSON.stringify([name, version])), (n) =>
    n.toString(16).padStart(2, '0'),
  ).join('')
}
function writePhoto(name: string, data: Uint8Array, version?: string) {
  return invoke<string>('viewer_save', data, { headers: { 'x-photo': encodeHeader(name, version) } })
}
function Sheet({
  t,
  i,
  session,
  active,
  paint,
  pen,
  set,
  zoom,
  fit,
  peek,
  note,
  update,
  measure,
  select,
}: {
  t: Item
  i: number
  session?: number
  active: boolean
  paint: boolean
  pen: Pen
  set: (v: Pen) => void
  zoom: number
  fit: boolean
  peek: boolean
  note: Note
  update: (t: Item, v: Note) => void
  measure: (w: number, h: number) => void
  select: () => void
}) {
  const ref = useRef<HTMLDivElement>(null),
    [near, show] = useState(false),
    [src, load] = useState<HTMLCanvasElement>(),
    [aspect, size] = useState(t.page ? t.page.width / t.page.height : 0.69),
    [error, say] = useState('')
  useEffect(() => {
    const ob = new IntersectionObserver(([entry]) => show(entry.isIntersecting), {
      root: ref.current!.closest('.viewDesk'),
      rootMargin: '500px 0px',
    })
    ob.observe(ref.current!)
    return () => ob.disconnect()
  }, [])
  const visible = near || active
  useEffect(() => {
    let live = true
    if (!visible) {
      load(undefined)
      return
    }
    say('')
    void original(t, session)
      .then((c) => {
        if (live) {
          load(c)
          size(c.width / c.height)
        }
      })
      .catch((e) => {
        if (live) say(String(e))
      })
    return () => {
      live = false
    }
  }, [
    visible,
    t.version,
    session,
    t.page && JSON.stringify({ ...t.page, mask: undefined, grid: undefined, review: undefined }),
  ])
  useLayoutEffect(() => {
    if (src && active) measure(src.width, src.height)
  }, [src, active])
  return (
    <div
      className={'toonSheet' + (active ? ' highlighted' : '')}
      data-sheet={i}
      ref={ref}
      style={{
        aspectRatio: String(aspect),
        width: fit
          ? 'min(100%, calc(var(--fit-height) * ' + aspect + '))'
          : zoom === 0
            ? 'min(100%, 920px)'
            : zoom === -1
              ? (src?.width ?? 980) + 'px'
              : zoom + 'px',
      }}
      onPointerDownCapture={select}
    >
      {src && (
        <div style={{ pointerEvents: paint ? 'auto' : 'none' }}>
          <Surface
            source={src}
            session={0}
            pen={pen}
            set={set}
            p={{
              id: 'image',
              title: t.name,
              width: src.width,
              height: src.height,
              panels: [],
              bubbles: [],
              mask: peek ? [] : note.mask,
              grid: note.grid,
            }}
            onStroke={(stroke) => update(t, { ...note, mask: [...note.mask, stroke] })}
          />
        </div>
      )}
      {error && <p className="error">{error}</p>}
    </div>
  )
}
function Viewer({
  edits,
  item,
  items,
  collection,
  session,
  choose,
  done,
  act,
  useFile,
  hasPanel,
  jump,
  reload,
}: {
  edits: { current: Notes }
  item: Item
  items: Item[]
  collection?: Item[]
  session?: number
  choose: (t: Item) => void
  done: () => void
  act: (kind: string) => Promise<void>
  useFile?: Args['useFile']
  hasPanel?: boolean
  jump?: Args['jump']
  reload: () => void
}) {
  const [paint, mode] = useState(false),
    [peek, hold] = useState(false),
    [zoom, scale] = useState(0),
    [fit, auto] = useState(false),
    [full, expand] = useState(false)
  const [single, toggle] = useState(false),
    [pen, set] = useState<Pen>({ mode: 'mask', size: 52, erase: false, color: '#111111' })
  const [notice, say] = useState(''),
    [busy, lock] = useState(false),
    [, render] = useState(0),
    [dims, measure] = useState([0, 0])
  const desk = useRef<HTMLDivElement>(null),
    pan = useRef<{ x: number; y: number } | null>(null)
  const index = Math.max(
    0,
    items.findIndex((t) => idOf(t) === idOf(item)),
  )
  const current = items[index] ?? item,
    key = idOf(current)
  const { grid, mask } = noteFor(current, edits.current)
  const modified = (collection ?? items).filter((t) => !t.page && edits.current.get(idOf(t))?.mask.length)
  const activeRef = useRef(index)
  activeRef.current = index
  function sheet(n: number) {
    return desk.current?.querySelector<HTMLElement>('[data-sheet="' + n + '"]')
  }
  function move(n: number) {
    if (!items[n]) return
    choose(items[n])
    activeRef.current = n
    say('')
    requestAnimationFrame(() => {
      const el = desk.current,
        target = sheet(n)
      if (el && target)
        el.scrollTop +=
          target.getBoundingClientRect().top - el.getBoundingClientRect().top -
          Math.max(0, (el.clientHeight - target.offsetHeight) / 2)
    })
  }
  useLayoutEffect(() => {
    move(index)
  }, [single])
  useEffect(() => {
    const el = desk.current!
    const ob = new ResizeObserver(() =>
      el.style.setProperty('--fit-height', Math.max(50, el.clientHeight - 12) + 'px'),
    )
    ob.observe(el)
    return () => ob.disconnect()
  }, [])
  function update(t: Item, v: Note) {
    if (t.page) {
      if (project.view().active?.session !== session) return
      project.edit({ page: t.page.id, id: t.page.id, field: 'mask', value: v })
    } else {
      edits.current.set(idOf(t), v)
      render((n) => n + 1)
    }
    say('')
  }
  function magnify(f: number, x?: number, y?: number) {
    const el = desk.current!,
      r = el.getBoundingClientRect(),
      n = activeRef.current
    const box = sheet(n)?.getBoundingClientRect()
    if (!box) return
    const u = x ?? r.x + r.width / 2,
      v = y ?? r.y + r.height / 2
    const dx = (u - box.left) / box.width,
      dy = (v - box.top) / box.height
    auto(false)
    scale(Math.max(120, Math.min(8500, box.width * f)))
    requestAnimationFrame(() => {
      const rect = sheet(n)?.getBoundingClientRect()
      if (rect) el.scrollBy(rect.left + dx * rect.width - u, rect.top + dy * rect.height - v)
    })
  }
  function resize(value: number) {
    auto(value === -2)
    scale(value === -2 ? 0 : value)
    move(index)
  }
  async function save(all = false) {
    if (busy || (!all && !current.page && !mask.length)) return
    lock(true)
    try {
      if (current.page) {
        say((await project.save()) ? '已保存工程' : '工程保存中')
        return
      }
      if (all) {
        if (!modified.length || !(await invoke<boolean>('viewer_output'))) return
        let count = 0
        for (const t of modified) {
          const note = noteFor(t, edits.current)
          const out = renderMask(await original(t, session), note.mask, note.grid)
          await writePhoto(t.name.split(/[\\/]/).at(-1)!, await png(out))
          say('已另存 ' + ++count + ' / ' + modified.length)
        }
        return
      }
      if (!mask.length) return
      const out = renderMask(await original(current, session), mask, grid)
      if (current.path && current.version) {
        const type = mime(current.name)
        if (type === 'image/svg+xml') throw Error('SVG 请用保存全部修改导出 PNG')
        const b = await new Promise<Blob>((ok, no) =>
          out.toBlob(
            (blob) => (blob && blob.type === type ? ok(blob) : no(Error('图片编码失败'))),
            type,
            0.98,
          ),
        )
        current.version = await writePhoto(
          current.path,
          new Uint8Array(await b.arrayBuffer()),
          current.version,
        )
        edits.current.delete(key)
        reload()
        say('已覆盖原图')
      } else if (current.key) {
        const conn = await library()
        const file = new File([await png(out)], current.name.replace(/\.[^.]+$/, '.png'), {
          type: 'image/png',
        })
        await new Promise<void>((ok, no) => {
          const tx = conn.transaction('images', 'readwrite')
          tx.objectStore('images').put({ key: current.key, name: file.name, file })
          tx.oncomplete = () => ok()
          tx.onabort = () => no(tx.error)
        })
        edits.current.delete(key)
        current.file = file
        current.version = String(Date.now())
        reload()
        say('已更新个人素材')
      } else say('拖入文件无写入路径，请用打开图片或保存全部修改')
    } catch (e) {
      say(String(e))
    } finally {
      lock(false)
    }
  }
  useEffect(() => {
    const el = desk.current!
    function wheel(e: WheelEvent) {
      if (e.ctrlKey) {
        e.preventDefault()
        magnify(e.deltaY > 0 ? 0.85 : 1 / 0.85, e.clientX, e.clientY)
      }
    }
    function keyboard(e: KeyboardEvent) {
      if (e.ctrlKey && e.key.toLowerCase() === 's') {
        e.preventDefault()
        e.stopImmediatePropagation()
        void save(e.shiftKey)
        return
      }
      if (e.target instanceof HTMLInputElement) return
      if (e.key === 'ArrowLeft' || e.key === 'PageUp') move(index - 1)
      else if (e.key === 'ArrowRight' || e.key === 'PageDown') move(index + 1)
      else if (e.key === 'Escape') {
        if (full) expand(false)
        else done()
      } else if (e.key === '0') resize(0)
      else if (e.key === '1') resize(-1)
      else if (e.key === '+' || e.key === '=') magnify(1.25)
      else if (e.key === '-') magnify(0.8)
      else if (e.ctrlKey && e.key === 'z' && mask.length)
        update(current, { grid, mask: mask.slice(0, -1) })
      else return
      e.preventDefault()
    }
    el.addEventListener('wheel', wheel, { passive: false })
    window.addEventListener('keydown', keyboard, true)
    return () => {
      el.removeEventListener('wheel', wheel)
      window.removeEventListener('keydown', keyboard, true)
    }
  })
  const allowPaint = !current.image || !!current.page
  return (
    <div className={'viewer ' + (full ? 'fullViewer' : '')}>
      <div className="line viewerTools">
        <button onClick={done} title="返回缩略图">
          <LayoutGrid />
        </button>
        <button title="上一张" disabled={index === 0} onClick={() => move(index - 1)}>
          <ChevronLeft />
        </button>
        <small>
          {index + 1} / {items.length}
        </small>
        <button title="下一张" disabled={index === items.length - 1} onClick={() => move(index + 1)}>
          <ChevronRight />
        </button>
        <b title={current.name}>{current.name}</b>
        <div className="grow" />
        <small>
          {dims[0]} × {dims[1]}
        </small>
        <button
          className={!single ? 'active' : ''}
          onClick={() => {
            toggle(!single)
            auto(false)
            scale(0)
          }}
        >
          {single ? '单页' : '长卷'}
        </button>
        <button title="缩小" onClick={() => magnify(0.8)}>
          <Minus />
        </button>
        <button title="原始尺寸" onClick={() => resize(-1)}>
          1:1
        </button>
        <button title="放大" onClick={() => magnify(1.25)}>
          <Plus />
        </button>
        <button title="适屏" onClick={() => resize(-2)}>
          <Maximize />
        </button>
        <button title="沉浸看图" onClick={() => expand(!full)}>
          {full ? <Minimize2 /> : <Expand />}
        </button>
      </div>
      <div
        ref={desk}
        className={'viewDesk toon ' + (paint ? 'inBrush' : '')}
        onScroll={(e) => {
          if (single || pan.current || busy) return
          const r = e.currentTarget.getBoundingClientRect()
          const center = r.top + e.currentTarget.clientHeight / 2
          let lo = 0, hi = items.length - 1
          while (lo < hi) {
            const mid = (lo + hi) >> 1
            const rect = sheet(mid)?.getBoundingClientRect()
            if (!rect) return
            if (rect.bottom <= center) lo = mid + 1
            else hi = mid
          }
          if (lo !== index && items[lo]) {
            choose(items[lo])
            say('')
          }
        }}
        onDoubleClick={() => {
          if (!paint) resize(zoom === -1 ? 0 : -1)
        }}
        onPointerDownCapture={(e) => {
          if (busy) {
            e.preventDefault()
            e.stopPropagation()
            return
          }
          if ((!paint && e.button === 0) || e.button === 1) {
            const n = (e.target as HTMLElement).closest<HTMLElement>('[data-sheet]')?.dataset.sheet
            if (n !== undefined && items[+n]) choose(items[+n])
            const el = e.currentTarget
            el.setPointerCapture(e.pointerId)
            pan.current = { x: el.scrollLeft + e.clientX, y: el.scrollTop + e.clientY }
          }
        }}
        onPointerMove={(e) => {
          if (pan.current)
            e.currentTarget.scrollTo(pan.current.x - e.clientX, pan.current.y - e.clientY)
        }}
        onLostPointerCapture={() => {
          if (pan.current) {
            pan.current = null
            desk.current?.dispatchEvent(new Event('scroll'))
          }
        }}
      >
        {items.map((t, i) =>
          single && i !== index ? null : (
            <Sheet
              key={idOf(t)}
              i={i}
              t={t}
              active={i === index}
              paint={paint && allowPaint}
              session={session}
              zoom={zoom}
              fit={fit}
              peek={peek}
              note={noteFor(t, edits.current)}
              update={update}
              measure={(w, h) => measure([w, h])}
              pen={pen}
              set={set}
              select={() => {
                if (i !== index) choose(t)
              }}
            />
          ),
        )}
      </div>
      {notice && <small>{notice}</small>}
      <div className="line viewerActions">
        {allowPaint && (
          <div className="segments">
            <button className={!paint ? 'active' : ''} onClick={() => mode(false)}>
              <Hand />
              看图
            </button>
            <button className={paint ? 'active' : ''} onClick={() => mode(true)}>
              <Grid2X2 />
              打码
            </button>
          </div>
        )}
        {paint && allowPaint ? (
          <>
            <button
              className={pen.erase ? 'active' : ''}
              title="橡皮"
              onClick={() => set({ ...pen, erase: !pen.erase })}
            >
              <Eraser />
            </button>
            <Slider
              label="笔径"
              value={pen.size}
              min={2}
              max={320}
              change={(size) => set({ ...pen, size })}
            />
            <Slider
              label="格宽"
              value={grid}
              min={2}
              max={256}
              change={(v) => update(current, { mask, grid: v })}
            />
          </>
        ) : (
          !current.page && (
            <>
              {useFile && (
                <>
                  {hasPanel && current.file?.type !== 'image/svg+xml' && (
                    <>
                      <button onClick={() => act('底图')}>
                        <ImagePlus />
                        底图
                      </button>
                      <button onClick={() => act('参考')}>
                        <ScanFace />
                        精准参考
                      </button>
                    </>
                  )}
                  <button onClick={() => act('贴图')}>
                    <Sticker />
                    贴图
                  </button>
                </>
              )}
              <button
                title={current.key ? '移出个人库' : '加入个人库'}
                onClick={() => act(current.key ? '移除' : '收藏')}
              >
                {current.key ? <Trash2 /> : <BookmarkPlus />}
              </button>
            </>
          )
        )}
        <div className="grow" />
        {!!mask.length && (
          <>
            <button
              title="按住查看原图"
              onPointerDown={(e) => {
                e.currentTarget.setPointerCapture(e.pointerId)
                hold(true)
              }}
              onLostPointerCapture={() => hold(false)}
            >
              <Eye />
            </button>
            <button title="撤销一笔" onClick={() => update(current, { mask: mask.slice(0, -1), grid })}>
              <Undo2 />
            </button>
          </>
        )}
        {current.pageId && jump && (
          <button onClick={() => jump(current.pageId!)}>
            <PenTool />
            编辑此页
          </button>
        )}
        {allowPaint && (
          <button
            className="save"
            title="保存 Ctrl+S"
            disabled={busy || (!current.page && !mask.length)}
            onClick={() => save()}
          >
            <Save />
            保存
          </button>
        )}
        {!current.page && !!modified.length && (
          <button disabled={busy} onClick={() => save(true)}>
            <Download />
            保存全部修改 ({modified.length})
          </button>
        )}
      </div>
    </div>
  )
}
export function Materials({ pages, pageId, jump, session, close, hasPanel, useFile }: Args) {
  const [tab, go] = useState(pageId ? '漫画页' : pages ? '工程素材' : '本地文件夹'),
    [mine, list] = useState<Item[]>([]),
    [local, scan] = useState<Item[]>([])
  const book: Item[] =
    pages?.map((page, i) => ({ page, pageId: page.id, name: String(i + 1) + ' · ' + page.title })) ?? []
  const [focus, show] = useState<Item | undefined>(() => book.find((t) => t.pageId === pageId)),
    [query, search] = useState(''),
    [error, report] = useState('')
  const edits = useRef<Notes>(new Map())
  const [dirs, folders] = useState<string[]>([]),
    [dir, setDir] = useState('')
  const request = useRef(0)
  async function browse(path?: string) {
    const seq = ++request.current
    try {
      const result = await invoke<Item[]>('viewer_open', { dir: path ?? null })
      if (seq !== request.current || (!result.length && !path)) return
      const sorted = result.sort((a, b) => a.name.localeCompare(b.name, 'zh', { numeric: true }))
      scan(sorted)
      setDir(path ?? '')
      report('')
      search('')
      if (path) localStorage.setItem('viewer-last', path)
      if (!path) show(sorted[0])
    } catch (e) {
      if (seq === request.current) report(String(e))
    }
  }
  async function refresh(add = false, remove?: string) {
    try {
      const foldersList = await invoke<string[]>('viewer_folders', { add, remove: remove ?? null })
      folders(foldersList)
      const last = localStorage.getItem('viewer-last')
      const path = add ? foldersList[0] : (foldersList.find((v) => v === last) ?? foldersList[0])
      if (path) await browse(path)
      else {
        scan([])
        setDir('')
      }
    } catch (e) {
      report(String(e))
    }
  }
  useEffect(() => {
    if (tab === '本地文件夹' && !dirs.length && !local.length) void refresh()
  }, [tab])
  useEffect(() => {
    files()
      .then(list)
      .catch((e) => report(String(e)))
  }, [])
  async function act(kind: string) {
    if (!focus) return
    try {
      const f = await get(focus, session)
      if (kind === '收藏') {
        list(await files([f]))
        report('已加入个人库')
      } else if (kind === '移除') {
        if (confirm('从个人素材移除该副本？原文件不受影响。')) {
          list(await files([], focus.key))
          show(undefined)
        }
      } else await useFile?.(f, kind)
    } catch (e) {
      report(String(e))
    }
  }
  const visible = (name: string) => name.toLowerCase().includes(query.toLowerCase())
  function tiles(items: Item[]) {
    return (
      <div className="tiles">
        {items.map((t, i) => (
          <div key={t.key ?? i}>
            <Tile item={t} choose={show} session={session} />
            {!!t.extra?.length && (
              <details>
                <summary>候选 · {t.extra.length}</summary>
                {t.extra.map((extra, k) => (
                  <Tile key={k} item={extra} choose={show} session={session} />
                ))}
              </details>
            )}
          </div>
        ))}
      </div>
    )
  }
  const groups =
    pages
      ?.map((p, i) => {
        const group: Item[] = []
        function collect(f: Panel, name: string) {
          const extra = f.candidates?.map((t, n) => ({
            name: String(i + 1) + ' · ' + p.title + ' · ' + name + ' · 候选 ' + (n + 1),
            image: t.image,
          }))
          if (f.image)
            group.push({ name: String(i + 1) + ' · ' + p.title + ' · ' + name, image: f.image, extra })
          if (f.reference) group.push({ name: name + ' · 参考', image: f.reference })
        }
        p.panels.forEach((f, n) => collect(f, '格 ' + (n + 1)))
        if (p.full) collect(p.full, 'AI 整页')
        if (p.reference) group.push({ name: '本页参考', image: p.reference })
        for (const b of p.bubbles) if (b.sticker) group.push({ name: b.text, image: b.sticker })
        for (const t of group) {
          t.pageId = p.id
          for (const v of t.extra ?? []) v.pageId = p.id
        }
        return { p, i, group }
      })
      .filter((t) => t.group.length && visible(t.p.title)) ?? []
  function openFiles(input: FileList | null, preview: boolean) {
    const items = typeFiles(input)
      .map((file) => ({ name: file.webkitRelativePath || file.name, file }))
      .sort((a, b) => a.name.localeCompare(b.name, 'zh', { numeric: true }))
    if (!items.length) return
    ++request.current
    setDir('')
    go('本地文件夹')
    search('')
    scan(items)
    show(preview ? items[0] : undefined)
    report('')
  }
  const folder = tab === '本地文件夹'
  const all =
    tab === '漫画页'
      ? book.filter((t) => visible(t.name))
      : tab === '工程素材'
        ? groups.flatMap((g) => g.group.flatMap((t) => [t, ...(t.extra ?? [])]))
        : (folder ? local : mine).filter((t) => visible(t.name))

  return (
    <div
      className="materials"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault()
        e.stopPropagation()
        openFiles(e.dataTransfer.files, true)
      }}
    >
      {!focus && (
        <div className="line">
          <div className="segments">
            {[...(pages ? ['漫画页', '工程素材'] : []), '个人素材', '本地文件夹'].map((t) => (
              <button
                key={t}
                className={tab === t ? 'active' : ''}
                onClick={() => {
                  go(t)
                  search('')
                  show(undefined)
                }}
              >
                {t}
              </button>
            ))}
          </div>
          <div className="grow" />
          <input placeholder="搜索名称" value={query} onChange={(e) => search(e.target.value)} />
          {folder ? (
            <>
              <button className="soft" onClick={() => browse()}>
                <Plus />
                打开图片
              </button>
              <button className="soft" onClick={() => refresh(true)}>
                <FolderOpen />
                选择文件夹
              </button>
            </>
          ) : (
            tab === '个人素材' && (
              <label className="sticker">
                <Plus />
                导入图片
                <input
                  type="file"
                  hidden
                  multiple
                  accept="image/png,image/jpeg,image/webp,image/svg+xml"
                  onChange={(e) => {
                    files(typeFiles(e.target.files))
                      .then(list)
                      .catch((e) => report(String(e)))
                    e.target.value = ''
                  }}
                />
              </label>
            )
          )}
          {close && (
            <button onClick={close} title="关闭素材库">
              <X />
            </button>
          )}
        </div>
      )}
      {folder && !focus && !!dirs.length && (
        <div className="line folderStrip">
          <select aria-label="常用目录" value={dir} onChange={(e) => browse(e.target.value)}>
            {!dir && (
              <option value="" disabled>
                临时图片
              </option>
            )}
            {dirs.map((d) => (
              <option key={d} value={d}>
                {d}
              </option>
            ))}
          </select>
          {dir && (
            <>
              <button onClick={() => browse(dir)}>刷新</button>
              <button title="从常用目录移除" onClick={() => refresh(false, dir)}>
                <X />
              </button>
            </>
          )}
        </div>
      )}
      {error && <small className={error === '已加入个人库' ? '' : 'error'}>{error}</small>}
      {focus ? (
        <Viewer
          edits={edits}
          jump={jump}
          reload={() => {
            scan((l) => [...l])
            list((l) => [...l])
          }}
          item={focus}
          items={all}
          collection={folder ? local : tab === '个人素材' ? mine : undefined}
          choose={(t) => {
            report('')
            show(t)
          }}
          session={session}
          done={() => {
            show(undefined)
            report('')
          }}
          act={act}
          useFile={useFile}
          hasPanel={hasPanel}
        />
      ) : (
        <div className="mediaScroll">
          {tab === '工程素材' ? (
            groups.map(({ p, i, group }) => (
              <div key={p.id}>
                <h3>
                  {String(i + 1).padStart(2, '0')}　{p.title}
                </h3>
                {tiles(group)}
              </div>
            ))
          ) : (
            <>
              {tiles(all)}
              {!all.length && <p>{query ? '没有匹配项' : folder ? '未选择文件夹' : '暂无收藏'}</p>}
            </>
          )}
        </div>
      )}
    </div>
  )
}
