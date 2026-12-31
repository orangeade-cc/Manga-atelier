import { Thumbnail } from './Thumbnail'
import { FloatBar } from './FloatBar'
import { stack, place } from './layers'
import { Preferences, fire, type Action } from './Commands'
import { copyOriginal, pasteObject, pasteImage, type Clip } from './clipboard'
import { Settings } from 'lucide-react'
import type { Point } from './model'
import { ContextMenu } from './ContextMenu'
import { Move, SquareDashed, LocateFixed, Languages, Trash2, CopyCheck } from 'lucide-react'
import { ShapePicker } from './ShapePicker'
import { style } from './layout'
import { usePanes } from './Panes'
import { reviewStamp, reviewed, reorder, nextPage } from './workspace'
import {
  Brush,
  MousePointer,
  Flag,
  CheckCircle2,
  CircleDashed,
  ArrowRight,
  Palette,
  Image,
  Grid3X3,
  GripVertical,
} from 'lucide-react'
import { Slider } from './Slider'
import { Home, rememberBook } from './Home'
import { Materials } from './Materials'
import { createPortal } from 'react-dom'
import { Images, Grid2X2, PenTool, Type, ImagePlus } from 'lucide-react'

import React, { useState, useEffect, useSyncExternalStore, useRef } from 'react'
import { createRoot } from 'react-dom/client'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  Undo2,
  Redo2,
  Upload,
  RotateCcw,
  FolderOpen,
  Save,
  PanelsTopLeft,
  Layers,
  ChevronLeft,
  ChevronRight,
  Minus,
  Plus,
  Maximize,
  MessageCircle,
  Frame,
  Eye,
  Check,
  MousePointer2,
} from 'lucide-react'
import * as project from './project'
import { conflicts, read, withDraft, type Opened, type Page } from './model'
import { invoke } from '@tauri-apps/api/core'
import { target, art, adopt, type Framing, type Take } from './model'
import { Illustration, Paper, clearImages } from './Paper'
import { BubbleTools, PageBar, Toolbox, Options, addBubble, sticker } from './Controls'
import { Artist, Scene, PromptPanel, Words } from './PromptPanel'
import { Generator, generating } from './Generator'
import { PenBar, Publish, Surface, type Pen } from './Finish'
import { Versions, Extras } from './Book'
import './style.css'
import './atelier.css'
import './studio.css'
import './p4.css'
import './p5.css'
import { Lock, Unlock, EyeOff, X, Search } from 'lucide-react'

import './p9.css'
function Editor({ doc, stage }: { doc: Opened; stage: HTMLDivElement }) {
  const { draft } = useSyncExternalStore(project.subscribe, project.view)
  const [id, choose] = useState(() => localStorage.getItem('page:' + doc.dir) ?? '')
  const [selected, setSelected] = useState('')
  const { size: panes, split } = usePanes()
  const moving = useRef('')
  const layerDrag = useRef('')
  const [dropAt, setDrop] = useState('')
  const [tab, setTab] = useState('')
  const [media, setMedia] = useState(false)
  const [viewerPage, setViewerPage] = useState<string>()
  function viewPage(page: string) {
    setViewerPage(page)
    setMedia(true)
  }
  function closeMedia() {
    setViewerPage(undefined)
    setMedia(false)
  }
  const styleMode = tab === 'style'
  const lastPanel = useRef('')
  const penSizes = useRef({ mask: 56, ink: 8 })
  function mode(next: Pen['mode']) {
    if (pen.mode !== 'edit') penSizes.current[pen.mode] = pen.size
    setPen({
      ...pen,
      mode: next,
      erase: false,
      size: next === 'edit' ? pen.size : penSizes.current[next],
    })
    toggle(false)
    showLayers(false)
  }
  const [anchor, setAnchor] = useState('')
  const [online, setOnline] = useState(() => localStorage.getItem('online') === 'yes')
  const [markers, showMarkers] = useState(true)
  const [geometry, setGeometry] = useState(true)
  const [pen, setPen] = useState<Pen>({ mode: 'edit', size: 52, erase: false, color: '#191919' })
  const painting = pen.mode !== 'edit'
  const [group, groupSet] = useState<string[]>([])
  const [overview, overviewOpen] = useState(false)
  const [query, search] = useState('')
  const [tile, tileSize] = useState(168)
  const [layers, showLayers] = useState(false)
  const [error, report] = useState('')
  const [loading, setLoading] = useState(false)
  const [queueStatus, updateStatus] = useState(new Map<string, string>())
  const sequence = useRef(new Map<string, string[]>())
  const replacement = useRef<HTMLInputElement>(null)
  const input = useRef<HTMLInputElement>(null)
  function pick(id: string) {
    if (pen.mode === 'ink') mode('edit')
    setSelected(id)
    setGeometry(true)
    setAnchor('')
    setTab('')
    report('')
  }
  const views = useRef(new Map<string, { zoom: number; x: number; y: number }>())
  const pointer = useRef<Point>([0.5, 0.5])
  const clip = useRef<{ token: string; data: Clip } | null>(null)
  const [zoom, scale] = useState(1)
  const [preview, toggle] = useState(false)
  const board = useRef<HTMLDivElement>(null)
  const [hand, panMode] = useState(false)
  const pan = useRef<{ x: number; y: number; left: number; top: number } | null>(null)
  useEffect(() => {
    function reset() {
      panMode(false)
      pan.current = null
    }
    function up(e: KeyboardEvent) {
      if (e.code === 'Space') reset()
    }
    window.addEventListener('keyup', up)
    window.addEventListener('blur', reset)
    return () => {
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', reset)
    }
  }, [])
  const [size, setSize] = useState([800, 700])
  const pages = doc.snapshot.book.pages
  const idx = Math.max(
    0,
    pages.findIndex((p) => p.id === id),
  )
  const base = pages[idx]
  const current = base && withDraft(base, draft)
  const valid = current && [...current.panels, ...current.bubbles].some((t) => t.id === selected)
  const panel = current?.panels.find((f) => f.id === (valid ? selected : current.panels[0]?.id))
  const sheet = current?.whole ? current.full : undefined
  const imagePanel = sheet ?? panel
  const [guideView, overlay] = useState(false)
  const a = imagePanel ? art(imagePanel) : { selected: null, candidates: [] }
  const slotKey = JSON.stringify([base?.id, imagePanel?.id])
  const sourceTakes = a.selected ? [a.selected, ...a.candidates] : []
  const prior = sequence.current.get(slotKey) ?? []
  const takes = sourceTakes.map((take, i) => ({
    take,
    i,
    key: JSON.stringify([take.image, take.crop, take.generation?.seed]),
  }))
  // Keep thumbnails in place when the selected take moves to the front of the project record.
  const rank = new Map(prior.map((key, i) => [key, i]))
  takes.sort((a, b) => (rank.get(a.key) ?? -1) - (rank.get(b.key) ?? -1))
  const choice = takes.findIndex((t) => t.i === 0)
  React.useLayoutEffect(() => {
    if (imagePanel)
      sequence.current.set(
        slotKey,
        takes.map((t) => t.key),
      )
  })
  const [z, x, y] = a.selected?.framing ?? [1, 0.5, 0.5]
  function history(redo: boolean) {
    if (base) {
      project.undo(base.id, redo, pen.mode === 'mask')
    }
  }
  function selectTake(i: number) {
    if (!imagePanel) return
    if (selected !== imagePanel.id && !sheet) pick(imagePanel.id)
    if (i > 0)
      project.edit({ page: base.id, id: imagePanel.id, field: 'art', value: adopt(a, i - 1) })
  }
  function adjust(framing: Framing) {
    if (imagePanel && a.selected)
      project.edit({
        page: base.id,
        id: imagePanel.id,
        field: 'art',
        value: { ...a, selected: { ...a.selected, framing } },
      })
  }
  async function load(id: string, files: File[], replace = false) {
    if (loading || !files.length) return
    if (
      files.length === 1 &&
      (files[0].type === 'image/svg+xml' || files[0].name.endsWith('.svg'))
    ) {
      void sticker(files[0], base, pick)
      return
    }
    if (id !== sheet?.id) pick(id)
    setGeometry(true)
    setLoading(true)
    try {
      const added: Take[] = []
      for (const file of files) {
        const bitmap = await createImageBitmap(file)
        bitmap.close()
        const image = await invoke<string>('store_image', await file.arrayBuffer(), {
          headers: { 'x-session': String(doc.session) },
        })
        if (!added.some((t) => t.image === image)) added.push({ image })
      }
      const s = project.view()
      if (s.active?.session !== doc.session) return
      const page = s.active.snapshot.book.pages.find((p) => p.id === base.id)
      const dest = page && target(withDraft(page, s.draft), id)
      if (!dest || s.incoming || s.opening) throw Error('工程已变更，请重新导入')
      const old = art(dest)
      const fresh = added.filter(
        (t) => ![old.selected, ...old.candidates].some((c) => c?.image === t.image && !c.crop),
      )
      if (!fresh.length) throw Error('图片已在本格中')
      if (replace && old.selected) {
        project.edit({
          page: base.id,
          id,
          field: 'art',
          value: { selected: fresh[0], candidates: [old.selected, ...old.candidates] },
        })
        return
      }
      const selected = old.selected ?? fresh.shift()!
      project.edit({
        page: base.id,
        id,
        field: 'art',
        value: { selected, candidates: [...fresh, ...old.candidates] },
      })
    } catch (e) {
      report(String(e))
    } finally {
      setLoading(false)
    }
  }
  useEffect(() => {
    const el = document.querySelector<HTMLElement>('.strip .current')
    if (el && el.parentElement) {
      const parent = el.parentElement
      if (el.offsetLeft < parent.scrollLeft) parent.scrollLeft = el.offsetLeft - 3
      else if (el.offsetLeft + el.offsetWidth > parent.scrollLeft + parent.clientWidth)
        parent.scrollLeft = el.offsetLeft + el.offsetWidth - parent.clientWidth + 3
    }
  }, [choice, selected, id, takes.length])

  useEffect(() => {
    if (base) {
      localStorage.setItem('page:' + doc.dir, base.id)
      if (id !== base.id) choose(base.id)
    }
  }, [base, id])
  useEffect(() => {
    if (!board.current) return
    const observer = new ResizeObserver(([entry]) =>
      setSize([entry.contentRect.width, entry.contentRect.height]),
    )
    observer.observe(board.current)
    return () => observer.disconnect()
  }, [!!current])
  useEffect(() => {
    document.querySelector('.page.active')?.scrollIntoView({ block: 'nearest' })
  }, [idx, pages.length])
  function go(p: Page) {
    const stay = styleMode
      ? 'style'
      : tab === 'edit' || (!tab && current?.bubbles.some((b) => b.id === selected))
        ? 'edit'
        : ''
    groupSet([])
    setGeometry(true)
    choose(p.id)
    if (painting) {
      setSelected('')
    } else {
      pick('')
      setTab(stay)
    }
    const el = board.current
    if (el && base) views.current.set(base.id, { zoom, x: el.scrollLeft, y: el.scrollTop })
    const pos = views.current.get(p.id)
    scale(pos?.zoom ?? 1)
    requestAnimationFrame(() => board.current?.scrollTo(pos?.x ?? 0, pos?.y ?? 0))
  }
  function magnify(f: number) {
    scale((z) => Math.min(4, Math.max(0.5, z * f)))
  }
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (overview && e.key === 'Escape') {
        overviewOpen(false)
        return
      }
      if (
        e.defaultPrevented ||
        e.target instanceof HTMLTextAreaElement ||
        e.isComposing ||
        (e.target instanceof Element && e.target.closest('[role=separator]'))
      )
        return
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLSelectElement ||
        project.view().incoming ||
        document.querySelector('.veil')
      )
        return
      if (
        e.key === 'Delete' &&
        !painting &&
        !preview &&
        current &&
        !e.repeat &&
        !(e.target instanceof HTMLElement && e.target.isContentEditable)
      ) {
        const ids = new Set(group.length ? group : valid ? [selected] : [])
        const bubbles = current.bubbles.filter((b) => b.locked || !ids.has(b.id))
        const panels = current.panels.filter((f) => !ids.has(f.id))
        if (bubbles.length !== current.bubbles.length || panels.length !== current.panels.length) {
          e.preventDefault()
          project.layout({ ...current, bubbles, panels })
          groupSet([])
          pick('')
          if (bubbles.length !== current.bubbles.length) setTab('edit')
        }
        return
      }
      if (current && !e.altKey && !e.ctrlKey && e.key.startsWith('Arrow')) {
        const dir = e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 1
        const vertical = e.key === 'ArrowUp' || e.key === 'ArrowDown'
        const ids = new Set(group.length ? group : [selected])
        if (!painting && !preview && current.bubbles.some((t) => ids.has(t.id))) {
          e.preventDefault()
          const d = dir * (e.shiftKey ? 10 : 1)
          const move = ([x, y]: Point): Point => [
            Math.max(0, Math.min(1, x + (vertical ? 0 : d / current.width))),
            Math.max(0, Math.min(1, y + (vertical ? d / current.height : 0))),
          ]
          project.layout({
            ...current,
            bubbles: current.bubbles.map((t) =>
              ids.has(t.id) && !t.locked ? { ...t, center: move(t.center), tail: move(t.tail) } : t,
            ),
          })
          return
        }
        if (vertical || preview || (!valid && !painting)) {
          e.preventDefault()
          if (pages[idx + dir]) go(pages[idx + dir])
          return
        }
      }
      if (e.code === 'Space') {
        e.preventDefault()
        panMode(true)
      }
      if (e.key === 'Escape') {
        if (preview) toggle(false)
        else if (painting) mode('edit')
        else {
          pick('')
          groupSet([])
          showLayers(false)
          setGeometry(true)
        }
      }
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'z' && !preview) {
        e.preventDefault()
        history(true)
      }
      if (
        !painting &&
        !preview &&
        (tab === '' || tab === 'art') &&
        !!panel &&
        takes.length > 1 &&
        ['ArrowLeft', 'ArrowRight'].includes(e.key)
      ) {
        e.preventDefault()
        selectTake(
          takes[(choice + (e.key === 'ArrowLeft' ? -1 : 1) + takes.length) % takes.length].i,
        )
      }
    }
    function side(e: MouseEvent) {
      if ((e.button !== 3 && e.button !== 4) || document.querySelector('.veil')) return
      e.preventDefault()
      if (e.type === 'mousedown') {
        const q = pages[idx + (e.button === 3 ? -1 : 1)]
        if (q) go(q)
      }
    }
    function data(): Clip {
      const ids = new Set(group.length ? group : [selected])
      return {
        bubbles: current?.bubbles.filter((b) => ids.has(b.id)) ?? [],
        panels: current?.panels.filter((f) => ids.has(f.id)) ?? [],
      }
    }
    function copy(e: ClipboardEvent) {
      if (
        !current ||
        painting ||
        preview ||
        !e.clipboardData ||
        document.querySelector('.veil') ||
        (e.target as Element)?.closest?.('input,textarea,[contenteditable]')
      )
        return
      const obj = data()
      if (!obj.bubbles.length && !obj.panels.length) return
      if (e.type === 'cut' && obj.bubbles.some((b) => b.locked)) return
      const token = 'Manga Atelier · ' + crypto.randomUUID()
      clip.current = { token, data: obj }
      e.preventDefault()
      e.clipboardData.setData('text/plain', token)
      if (e.type === 'cut') {
        project.layout({
          ...current,
          bubbles: current.bubbles.filter((t) => !obj.bubbles.includes(t)),
          panels: current.panels.filter((t) => !obj.panels.includes(t)),
        })
        pick('')
        groupSet([])
      }
    }
    function paste(e: ClipboardEvent) {
      if (
        !current ||
        painting ||
        preview ||
        !e.clipboardData ||
        document.querySelector('.veil') ||
        (e.target as Element)?.closest?.('input,textarea,[contenteditable]')
      )
        return
      const file = Array.from(e.clipboardData.files).find((f) => f.type.startsWith('image/'))
      if (file) {
        e.preventDefault()
        void sticker(file, current, pick, pointer.current)
      } else if (clip.current && clip.current.token === e.clipboardData.getData('text/plain')) {
        e.preventDefault()
        groupSet([])
        pasteObject(current, clip.current.data, pointer.current, pick)
      }
    }
    function action(e: Event) {
      const cmd = (e as CustomEvent<Action>).detail
      if (cmd === 'save') {
        void project.save()
        return
      }
      if (!current || document.querySelector('.veil')) return
      const q = current
      if (cmd === 'next' || cmd === 'prev') {
        const target = pages[idx + (cmd === 'next' ? 1 : -1)]
        if (target) go(target)
        return
      }
      if (cmd === 'overview') {
        search('')
        overviewOpen(true)
        return
      }
      if (cmd === 'read') {
        toggle(!preview)
        return
      }
      if (cmd === 'viewer') {
        viewPage(q.id)
        return
      }
      if (cmd === 'fit') {
        scale(1)
        return
      }
      if (cmd === 'version') {
        document.querySelector<HTMLButtonElement>('button[title="版本与精简归档"]')?.click()
        return
      }
      if (cmd === 'export' || cmd === 'all') {
        window.dispatchEvent(new CustomEvent('publish', { detail: cmd === 'export' ? q.id : '' }))
        return
      }
      if (cmd === 'jobs' || cmd === 'channel') {
        window.dispatchEvent(
          new CustomEvent('generate-plan', {
            detail: { mode: cmd === 'jobs' ? 'jobs' : 'settings' },
          }),
        )
        return
      }
      if (cmd === 'edit' || cmd === 'mask' || cmd === 'pen') {
        mode(cmd === 'pen' ? 'ink' : cmd)
        return
      }
      if (preview) return
      if (cmd === 'pass' && pen.mode === 'mask') review('passed')
      if (cmd === 'undo' || cmd === 'redo') history(cmd === 'redo')
      if (painting) return
      if (cmd === 'layer') showLayers(!layers)
      if (cmd === 'bubble' || cmd === 'text') addBubble({ p: q, pick }, cmd === 'text')
      if (cmd === 'frame' || cmd === 'crop') {
        inspect('art')
        setGeometry(cmd === 'frame')
      }
      if (cmd === 'duplicate') {
        const obj = data()
        const rect = obj.panels[0]?.rect
        const c =
          obj.bubbles[0]?.center ??
          (rect ? [rect[0] + rect[2] / 2, rect[1] + rect[3] / 2] : pointer.current)
        pasteObject(q, obj, [Math.min(0.95, c[0] + 0.035), Math.min(0.95, c[1] + 0.035)], pick)
      }
      if (cmd === 'roll' && imagePanel)
        window.dispatchEvent(
          new CustomEvent('generate-plan', { detail: { page: q.id, id: imagePanel.id } }),
        )
      if (cmd === 'replace' && imagePanel) replacement.current?.click()
      if (cmd === 'copyImage') {
        const name = q.bubbles.find((t) => t.id === selected)?.sticker ?? a.selected?.image
        if (name) void copyOriginal(doc.session, name).catch((e) => alert(String(e)))
      }
      if (cmd === 'pasteFrame' && imagePanel)
        void pasteImage(
          q,
          pick,
          pointer.current,
          (file) => void load(imagePanel.id, [file], true),
        ).catch((e) => alert(String(e)))
    }
    window.addEventListener('action', action)
    window.addEventListener('mousedown', side)
    window.addEventListener('mouseup', side)
    window.addEventListener('copy', copy)
    window.addEventListener('cut', copy)
    window.addEventListener('paste', paste)
    window.addEventListener('keydown', key)
    const el = board.current
    function wheel(e: WheelEvent) {
      if (e.ctrlKey) {
        e.preventDefault()
        magnify(e.deltaY < 0 ? 1.12 : 1 / 1.12)
      }
    }
    el?.addEventListener('wheel', wheel, { passive: false })
    return () => {
      window.removeEventListener('action', action)
      window.removeEventListener('mousedown', side)
      window.removeEventListener('mouseup', side)
      window.removeEventListener('copy', copy)
      window.removeEventListener('cut', copy)
      window.removeEventListener('paste', paste)
      window.removeEventListener('keydown', key)
      el?.removeEventListener('wheel', wheel)
    }
  })
  if (!current)
    return (
      <div className="welcome">
        <h2>工程已打开，等待交稿</h2>
        <span>{doc.dir}</span>
        <PageBar pages={pages} i={idx} go={go} />
      </div>
    )
  const p = current
  const isArt = (t: Page['bubbles'][number]) => !!t.sticker || t.style?.shape === 'text'
  const object =
    (valid ? selected : '') || p.panels[0]?.id || (!tab ? p.bubbles[0]?.id : undefined) || ''
  const bubble = p.bubbles.find((b) => b.id === object)
  const creative = (!tab && !!bubble && isArt(bubble)) || pen.mode === 'ink'
  const lettering = !tab && !!bubble && !isArt(bubble)
  const editing = lettering || creative || tab === 'edit'
  const drawing = !painting && !editing && !styleMode
  if (panel) lastPanel.current = panel.id
  function inspect(next: string) {
    if (
      (next === 'art' && drawing) ||
      (next === 'edit' && editing && !painting) ||
      (next === 'style' && styleMode && !painting)
    )
      return
    mode('edit')
    if (next === 'art' && !panel)
      pick(p.panels.find((t) => t.id === lastPanel.current)?.id ?? p.panels[0]?.id ?? '')
    if (next === 'edit') {
      if (bubble) pick(bubble.id)
      else {
        pick('')
        setTab('edit')
      }
      return
    }
    setTab(next)
  }
  const edited = pages.map((t) => withDraft(t, draft))
  const passed = edited.filter((t) => reviewed(t) === 'passed').length
  const redo = edited.filter((t) => reviewed(t) === 'rework').length
  function review(state?: 'passed' | 'rework') {
    const next = { ...p, review: state ? { state, stamp: reviewStamp(p) } : undefined }
    project.edit({ page: p.id, id: p.id, field: 'page', value: next }, true)
    if (
      state === 'passed' &&
      project.view().active &&
      !project.view().incoming &&
      !project.view().opening
    ) {
      const target = nextPage(edited, idx)
      if (target) go(target)
    }
  }
  function jumpReview(status?: 'rework') {
    const q = nextPage(edited, idx, status)
    if (q) go(q)
  }
  const width = Math.max(100, Math.min(size[0] - 52, ((size[1] - 45) * p.width) / p.height)) * zoom
  const number = (n: number) => String(n + 1).padStart(2, '0')
  const order = stack(p)
  function layerRow(id: string) {
    return {
      style: { order: order.length - order.indexOf(id) },
      draggable: true,
      onDragStart: (e: React.DragEvent) => {
        layerDrag.current = id
        e.dataTransfer.setData('application/x-layer', id)
      },
      onDragEnd: () => {
        layerDrag.current = ''
      },
      onDragOver: (e: React.DragEvent) => {
        if (layerDrag.current) e.preventDefault()
      },
      onDrop: (e: React.DragEvent) => {
        e.preventDefault()
        e.stopPropagation()
        if (layerDrag.current && id !== layerDrag.current)
          project.layout(place(p, layerDrag.current, order.indexOf(id)))
        layerDrag.current = ''
      },
    }
  }
  const field = (key: 'text' | 'prompt' | 'negative', label: string, value: string) => (
    <label>
      {label}
      <textarea
        key={p.id + '-' + object + '-' + key}
        spellCheck={false}
        value={value}
        rows={3}
        onCompositionStart={() => project.composition(true)}
        onCompositionEnd={() => project.composition(false)}
        onBlur={() => project.composition(false)}
        onChange={(e) =>
          project.edit({ page: p.id, id: object, field: key, value: e.target.value })
        }
      />
    </label>
  )
  return (
    <main
      style={
        {
          '--left': panes.left + 'px',
          '--right': panes.right + 'px',
          '--picks': panes.picks + 'px',
          '--thumb': panes.thumb + 'px',
        } as React.CSSProperties
      }
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault()
        if (e.target instanceof Element && e.target.closest('.frame')) return
        const file = e.dataTransfer.files[0]
        if (
          file &&
          !painting &&
          !preview &&
          e.target instanceof Element &&
          e.target.closest('.board')
        )
          void sticker(file, p, pick)
      }}
      className={preview ? 'preview' : painting ? 'painting' : ''}
    >
      <input
        hidden
        type="file"
        ref={replacement}
        accept="image/png,image/jpeg,image/webp"
        onChange={(e) => {
          const file = e.target.files?.[0]
          if (file && imagePanel) void load(imagePanel.id, [file], true)
          e.target.value = ''
        }}
      />
      <ContextMenu p={p} pages={edited} pick={pick} go={go} view={viewPage} />
      <nav>
        <h3>
          <PanelsTopLeft />
          页面 <div className="grow" />
          <input
            aria-label="跳至页码"
            className="jump"
            type="number"
            min={1}
            max={pages.length}
            key={p.id}
            defaultValue={idx + 1}
            onFocus={(e) => e.target.select()}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur()
            }}
            onBlur={(e) => {
              const n = +e.target.value - 1
              if (pages[n] && n !== idx) go(pages[n])
              else e.target.value = String(idx + 1)
            }}
          />
          <em>/ {pages.length}</em>
        </h3>
        {split('thumb', '页面缩略图大小')}
        <div className="scroll">
          {pages.map((q, i) => (
            <button
              draggable
              onDragStart={(e) => {
                moving.current = q.id
                e.dataTransfer.effectAllowed = 'move'
                e.dataTransfer.setData('application/x-manga-page', q.id)
              }}
              onDragEnd={() => {
                moving.current = ''
                setDrop('')
              }}
              onDragOver={(e) => {
                if (!moving.current) return
                e.preventDefault()
                const box = e.currentTarget.getBoundingClientRect()
                setDrop(q.id + (e.clientY > box.top + box.height / 2 ? '-after' : '-before'))
                const rail = e.currentTarget.parentElement!,
                  r = rail.getBoundingClientRect()
                if (e.clientY < r.top + 30) rail.scrollBy(0, -14)
                if (e.clientY > r.bottom - 30) rail.scrollBy(0, 14)
              }}
              onDrop={(e) => {
                if (!moving.current) return
                e.preventDefault()
                e.stopPropagation()
                const r = e.currentTarget.getBoundingClientRect()
                const result = reorder(
                  edited,
                  moving.current,
                  q.id,
                  e.clientY > r.top + r.height / 2,
                )
                moving.current = ''
                setDrop('')
                if (result) void project.arrange(result.op, result.next)
              }}
              data-place={
                dropAt === q.id + '-after'
                  ? 'after'
                  : dropAt === q.id + '-before'
                    ? 'before'
                    : undefined
              }
              data-page={q.id}
              title={q.title}
              key={q.id}
              className={'page ' + (p.id === q.id ? 'active' : '')}
              onClick={() => {
                if (q.id !== p.id) go(q)
              }}
            >
              <Thumbnail page={edited[i]} session={doc.session} />
              {reviewed(edited[i]) === 'passed' ? (
                <CheckCircle2 className="passMark" aria-label="已通过" />
              ) : reviewed(edited[i]) === 'rework' ? (
                <Flag className="flagMark" aria-label="返修" />
              ) : null}
              <span>
                <small>P{number(i)}</small>
                <b>{q.title || q.id}</b>
                <small data-phase={queueStatus.get(q.id)}>
                  {queueStatus.get(q.id) ?? (q.whole ? 'AI 整页' : q.panels.length + ' 格')}
                  {edited[i].mask?.length ? ' · 已涂' : ''}
                </small>
              </span>
            </button>
          ))}
        </div>
        <div className="booktools">
          <Extras pages={pages.map((t) => withDraft(t, draft))} go={go} session={doc.session} />
          <button onClick={() => viewPage(p.id)}>
            <Images />
            看图
          </button>
        </div>
        {media && (
          <div className="veil">
            <article className="mediaPopup">
              <Materials
                pages={pages.map((t) => withDraft(t, draft))}
                session={doc.session}
                pageId={viewerPage}
                close={closeMedia}
                jump={(id) => {
                  const target = edited.find((t) => t.id === id)
                  if (target) {
                    closeMedia()
                    mode('edit')
                    go(target)
                  }
                }}
                useFile={async (file, kind) => {
                  if (kind === '贴图') {
                    mode('edit')
                    await sticker(file, p, pick)
                  } else if (imagePanel) {
                    mode('edit')
                    inspect('art')
                    if (kind === '底图') await load(imagePanel.id, [file])
                    else {
                      const name = await invoke<string>('store_image', await file.arrayBuffer(), {
                        headers: { 'x-session': String(doc.session) },
                      })
                      const state = project.view(),
                        base = state.active?.snapshot.book.pages.find((q) => q.id === p.id)
                      if (!base || state.active?.session !== doc.session) throw Error('工程已切换')
                      const updated = withDraft(base, state.draft)
                      const bind = (t: typeof imagePanel) =>
                        t.id === imagePanel.id
                          ? { ...t, reference: name, no_reference: undefined }
                          : t
                      project.layout({
                        ...updated,
                        panels: updated.panels.map(bind),
                        full: updated.full && bind(updated.full),
                      })
                    }
                  }
                  closeMedia()
                }}
                hasPanel={!!imagePanel}
              />
            </article>
          </div>
        )}
        {createPortal(
          <>
            <div className="segments">
              <button className={pen.mode !== 'mask' ? 'active' : ''} onClick={() => mode('edit')}>
                <PenTool />
                漫画编辑
              </button>
              <button className={pen.mode === 'mask' ? 'active' : ''} onClick={() => mode('mask')}>
                <Grid2X2 />
                打码
              </button>
            </div>
            <Publish
              pages={pages.map((t) => withDraft(t, draft))}
              index={idx}
              session={doc.session}
              dir={doc.dir}
            />
          </>,
          stage,
        )}
        <PageBar pages={pages.map((t) => withDraft(t, draft))} i={idx} go={go} />
      </nav>
      {!preview && split('left', '页栏宽度')}
      <section>
        <div id="run-slot" />
        <div className="toolbar">
          <button title="上一页" disabled={!idx} onClick={() => go(pages[idx - 1])}>
            <ChevronLeft />
          </button>
          <b>
            P{number(idx)}　{p.title}
          </b>
          <button
            title="下一页"
            disabled={idx === pages.length - 1}
            onClick={() => go(pages[idx + 1])}
          >
            <ChevronRight />
          </button>
          <div className="grow" />
          {!preview && (
            <>
              <button
                title="撤销 Ctrl+Z"
                disabled={!project.available(p.id, pen.mode === 'mask').undo}
                onClick={() => history(false)}
              >
                <Undo2 />
              </button>
              <button
                title="重做 Ctrl+Y"
                disabled={!project.available(p.id, pen.mode === 'mask').redo}
                onClick={() => history(true)}
              >
                <Redo2 />
              </button>
              <button className={layers ? 'active' : ''} onClick={() => showLayers(!layers)}>
                <Layers />
                图层
              </button>
            </>
          )}
          <button title="缩小" onClick={() => magnify(1 / 1.15)}>
            <Minus />
          </button>
          <button onClick={() => scale(1)}>{Math.round((width / p.width) * 100)}%</button>
          <button title="放大" onClick={() => magnify(1.15)}>
            <Plus />
          </button>
          <button title="适屏" onClick={() => scale(1)}>
            <Maximize />
          </button>
          <button
            title="全书总览"
            onClick={() => {
              search('')
              overviewOpen(true)
            }}
          >
            <Grid2X2 />
            总览
          </button>
          <button className={preview ? 'active' : ''} onClick={() => toggle(!preview)}>
            <Eye />
            {preview ? '退出阅读' : '阅读'}
          </button>
        </div>
        {overview &&
          createPortal(
            <div
              className="veil"
              onPointerDown={(e) => {
                if (e.target === e.currentTarget) overviewOpen(false)
              }}
            >
              <article className="allPages">
                <FloatBar name="overview">
                  <b>总览 · {pages.length} 页</b>
                  <div className="grow" />
                  <Search />
                  <input
                    autoFocus
                    placeholder="页码、标题或台词"
                    value={query}
                    onChange={(e) => search(e.target.value)}
                  />
                  <input
                    type="range"
                    aria-label="缩略图大小"
                    min={108}
                    max={300}
                    value={tile}
                    onChange={(e) => tileSize(+e.target.value)}
                  />
                  <button onClick={() => overviewOpen(false)}>
                    <X />
                  </button>
                </FloatBar>
                <div
                  className="scroll pageGrid"
                  style={{ '--thumb': tile + 'px' } as React.CSSProperties}
                >
                  {edited.map(
                    (q, i) =>
                      [number(i), q.title, ...q.bubbles.map((b) => b.text)]
                        .join(' ')
                        .toLowerCase()
                        .includes(query.trim().toLowerCase()) && (
                        <button
                          key={q.id}
                          draggable
                          onDragStart={(e) => {
                            moving.current = q.id
                            e.dataTransfer.setData('application/x-manga-page', q.id)
                          }}
                          onDragEnd={() => {
                            moving.current = ''
                          }}
                          onDragOver={(e) => {
                            if (moving.current) e.preventDefault()
                          }}
                          onDrop={(e) => {
                            e.preventDefault()
                            e.stopPropagation()
                            const r = e.currentTarget.getBoundingClientRect()
                            const result = reorder(
                              edited,
                              moving.current,
                              q.id,
                              e.clientX > r.left + r.width / 2,
                            )
                            if (result) void project.arrange(result.op, result.next)
                            moving.current = ''
                          }}
                          className={idx === i ? 'active' : ''}
                          onClick={() => {
                            go(q)
                            overviewOpen(false)
                          }}
                        >
                          <Thumbnail page={q} session={doc.session} />
                          <span>
                            {number(i)}　{q.title}
                          </span>
                        </button>
                      ),
                  )}
                </div>
              </article>
            </div>,
            document.body,
          )}
        {layers && !preview && (
          <div className="objects layerList">
            <FloatBar name="layers">
              <b>图层</b>
              <div className="grow" />
              {group.length > 0 && (
                <button onClick={() => groupSet([])}>取消多选 ({group.length})</button>
              )}
              <button title="收起图层" onClick={() => showLayers(false)}>
                <X />
              </button>
            </FloatBar>
            {p.bubbles
              .map((q, i) => {
                const update = (patch: Partial<typeof q>) =>
                  project.layout({
                    ...p,
                    bubbles: p.bubbles.map((t) => (t.id === q.id ? { ...q, ...patch } : t)),
                  })
                return (
                  <div
                    {...layerRow(q.id)}
                    data-object={q.id}
                    key={q.id}
                    className={'layerRow ' + (object === q.id ? 'chosen' : '')}
                  >
                    <input
                      type="checkbox"
                      title="多选"
                      checked={group.includes(q.id)}
                      onChange={(e) =>
                        groupSet(
                          e.target.checked ? [...group, q.id] : group.filter((t) => t !== q.id),
                        )
                      }
                    />
                    <button className="layerName" onClick={() => pick(q.id)}>
                      {q.sticker ? (
                        <span>
                          <Illustration mini name={q.sticker} session={doc.session} />
                        </span>
                      ) : q.style?.shape === 'text' ? (
                        <Type />
                      ) : (
                        <MessageCircle />
                      )}
                      <span>{q.text || q.sticker || '气泡 ' + number(i)}</span>
                    </button>
                    <button
                      title={q.locked ? '解锁' : '锁定'}
                      onClick={() => update({ locked: !q.locked })}
                    >
                      {q.locked ? <Lock /> : <Unlock />}
                    </button>
                    <button
                      title={q.hidden ? '显示' : '隐藏'}
                      onClick={() => update({ hidden: !q.hidden })}
                    >
                      {q.hidden ? <EyeOff /> : <Eye />}
                    </button>
                  </div>
                )
              })
              .reverse()}
            {p.panels
              .map((q, i) => (
                <div
                  key={q.id}
                  className={'layerRow ' + (object === q.id ? 'chosen' : '')}
                  {...layerRow(q.id)}
                  data-object={q.id}
                >
                  <button className="layerName" onClick={() => pick(q.id)}>
                    <span>
                      {q.image ? (
                        <Illustration mini name={q.image} session={doc.session} />
                      ) : (
                        <Frame />
                      )}
                    </span>
                    画格 {number(i)}
                    <small>{q.prompt}</small>
                  </button>
                </div>
              ))
              .reverse()}
          </div>
        )}
        <div
          className={hand ? 'board hand' : 'board'}
          ref={board}
          onDoubleClick={(e) => {
            const f = (e.target as Element).closest<HTMLElement>('.frame')?.dataset.object
            if (f && !preview && !painting) {
              pick(f)
              setGeometry(false)
            }
          }}
          onPointerLeave={() => (pointer.current = [0.5, 0.5])}
          onPointerDownCapture={(e) => {
            if (!hand && e.button !== 1) return
            e.preventDefault()
            e.stopPropagation()
            const el = e.currentTarget
            pan.current = { x: e.clientX, y: e.clientY, left: el.scrollLeft, top: el.scrollTop }
            el.setPointerCapture(e.pointerId)
          }}
          onPointerMove={(e) => {
            const rect = e.currentTarget.querySelector('.paper')?.getBoundingClientRect()
            if (rect)
              pointer.current = [
                Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width)),
                Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height)),
              ]
            const a = pan.current
            if (a) e.currentTarget.scrollTo(a.left + a.x - e.clientX, a.top + a.y - e.clientY)
          }}
          onLostPointerCapture={() => (pan.current = null)}
          onPointerUp={() => (pan.current = null)}
        >
          <div className="space">
            <div style={{ width }}>
              {painting && !preview ? (
                <Surface key={p.id + pen.mode} pen={pen} set={setPen} p={p} session={doc.session} />
              ) : (
                <Paper
                  page={p}
                  group={group}
                  anchor={anchor}
                  selectAnchor={!preview && markers && drawing ? setAnchor : undefined}
                  guideView={guideView && !preview}
                  geometry={geometry && !painting && !preview}
                  drop={preview ? undefined : load}
                  adjust={preview || geometry || !drawing ? undefined : adjust}
                  session={doc.session}
                  selected={preview || styleMode || (!drawing && !bubble) ? undefined : object}
                  select={
                    preview
                      ? undefined
                      : (id) => {
                          if (id !== object || !drawing || bubble || !valid) pick(id)
                        }
                  }
                />
              )}
            </div>
          </div>
        </div>
        {lettering && bubble && !bubble.sticker && !bubble.hidden && !preview && !painting && (
          <BubbleTools p={p} b={bubble} pick={pick} />
        )}
        {!preview &&
          (!painting ? (
            <Toolbox p={p} pick={pick} />
          ) : (
            <div className="paintStatus">
              {pen.mode === 'mask' ? '打码' : '手绘'}　·　{pen.erase ? '橡皮' : '画笔'} {pen.size}{' '}
              px
            </div>
          ))}
        <div className="info">
          <MousePointer2 />
          {p.width} × {p.height} px
          <div className="grow" />
          {idx + 1} / {pages.length}
        </div>
      </section>
      {!preview && split('right', '属性栏宽度')}
      <aside className={drawing ? 'drawing' : ''}>
        {pen.mode !== 'mask' && (
          <div className="segments tabs">
            {['画风设定', '分镜生图', '编辑'].map((name, i) => (
              <button
                key={i}
                className={[styleMode && !painting, drawing, editing][i] ? 'active' : ''}
                onClick={() => inspect(['style', 'art', 'edit'][i])}
              >
                {[<Palette />, <Grid3X3 />, <PenTool />][i]}
                {name}
              </button>
            ))}
          </div>
        )}
        {editing && pen.mode !== 'mask' && (
          <div className="addSpeech editTools">
            <button
              title="选择"
              className={!painting && !bubble ? 'active' : ''}
              onClick={() => {
                mode('edit')
                pick('')
                setTab('edit')
              }}
            >
              <MousePointer />
              选择
            </button>
            <button
              title="添加气泡 B"
              className={!painting && lettering ? 'active' : ''}
              onClick={() => {
                mode('edit')
                addBubble({ p, pick })
              }}
            >
              <MessageCircle />
              气泡
            </button>
            <button
              title="添加文字 T"
              className={
                !painting && bubble?.style?.shape === 'text' && !bubble.sticker ? 'active' : ''
              }
              onClick={() => {
                mode('edit')
                addBubble({ p, pick }, true)
              }}
            >
              <Type />
              文字
            </button>
            <button
              className={painting ? 'active' : ''}
              onClick={() => {
                setTab('edit')
                mode('ink')
              }}
            >
              <Brush />
              画笔
            </button>
            <label className="sticker">
              <ImagePlus />
              贴图
              <input
                type="file"
                hidden
                accept="image/png,image/jpeg,image/webp,image/svg+xml"
                onChange={(e) => {
                  const file = e.target.files?.[0]
                  if (file) {
                    mode('edit')
                    void sticker(file, p, pick)
                  }
                  e.target.value = ''
                }}
              />
            </label>
            <button title="从素材选取" onClick={() => setMedia(true)}>
              <Images />
            </button>
          </div>
        )}
        {painting && (
          <div className="penHelp">
            <h3>{pen.mode === 'mask' ? '手涂打码' : '手绘图层'}</h3>
            <PenBar pen={pen} set={(v) => (v.mode === 'edit' ? mode('edit') : setPen(v))} p={p} />
            {pen.mode === 'mask' && (
              <>
                <p>
                  本页 {p.grid ?? 14} px · {p.mask?.length ?? 0} 笔
                </p>
                <button
                  onClick={() => {
                    for (const q of pages) {
                      const t = withDraft(q, draft)
                      project.edit({
                        page: q.id,
                        id: q.id,
                        field: 'mask',
                        value: { mask: t.mask ?? [], grid: p.grid ?? 14 },
                      })
                    }
                  }}
                >
                  <CopyCheck />
                  整话采用当前格宽
                </button>
              </>
            )}
            <button
              onClick={() =>
                pen.mode === 'mask'
                  ? project.edit({
                      field: 'mask',
                      id: p.id,
                      page: p.id,
                      value: { mask: [], grid: p.grid ?? 14 },
                    })
                  : project.layout({ ...p, ink: [] })
              }
            >
              <Trash2 />
              清空本页{pen.mode === 'mask' ? '打码' : '手绘'}
            </button>
            {pen.mode === 'mask' && (
              <div className="review">
                <h3>
                  检查进度 <div className="grow" />
                  {passed} / {pages.length}
                </h3>
                <progress value={passed} max={pages.length} />
                <div className="line">
                  <button onClick={() => jumpReview()}>
                    <CircleDashed />
                    未检查 {pages.length - passed - redo}
                  </button>
                  <button onClick={() => jumpReview('rework')}>
                    <Flag />
                    返修 {redo}
                  </button>
                </div>
                <div className="line">
                  <button
                    title="通过 Ctrl+Enter"
                    className="save grow"
                    onClick={() => review('passed')}
                  >
                    <CheckCircle2 />
                    {reviewed(p) === 'passed' ? '已通过' : '通过'}
                    <ArrowRight />
                  </button>
                  <button
                    className={reviewed(p) === 'rework' ? 'warn' : ''}
                    onClick={() => review(reviewed(p) === 'rework' ? undefined : 'rework')}
                  >
                    <Flag />
                    {reviewed(p) === 'rework' ? '取消返修' : '标记返修'}
                  </button>
                  {reviewed(p) === 'passed' && (
                    <button title="重置为未检查" onClick={() => review()}>
                      <RotateCcw />
                    </button>
                  )}
                </div>
              </div>
            )}
          </div>
        )}
        {drawing && !!p.panels.length && (
          <div className="inspector">
            <button
              style={{ order: 3, marginLeft: 'auto' }}
              title="开启后，将本地未收录的英文词句发给 Google 翻译"
              className={online ? 'active' : ''}
              onClick={() => {
                localStorage.setItem('online', online ? 'no' : 'yes')
                setOnline(!online)
              }}
            >
              <Languages />
              {online ? '在线补译' : '仅本地'}
            </button>

            <div className="segments">
              <button
                className={!sheet ? 'active' : ''}
                onClick={() => {
                  if (!sheet) return
                  project.layout({ ...p, whole: undefined })
                  overlay(false)
                }}
              >
                逐格
              </button>
              <button
                className={sheet ? 'active' : ''}
                onClick={() => {
                  if (sheet) return
                  project.layout({
                    ...p,
                    whole: true,
                    full: p.full ?? {
                      id: crypto.randomUUID(),
                      prompt: '',
                      negative: '',
                      rect: [0, 0, 1, 1],
                      border: 0,
                    },
                  })
                  setGeometry(false)
                }}
              >
                AI 整页
              </button>
            </div>
            {sheet && (
              <>
                <select
                  aria-label="构图引导"
                  value={p.guide ?? 0}
                  onChange={(e) => {
                    project.layout({ ...p, guide: +e.target.value || undefined })
                    overlay(!!+e.target.value)
                  }}
                >
                  <option value={0}>自由构图</option>
                  <option value={0.88}>弱引导</option>
                  <option value={0.68}>强引导</option>
                </select>
                <button className={guideView ? 'active' : ''} onClick={() => overlay(!guideView)}>
                  叠框
                </button>
              </>
            )}
          </div>
        )}
        {editing && (!bubble || lettering) && !painting && (
          <div className="speechHead">
            <ShapePicker
              value={bubble?.style?.shape ?? (bubble ? 'oval' : undefined)}
              choose={(shape) => {
                if (!bubble) addBubble({ p, pick }, false, shape)
                else
                  project.layout({
                    ...p,
                    bubbles: p.bubbles.map((t) =>
                      t === bubble ? { ...t, style: { ...style(bubble, p), shape } } : t,
                    ),
                  })
              }}
            />
          </div>
        )}
        <div className="properties" key={styleMode ? 'style' : editing ? 'edit' : 'object'}>
          {styleMode ? (
            <Artist key={p.id} p={p} pages={pages} online={online} />
          ) : (
            <>
              {drawing && <Scene p={p} online={online} />}
              {drawing && panel && (
                <>
                  <div className="frameMode">
                    <button
                      title="移动图片"
                      className={!geometry ? 'active' : ''}
                      onClick={() => setGeometry(false)}
                    >
                      <Move />
                    </button>
                    <button
                      title="调整画框"
                      className={geometry ? 'active' : ''}
                      onClick={() => {
                        setGeometry(true)
                      }}
                    >
                      <SquareDashed />
                    </button>
                    <button
                      title={markers ? '隐藏锚点' : '显示锚点'}
                      className={markers ? 'active' : ''}
                      onClick={() => showMarkers(!markers)}
                    >
                      <LocateFixed />
                    </button>
                  </div>
                  <h3 className="panelSwitch">
                    <Frame />
                    画格 <div className="grow" />
                    {p.panels.map((f, i) => (
                      <button
                        key={f.id}
                        className={f.id === object ? 'active' : ''}
                        onClick={() => {
                          if (object !== f.id) pick(f.id)
                        }}
                      >
                        {i + 1}
                      </button>
                    ))}
                  </h3>
                  {sheet && (
                    <>
                      <details>
                        <summary>整页总述</summary>
                        <Words
                          label="整页总述"
                          online={online}
                          value={sheet.prompt}
                          change={(value) =>
                            project.edit({ page: p.id, id: sheet.id, field: 'prompt', value })
                          }
                        />
                      </details>
                    </>
                  )}
                  <PromptPanel
                    key={JSON.stringify([p.id, panel.id])}
                    p={p}
                    f={panel}
                    anchor={anchor}
                    select={setAnchor}
                    online={online}
                  />
                  <details className="advanced">
                    <summary>
                      画格与图层　{Math.round(panel.rect[2] * p.width)} ×{' '}
                      {Math.round(panel.rect[3] * p.height)} px
                    </summary>
                    <Options p={p} pick={pick} f={panel} />
                  </details>
                </>
              )}
              {editing && !painting && (
                <div className="speechList">
                  {p.bubbles.map((t, i) => (
                    <button
                      key={t.id}
                      data-object={t.id}
                      className={bubble === t ? 'active' : ''}
                      onClick={() => pick(t.id)}
                    >
                      {t.sticker ? (
                        <ImagePlus />
                      ) : t.style?.shape === 'text' ? (
                        <Type />
                      ) : (
                        <MessageCircle />
                      )}
                      <small>{number(i)}</small>
                      <span>{t.text || '空白气泡'}</span>
                    </button>
                  ))}
                </div>
              )}
              {editing && bubble && !painting && (
                <>
                  {field(
                    'text',
                    bubble.sticker ? '贴图名称' : isArt(bubble) ? '文字' : '台词',
                    bubble.text,
                  )}
                  <Options key={bubble.id} p={p} pick={pick} b={bubble} />
                </>
              )}
            </>
          )}
        </div>
        {panel && drawing && split('picks', '候选区高度')}
        {panel && drawing && (
          <div className="choices">
            {' '}
            <div className="row">
              <button title="从素材选取底图" onClick={() => setMedia(true)}>
                <Images />
              </button>
              <b>
                {sheet ? '整页' : '本格'}候选 · {takes.length}
              </b>
              <div className="grow" />
              <input
                ref={input}
                type="file"
                multiple
                hidden
                accept="image/png,image/jpeg,image/webp"
                onChange={(e) => {
                  void load(imagePanel!.id, Array.from(e.target.files ?? []))
                  e.target.value = ''
                }}
              />
              <button disabled={loading} onClick={() => input.current?.click()}>
                <Upload />
                {loading ? '导入中' : '导入图片'}
              </button>
            </div>
            {error && <p className="error">{error}</p>}
            <div className="strip">
              {takes.map(({ take: t, i, key }) => (
                <button
                  key={key}
                  aria-pressed={i === 0}
                  className={i === 0 ? 'current' : ''}
                  title={t.image}
                  onContextMenu={(e) => {
                    e.preventDefault()
                    void copyOriginal(doc.session, t.image).catch((e) => alert(String(e)))
                  }}
                  onClick={() => selectTake(i)}
                >
                  <Illustration
                    mini
                    key={t.image}
                    session={doc.session}
                    name={t.image}
                    crop={t.crop}
                  />
                </button>
              ))}
              {!takes.length && <small>拖入画格或导入图片</small>}
            </div>
            {imagePanel!.image && (
              <>
                <div className="row">
                  <Slider
                    label="格内缩放"
                    value={Math.round(z * 100)}
                    min={100}
                    max={500}
                    editing
                    change={(n) => adjust([n / 100, x, y])}
                    unit="%"
                  />{' '}
                  <button title="重置构图" onClick={() => adjust([1, 0.5, 0.5])}>
                    <RotateCcw />
                  </button>
                </div>
              </>
            )}
          </div>
        )}
        <Generator
          session={doc.session}
          p={p}
          pages={pages.map((q) => withDraft(q, draft))}
          f={drawing ? imagePanel : undefined}
          showMedia={() => setMedia(true)}
          take={a.selected ?? undefined}
          status={updateStatus}
          locate={(page, id) => {
            go(page)
            pick(id)
            setGeometry(true)
          }}
        />
      </aside>
    </main>
  )
}

function App() {
  const { active, draft, busy, opening, notice, failure, onlineError, incoming } =
    useSyncExternalStore(project.subscribe, project.view)
  const [working, setWorking] = useState(false)
  useEffect(() => {
    function sync() {
      setWorking(generating())
    }
    window.addEventListener('queue-update', sync)
    return () => window.removeEventListener('queue-update', sync)
  }, [])
  const [stage, setStage] = useState<HTMLDivElement | null>(null)
  const [creating, create] = useState(false)
  const [closing, setClosing] = useState(false)
  useEffect(() => {
    const timer = project.start()
    const win = getCurrentWindow()
    const listen = win.onCloseRequested(async (e) => {
      const s = project.view()
      if (generating()) {
        e.preventDefault()
        alert('生成中，请在队列中停止后续任务，等当前图片收完再退出。')
        return
      }
      if (s.draft.length || s.busy || s.incoming) {
        e.preventDefault()
        if (await project.save()) await win.destroy()
        else setClosing(true)
      }
    })
    return () => {
      clearInterval(timer)
      listen.then((stop) => stop())
    }
  }, [])
  useEffect(() => {
    if (active) void rememberBook(active)
  }, [active])
  useEffect(() => () => clearImages(), [active?.session])
  return (
    <>
      <Preferences active={!!active} />
      {active && (
        <header>
          <div id="quota-slot" />
          <button
            className="brand"
            title={working ? '在新窗口打开书架，当前工程继续生成' : '返回书架'}
            onClick={() =>
              working
                ? void invoke('another_window').catch((e) => alert(String(e)))
                : project.leave()
            }
            disabled={opening || !!incoming}
          >
            {working ? '新窗口书架' : '书架'}
          </button>
          {active && (
            <>
              <b title={active.dir}>{active.snapshot.book.title}</b>
              <small title="工程修订号">r{active.snapshot.revision}</small>
              <Versions doc={active} />
            </>
          )}
          <div className="grow" />
          <div ref={setStage} id="stages" /> <div className="grow" />
          <button title="设置" onClick={() => fire('settings')}>
            <Settings />
          </button>
          <small>{notice}</small>
          {active && (
            <button
              className="quietSave"
              title={busy ? '正在保存' : draft.length ? '保存修改 · Ctrl+S' : '已保存'}
              disabled={!draft.length || opening || busy || !!incoming}
              onClick={() => project.save()}
            >
              {draft.length ? <Save /> : <Check />}
              保存
            </button>
          )}
        </header>
      )}
      {(failure || onlineError) && <div className="error">{failure || onlineError}</div>}
      {active ? (
        stage && <Editor doc={active} stage={stage} key={active.session} />
      ) : (
        <Home create={() => create(true)} opening={opening} />
      )}
      {incoming && active && (
        <div className="veil">
          <article>
            <h3>同一处内容有外部修改</h3>
            {conflicts(active.snapshot, incoming, draft).map((e, i) => (
              <p key={i}>
                {e.page} / {e.id} · {e.field}
                <br />
                工程：{JSON.stringify(read(incoming, e))}
                <br />
                草稿：{JSON.stringify(e.value)}
              </p>
            ))}
            <p>只处理以上冲突，其他修改保留。</p>
            <button onClick={() => project.resolve(false)}>使用工程版本</button>
            <button className="save" onClick={() => project.resolve(true)}>
              保留我的修改
            </button>
          </article>
        </div>
      )}
      {creating && (
        <div className="veil">
          <article>
            <form
              onSubmit={(e) => {
                e.preventDefault()
                const title = String(new FormData(e.currentTarget).get('name')).trim()
                if (title) {
                  create(false)
                  void project.open(false, title)
                }
              }}
            >
              <h3>新建漫画工程</h3>
              <label>
                作品名
                <input autoFocus name="name" required />
              </label>

              <button type="button" onClick={() => create(false)}>
                取消
              </button>
              <button className="save">选择目录</button>
            </form>
          </article>
        </div>
      )}
      {closing && (
        <div className="veil">
          <article>
            <h3>保存未完成</h3>
            <button onClick={() => setClosing(false)}>返回编辑器</button>
            <button disabled={busy} onClick={() => getCurrentWindow().destroy()}>
              放弃未保存修改并退出
            </button>
          </article>
        </div>
      )}
    </>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
