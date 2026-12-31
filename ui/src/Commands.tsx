import { useNavigation, SystemSide, SystemHeading, SystemLinks, sections } from './SystemSide'
import { invoke } from '@tauri-apps/api/core'
import {
  BookOpen,
  Image,
  Play,
  ListChecks,
  Pencil,
  Type,
  RotateCw,
  ArrowLeft,
  ArrowRight,
  Grid2X2,
  Layers,
  Download,
  FileImage,
  Brush,
  Undo2,
  Redo2,
  Scan,
  Copy,
  Clipboard,
  MousePointer,
} from 'lucide-react'
import { useState, useEffect, useRef } from 'react'
import { createPortal } from 'react-dom'
import {
  Search,
  Settings,
  X,
  Command,
  Keyboard,
  PanelsTopLeft,
  Palette,
  Save,
  RotateCcw,
  Check,
  ArrowUpRight,
} from 'lucide-react'
import { cacheInfo, clearImages } from './Paper'
import { initialSizes } from './workspace'
import './p6.css'

const icons = {
  settings: Settings,
  overview: Grid2X2,
  viewer: Image,
  read: BookOpen,
  layer: Layers,
  next: ArrowRight,
  prev: ArrowLeft,
  fit: Scan,
  bubble: Pencil,
  text: Type,
  pen: Brush,
  mask: Grid2X2,
  edit: MousePointer,
  frame: Scan,
  crop: Image,
  undo: Undo2,
  redo: Redo2,
  save: Save,
  version: RotateCcw,
  roll: RotateCw,
  jobs: ListChecks,
  channel: Play,
  export: FileImage,
  all: Download,
  duplicate: Copy,
  copyImage: Image,
  pasteFrame: Clipboard,
  pass: Check,
  replace: Image,
  palette: Command,
}
function Symbol6({ id }: { id: Action }) {
  const Icon = icons[id]
  return <Icon />
}
export const commands = [
  ['settings', '打开设置', 'dksz', 'Ctrl+,'],
  ['palette', '命令面板', 'mlmb', 'Ctrl+Shift+P'],
  ['overview', '全书总览', 'qszl'],
  ['viewer', '看图器', 'ktq'],
  ['read', '切换阅读', 'qh yd'],
  ['layer', '图层', 'tc'],
  ['next', '下一页', 'xyy', 'PageDown'],
  ['prev', '上一页', 'syy', 'PageUp'],
  ['fit', '画布适屏', 'hbsp', 'Ctrl+0'],
  ['bubble', '添加气泡', 't j q p', 'B'],
  ['text', '添加文字', 'tjwz', 'T'],
  ['pen', '画笔', 'hb'],
  ['mask', '打码', 'dm'],
  ['edit', '漫画编辑', 'mhbj'],
  ['frame', '调整画框', 'tzhk', 'V'],
  ['crop', '移动图片', 'ydtp', 'M'],
  ['undo', '撤销', 'cx', 'Ctrl+Z'],
  ['redo', '重做', 'cz', 'Ctrl+Y'],
  ['save', '保存工作稿', 'bcgzg', 'Ctrl+S'],
  ['version', '版本与归档', 'bbygd'],
  ['roll', '重抽当前画格', 'cqdqhg', 'Ctrl+R'],
  ['jobs', '生成队列', 'scdl'],
  ['channel', '生图渠道', 'stqd'],
  ['export', '导出当前页面', 'dcdqym'],
  ['all', '导出全书', 'dcqs'],
  ['replace', '替换图片', 'thtp'],
  ['duplicate', '复制副本', 'fzfb', 'Ctrl+D'],
  ['copyImage', '复制原图', 'fzyt', 'Ctrl+Shift+C'],
  ['pasteFrame', '粘贴到画格', 'ztdhg', 'Ctrl+Shift+V'],
  ['pass', '打码通过', 'dmtg', 'Ctrl+Enter'],
] as const
export type Action = (typeof commands)[number][0]
export function readPref<T>(key: string, initial: T): T {
  try {
    return JSON.parse(localStorage.getItem(key) ?? 'null') ?? initial
  } catch {
    return initial
  }
}
const defaults = {
  theme: 'system',
  accent: '#0977ed',
  board: '',
  font: '',
  size: 13,
  delay: 300000,
  grid: 14,
  snap: true,
}
export const prefs = () => {
  const p = { ...defaults, ...readPref('ui6', {}) }
  if (p.delay === 950) p.delay = 300000
  return p
}
export function applyTheme() {
  const p = prefs(),
    root = document.documentElement
  root.classList.toggle(
    'night',
    p.theme === 'dark' ||
      (p.theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches),
  )
  root.style.setProperty('--blue', p.accent)
  root.style.setProperty(
    '--stage',
    p.board || (root.classList.contains('night') ? '#16191e' : '#dedfe5'),
  )
  root.style.setProperty('--ui-font', p.font ? JSON.stringify(p.font) : '"Segoe UI"')
  root.style.setProperty('--ui-size', p.size + 'px')
  root.style.setProperty('--tint', 'color-mix(in srgb,var(--blue) 13%,transparent)')
}
const keys = () => readPref<Record<string, string>>('bindings', {})
function binding(id: Action) {
  return keys()[id] ?? commands.find((c) => c[0] === id)?.[3] ?? ''
}
function chord(e: KeyboardEvent) {
  const k = e.key.length === 1 ? e.key.toUpperCase() : e.key
  return [e.ctrlKey ? 'Ctrl' : '', e.altKey ? 'Alt' : '', e.shiftKey ? 'Shift' : '', k]
    .filter(Boolean)
    .join('+')
}
export function fire(id: Action) {
  window.dispatchEvent(new CustomEvent('action', { detail: id }))
}
export function Preferences({ active }: { active: boolean }) {
  const nav = useNavigation(6)
  const tab = nav.current
  const [panel, show] = useState(''),
    [query, filter] = useState(''),
    [pos, point] = useState(0)
  const [p, change] = useState(prefs),
    [record, listen] = useState<Action>(),
    [problem, warn] = useState('')
  const [layouts, save] = useState(() =>
    readPref<Record<string, ReturnType<typeof initialSizes>>>('workspaces', {}),
  )
  const [shareBank, share] = useState(false)
  const [presetName, titlePreset] = useState('')
  const [profiles, profilesSet] = useState(() =>
    readPref<Record<string, Record<string, string | null>>>('creative-profiles', {}),
  )
  const [cache, cacheSet] = useState(cacheInfo)
  const [cap, capSet] = useState(() => readPref<number>('cache-max', 96))
  const creativeKeys = ['nai-settings', 'bubble-default', 'defaultArtist', 'page-dimensions']
  const [dims, resize] = useState(() => readPref<number[]>('page-dimensions', [832, 1216]))
  const [title, rename] = useState(''),
    [recent, update] = useState(() => readPref<Action[]>('recent-commands', []))
  const focus = useRef<HTMLElement | null>(null)
  function reset() {
    filter('')
    point(0)
    listen(undefined)
    warn('')
  }
  function open(name: string) {
    cacheSet(cacheInfo())
    if (!panel) focus.current = document.activeElement as HTMLElement
    reset()
    show(name)
  }
  function close() {
    show('')
    reset()
    focus.current?.focus({ preventScroll: true })
  }
  function execute(id: Action) {
    if (id === 'settings' || id === 'palette') {
      open(id)
      return
    }
    const next = [id, ...recent.filter((t) => t !== id)].slice(0, 6)
    update(next)
    localStorage.setItem('recent-commands', JSON.stringify(next))
    close()
    requestAnimationFrame(() => fire(id))
  }
  function patch(fields: Partial<typeof p>) {
    const data = { ...p, ...fields }
    change(data)
    localStorage.setItem('ui6', JSON.stringify(data))
    applyTheme()
  }
  const matches = (s: string) =>
    s.toLowerCase().replaceAll(' ', '').includes(query.toLowerCase().trim())
  const found = commands
    .filter(
      ([id, label, py]) =>
        (active || id === 'settings') &&
        id !== 'palette' &&
        matches(label + ' ' + py + ' ' + binding(id)),
    )
    .sort(
      (a, b) =>
        (recent.includes(a[0]) ? recent.indexOf(a[0]) : 99) -
        (recent.includes(b[0]) ? recent.indexOf(b[0]) : 99),
    )
  useEffect(() => {
    const media = matchMedia('(prefers-color-scheme: dark)')
    applyTheme()
    media.addEventListener('change', applyTheme)
    return () => media.removeEventListener('change', applyTheme)
  }, [])
  useEffect(() => {
    const listener = (e: Event) => {
      const id = (e as CustomEvent).detail
      if (id === 'settings' || id === 'palette') open(id)
    }
    function key(e: KeyboardEvent) {
      if (e.isComposing || e.defaultPrevented) return
      const consume = () => {
        e.preventDefault()
        e.stopImmediatePropagation()
      }
      if (panel) {
        if (e.key === 'Escape') {
          consume()
          if (record) listen(undefined)
          else close()
          return
        }
        if (record) {
          consume()
          if (['Alt', 'Control', 'Shift', 'Meta'].includes(e.key)) return
          const combo = chord(e)
          const other = commands.find((c) => c[0] !== record && binding(c[0]) === combo)
          if (
            other ||
            e.metaKey ||
            [
              'Ctrl+C',
              'Ctrl+V',
              'Ctrl+X',
              'Ctrl+Shift+Z',
              'Delete',
              'Enter',
              'Tab',
              ' ',
              'Backspace',
            ].includes(combo) ||
            e.key.startsWith('Arrow')
          ) {
            warn('已占用 · ' + (other?.[1] ?? '系统或画布操作'))
            return
          }
          localStorage.setItem('bindings', JSON.stringify({ ...keys(), [record]: combo }))
          listen(undefined)
          warn('')
          return
        }
        if (
          panel === 'palette' &&
          found.length &&
          ['ArrowDown', 'ArrowUp', 'Enter'].includes(e.key)
        ) {
          consume()
          if (e.key === 'Enter') execute(found[pos % found.length][0])
          else point((pos + (e.key === 'ArrowUp' ? -1 : 1) + found.length) % found.length)
        }
        return
      }
      if (document.querySelector('.veil,.context')) return
      const id = commands.find((c) => binding(c[0]) === chord(e))?.[0]
      if (!id || (!active && id !== 'settings' && id !== 'palette')) return
      if (
        (e.target as HTMLElement)?.closest?.(
          'input,textarea,select,[contenteditable=true],[role=separator]',
        ) &&
        !['settings', 'palette', 'save'].includes(id)
      )
        return
      consume()
      if (e.repeat) return
      if (id === 'settings' || id === 'palette') open(id)
      else fire(id)
    }
    window.addEventListener('keydown', key, true)
    window.addEventListener('action', listener)
    return () => {
      window.removeEventListener('keydown', key, true)
      window.removeEventListener('action', listener)
    }
  })
  useEffect(() => {
    document.querySelector('.castList .chosen')?.scrollIntoView({ block: 'nearest' })
  }, [pos])
  if (!panel) return null
  async function importPack(file: File) {
    try {
      const data = JSON.parse(await file.text())
      if (data.format !== 'atelier-1' || !data.ui6 || !data.bindings || !data.workspaces)
        throw Error('工作区配置无效')
      const ui = data.ui6
      for (const [k, v] of Object.entries(defaults))
        if (typeof ui[k] !== typeof v) throw Error('配置缺少 ' + k)
      if (
        !['dark', 'light', 'system'].includes(ui.theme) ||
        ![950, 3000, 5000, 15000, 30000, 60000, 180000, 300000, 600000].includes(ui.delay) ||
        !/^#[0-9a-f]{6}$/i.test(ui.accent) ||
        (ui.board && !/^#[0-9a-f]{6}$/i.test(ui.board)) ||
        ![12, 13, 14, 15, 16].includes(ui.size) ||
        !Number.isInteger(ui.grid) ||
        ui.grid < 2 ||
        ui.grid > 64
      )
        throw Error('外观或保存参数无效')
      const chords = commands.map(([id, , , def]) => data.bindings[id] ?? def).filter(Boolean)
      if (chords.some((c) => typeof c !== 'string') || new Set(chords).size !== chords.length)
        throw Error('快捷键冲突')
      for (const item of [...Object.values(data.workspaces), data.panes])
        for (const field of Object.keys(initialSizes()))
          if (!Number.isFinite(item[field])) throw Error('无效布局')
      if (!confirm('应用导入的外观、快捷键、工作区布局和保存偏好？')) return
      if (data.banks && confirm('同时合并画师串和角色库？本机同名项保留。')) {
        for (const key of ['artists', 'roles']) {
          const list = readPref<{ name: string }[]>(key, [])
          if (!Array.isArray(data.banks[key])) continue
          for (const t of data.banks[key]) {
            if (
              t &&
              typeof t.name === 'string' &&
              typeof t.prompt === 'string' &&
              typeof t.negative === 'string' &&
              !list.some((old) => old.name === t.name)
            ) {
              const { name, prompt, negative } = t
              const r = {
                name,
                prompt,
                negative,
                ...(key === 'artists' && t.params ? { params: t.params } : {}),
              }
              list.push(r)
            }
          }
          localStorage.setItem(key, JSON.stringify(list))
        }
      }
      localStorage.setItem('bindings', JSON.stringify(data.bindings))
      persist(data.workspaces)
      restore(data.panes)
      patch(ui)
    } catch (e) {
      alert(String(e))
    }
  }
  const groups = sections.map((t) => t[0])
  const group = (i: number, words: string) => (query ? matches(groups[i] + words) : tab === i)
  const persist = (next: typeof layouts) => {
    localStorage.setItem('workspaces', JSON.stringify(next))
    save(next)
  }
  function restore(data: ReturnType<typeof initialSizes>) {
    localStorage.setItem('pane-sizes', JSON.stringify(data))
    window.dispatchEvent(new Event('layout-change'))
  }
  return createPortal(
    <div
      className={'veil p6 ' + panel}
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) close()
      }}
    >
      {panel === 'palette' ? (
        <article className="cast">
          <div className="find6">
            <Search />
            <input
              autoFocus
              placeholder="输入命令或拼音首字母"
              value={query}
              onChange={(e) => {
                filter(e.target.value)
                point(0)
              }}
            />
            <kbd>Esc</kbd>
          </div>
          <div className="castList">
            {found.map(([id, label], i) => (
              <button
                key={id}
                className={i === pos ? 'chosen' : ''}
                onPointerMove={() => point(i)}
                onClick={() => execute(id)}
              >
                {recent.includes(id) ? <RotateCcw /> : <Symbol6 id={id} />}
                {label}
                <div className="grow" />
                {binding(id) && <kbd>{binding(id)}</kbd>}
                {i === pos && <ArrowUpRight />}
              </button>
            ))}
            {!found.length && <small>没有匹配的命令</small>}
          </div>
        </article>
      ) : (
        <article className="prefWindow">
          <SystemSide
            nav={nav}
            query={query}
            filter={(s) => {
              filter(s)
              listen(undefined)
            }}
            close={close}
            clear={reset}
            channel={active ? () => execute('channel') : undefined}
          />
          <div className="prefMain" key={tab} data-search={!!query}>
            {!query && <SystemHeading entry={sections[tab]} />}
            {tab === 6 && !query && (
              <>
                <SystemLinks items={[0, 1, 2]} onSelect={nav.go} />
                <SystemLinks items={[3, 4, 5]} onSelect={nav.go} />
              </>
            )}
            {group(0, '主题浅色深色跟随系统强调色画布背景字体字号') && (
              <>
                <h3>外观</h3>
                <div className="themes">
                  {['system', 'light', 'dark'].map((t, i) => (
                    <button
                      className={p.theme === t ? 'active' : ''}
                      key={t}
                      onClick={() => patch({ theme: t })}
                    >
                      <div className={'swatch ' + t}>
                        <i />
                        <i />
                        <i />
                      </div>
                      {['跟随系统', '浅色', '深色'][i]}
                      {p.theme === t && <Check />}
                    </button>
                  ))}
                </div>
                <label>
                  强调色
                  <div className="line">
                    {['#0977ed', '#655ad8', '#ba4580', '#bf5a27', '#128277'].map((c) => (
                      <button
                        key={c}
                        aria-label={c}
                        style={{ background: c }}
                        onClick={() => patch({ accent: c })}
                      >
                        {p.accent === c && <Check />}
                      </button>
                    ))}
                    <input
                      type="color"
                      value={p.accent}
                      onChange={(e) => patch({ accent: e.target.value })}
                    />
                  </div>
                </label>
                <label>
                  画布背景
                  <div className="line">
                    <button onClick={() => patch({ board: '' })}>跟随主题</button>
                    <input
                      type="color"
                      value={p.board || '#dedfe5'}
                      onChange={(e) => patch({ board: e.target.value })}
                    />
                  </div>
                </label>
                <label>
                  界面字体
                  <input
                    placeholder="系统默认"
                    value={p.font}
                    onChange={(e) => patch({ font: e.target.value })}
                  />
                </label>
                <label>
                  界面字号
                  <select value={p.size} onChange={(e) => patch({ size: +e.target.value })}>
                    {[12, 13, 14, 15, 16].map((n) => (
                      <option key={n} value={n}>
                        {n} px
                      </option>
                    ))}
                  </select>
                </label>
              </>
            )}
            {group(1, '布局分栏预设导入导出') && (
              <>
                <h3>工作区布局</h3>
                <div className="line">
                  <input
                    placeholder="布局名称"
                    value={title}
                    onChange={(e) => rename(e.target.value)}
                  />
                  <button
                    disabled={!title.trim()}
                    onClick={() => {
                      persist({
                        ...layouts,
                        [title.trim()]: readPref('pane-sizes', initialSizes()),
                      })
                      rename('')
                    }}
                  >
                    保存当前布局
                  </button>
                </div>
                <label>
                  导出时附带画师串和角色词
                  <input
                    type="checkbox"
                    checked={shareBank}
                    onChange={(e) => share(e.target.checked)}
                  />
                </label>
                <div className="line">
                  <button
                    onClick={() =>
                      void invoke('export_workspace', {
                        contents: JSON.stringify(
                          {
                            format: 'atelier-1',
                            banks: shareBank
                              ? { artists: readPref('artists', []), roles: readPref('roles', []) }
                              : undefined,
                            ui6: p,
                            bindings: keys(),
                            workspaces: layouts,
                            panes: readPref('pane-sizes', initialSizes()),
                          },
                          null,
                          2,
                        ),
                      }).catch((e) => alert(String(e)))
                    }
                  >
                    导出工作区
                  </button>
                  <button onClick={() => document.getElementById('import6')?.click()}>
                    导入工作区
                  </button>
                  <input
                    hidden
                    id="import6"
                    type="file"
                    accept=".json"
                    onChange={(e) => {
                      const f = e.target.files?.[0]
                      if (f) void importPack(f)
                      e.target.value = ''
                    }}
                  />
                </div>
                <label>
                  默认布局<button onClick={() => restore(initialSizes())}>恢复</button>
                </label>
                {Object.entries(layouts).map(([name, data]) => (
                  <label key={name}>
                    {name}
                    <div className="line">
                      <button onClick={() => restore(data)}>应用</button>
                      <button
                        title="移除布局"
                        onClick={() => {
                          const next = { ...layouts }
                          delete next[name]
                          persist(next)
                        }}
                      >
                        <X />
                      </button>
                    </div>
                  </label>
                ))}
              </>
            )}
            {((!query && tab === 2) ||
              (query &&
                commands.some(([id, label, py]) =>
                  matches('快捷键' + label + py + binding(id)),
                ))) && (
              <>
                <h3>快捷键</h3>
                <button
                  onClick={() => {
                    localStorage.removeItem('bindings')
                    listen(undefined)
                    warn('已恢复默认快捷键')
                  }}
                >
                  恢复默认
                </button>
                {commands
                  .filter(([id, label, py]) => matches('快捷键' + label + py + binding(id)))
                  .map(([id, label]) => (
                    <label key={id}>
                      {label}
                      <button
                        className={record === id ? 'active' : ''}
                        onClick={() => {
                          listen(id)
                          warn('')
                        }}
                      >
                        {record === id ? problem || '请按快捷键' : binding(id) || '未绑定'}
                      </button>
                    </label>
                  ))}
              </>
            )}
            {group(3, '保存间隔打码马赛克格宽生图渠道吸附对齐尺寸') && (
              <>
                <h3>创作与保存</h3>
                <label>
                  智能对齐
                  <input
                    type="checkbox"
                    checked={p.snap}
                    onChange={(e) => patch({ snap: e.target.checked })}
                  />
                </label>
                <label>
                  工作稿自动保存
                  <select value={p.delay} onChange={(e) => patch({ delay: +e.target.value })}>
                    {[3000, 5000, 15000, 30000, 60000, 180000, 300000, 600000].map((n) => (
                      <option key={n} value={n}>
                        {n >= 60000 ? n / 60000 + ' 分钟' : n / 1000 + ' 秒'}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  新页面打码格宽
                  <input
                    type="number"
                    min={2}
                    max={64}
                    value={p.grid}
                    onChange={(e) =>
                      patch({ grid: Math.min(64, Math.max(2, Math.round(+e.target.value))) })
                    }
                  />
                </label>
                <label>
                  新工程首张画布
                  <div className="line">
                    {dims.map((v, i) => (
                      <input
                        key={i}
                        type="number"
                        min={64}
                        max={8192}
                        style={{ width: 88 }}
                        value={v}
                        onChange={(e) =>
                          resize(dims.map((d, j) => (j === i ? +e.target.value : d)))
                        }
                        onBlur={() => {
                          const sizes = dims.map((n) => Math.max(64, Math.min(8192, Math.round(n))))
                          resize(sizes)
                          localStorage.setItem('page-dimensions', JSON.stringify(sizes))
                        }}
                      />
                    ))}
                  </div>
                </label>
                {active && (
                  <label>
                    生图渠道<button onClick={() => execute('channel')}>渠道与模型</button>
                  </label>
                )}
              </>
            )}
            {group(4, '保存偏好') && (
              <>
                <h3>创作预设</h3>
                <div className="line">
                  <input
                    placeholder="预设名称"
                    value={presetName}
                    onChange={(e) => titlePreset(e.target.value)}
                  />
                  <button
                    disabled={!presetName.trim()}
                    onClick={() => {
                      const profile = Object.fromEntries(
                        creativeKeys.map((k) => [k, localStorage.getItem(k)]),
                      )
                      profile.grid = String(p.grid)
                      const next = { ...profiles, [presetName.trim()]: profile }
                      profilesSet(next)
                      localStorage.setItem('creative-profiles', JSON.stringify(next))
                      titlePreset('')
                    }}
                  >
                    保存当前偏好
                  </button>
                </div>
                {Object.entries(profiles).map(([name, profile]) => (
                  <label key={name}>
                    {name}
                    <div className="line">
                      <button
                        onClick={() => {
                          for (const k of creativeKeys) {
                            const v = profile[k]
                            if (v == null) localStorage.removeItem(k)
                            else localStorage.setItem(k, v)
                          }
                          resize(readPref('page-dimensions', [832, 1216]))
                          patch({ grid: Number(profile.grid) })
                          window.dispatchEvent(new Event('generation-preset'))
                        }}
                      >
                        应用
                      </button>
                      <button
                        title="移除预设"
                        onClick={() => {
                          const next = { ...profiles }
                          delete next[name]
                          profilesSet(next)
                          localStorage.setItem('creative-profiles', JSON.stringify(next))
                        }}
                      >
                        <X />
                      </button>
                    </div>
                  </label>
                ))}
              </>
            )}
            {group(5, '清理内存上限') && (
              <>
                <h3>图片缓存</h3>
                <label>
                  估算缓存 {cache.count} 张 · {(cache.bytes / 1048576).toFixed(1)} MB
                  <button
                    onClick={() => {
                      clearImages()
                      cacheSet(cacheInfo())
                    }}
                  >
                    清理缓存
                  </button>
                </label>
                <label>
                  内存缓存上限
                  <select
                    value={cap}
                    onChange={(e) => {
                      capSet(+e.target.value)
                      localStorage.setItem('cache-max', e.target.value)
                    }}
                  >
                    {[64, 96, 128, 256, 512, 1024].map((n) => (
                      <option key={n} value={n}>
                        {n} MB
                      </option>
                    ))}
                  </select>
                </label>
              </>
            )}
          </div>
        </article>
      )}
    </div>,
    document.body,
  )
}
