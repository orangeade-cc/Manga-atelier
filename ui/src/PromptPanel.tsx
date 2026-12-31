import { Check } from 'lucide-react'
import { Cover } from './StyleShelf'
import { createPortal } from 'react-dom'
import { useLayoutEffect } from 'react'
import { useEffect, useMemo, useState, useRef } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  Save,
  ChevronDown,
  Unlink,
  Star,
  Palette,
  FolderOpen,
  RefreshCw,
  Search,
  Copy,
  Plus,
  Trash2,
  BookOpen,
} from 'lucide-react'
import type { Page, Panel, Recipe, Anchor } from './model'
import { ArtistOptions } from './ArtistOptions'
import { bindArtist, combined, translate, weighted, library } from './prompts'
import { parsePromptTags } from './promptTags.mjs'
import * as project from './project'
import { uid } from './layout'

import { completeNai } from './Generator'
type Hit = [string, string, number, boolean?]
type Props = {
  p: Page
  f: Panel
  online: boolean
  anchor: string
  select: (id: string) => void
}
const blank = { name: '', prompt: '', negative: '' }
function useHits(query: string, category?: number, remote = false) {
  const [hits, set] = useState<Hit[]>([])
  const [nai, put] = useState<string[]>([])
  useEffect(() => {
    let live = true
    put([])
    if (!remote || query.length < 2 || query.length > 100 || !/^[a-zA-Z0-9 _()'./-]+$/.test(query))
      return
    const timer = setTimeout(
      () =>
        completeNai(query)
          .then((v) => {
            if (live) put(v)
          })
          .catch(() => {}),
      320,
    )
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [query, remote])
  useEffect(() => {
    let live = true
    set([])
    if (!query) return
    const timer = setTimeout(
      () =>
        invoke<Hit[]>('suggest', {
          query: query.toLowerCase().replaceAll('_', ' '),
          category,
        })
          .then((data) => {
            if (live) set(data)
          })
          .catch(() => {}),
      130,
    )
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [query, category])
  if (!nai.length) return hits
  const merged = nai.map<Hit>((name) => [name, hits.find((x) => x[0] === name)?.[1] ?? '', 0, true])
  return [...merged, ...hits.filter((t) => !nai.includes(t[0]))].slice(0, 8)
}
export function Words({
  label,
  value,
  change,
  online,
}: {
  label: string
  value: string
  change: (value: string) => void
  online: boolean
}) {
  const input = useRef<HTMLTextAreaElement>(null)
  const tags = useMemo(() => parsePromptTags(value), [value])
  const [dict, setDict] = useState<Record<string, string>>({})
  const [failed, fail] = useState(false)
  const [selected, pick] = useState(-1)
  const [pos, at] = useState(-1)
  const [highlight, mark] = useState(0)
  const popup = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const el = popup.current,
      field = input.current
    if (!el || !field) return
    function place() {
      const r = field!.getBoundingClientRect()
      el!.style.left = r.left + 'px'
      el!.style.width = r.width + 'px'
      el!.style.top =
        (innerHeight - r.bottom > 200 ? r.bottom + 2 : r.top - el!.offsetHeight - 2) + 'px'
    }
    place()
    const active = el.querySelector<HTMLElement>('button.active')
    if (active && active.offsetTop + active.offsetHeight > el.scrollTop + el.clientHeight)
      el.scrollTop = active.offsetTop + active.offsetHeight - el.clientHeight
    if (active && active.offsetTop < el.scrollTop) el.scrollTop = active.offsetTop
    window.addEventListener('scroll', place, true)
    window.addEventListener('resize', place)
    return () => {
      window.removeEventListener('scroll', place, true)
      window.removeEventListener('resize', place)
    }
  })
  const token = tags[selected]
  const partial = pos < 0 ? '' : (value.slice(0, pos).match(/[^,，\n|{}\[\]:]+$/)?.[0] ?? '')
  const [remote, toggleRemote] = useState(() => localStorage.getItem('nai-complete') === 'yes')
  useEffect(() => {
    const sync = () => toggleRemote(localStorage.getItem('nai-complete') === 'yes')
    window.addEventListener('completion-setting', sync)
    return () => window.removeEventListener('completion-setting', sync)
  }, [])
  const hits = useHits(partial.trim(), undefined, remote && !label.includes('画师串'))
  useEffect(() => {
    const controller = new AbortController()
    const terms = tags.map((t) => t.lookupTag)
    fail(false)
    if (!terms.length) return
    const timer = setTimeout(
      async () => {
        try {
          const found = await invoke<string[]>('lookup', { terms })
          if (controller.signal.aborted) return
          const pairs = Object.fromEntries(terms.map((t, i) => [t, found[i]]))
          setDict(pairs)
          if (!online) return
          const missing = terms.filter((t, i) => !found[i] && !tags[i].artistPrefix)
          const extra = await translate(missing, controller.signal)
          if (!controller.signal.aborted)
            setDict({
              ...pairs,
              ...Object.fromEntries(missing.map((t, i) => [t, extra[i] ?? ''])),
            })
        } catch {
          if (!controller.signal.aborted) fail(true)
        }
      },
      online ? 550 : 110,
    )
    return () => {
      controller.abort()
      clearTimeout(timer)
    }
  }, [tags, online])
  function complete(word: string) {
    const start = pos - partial.trimStart().length
    const end = pos + (value.slice(pos).match(/^[^,，\n|{}\[\]:]*/)?.[0].length ?? 0)
    const insert = word + (end === value.length ? ', ' : '')
    change(value.slice(0, start) + insert + value.slice(end))
    at(-1)
    mark(0)
    requestAnimationFrame(() =>
      input.current?.setSelectionRange(start + insert.length, start + insert.length),
    )
  }
  return (
    <div className="words">
      <div className="line">
        <b>{label}</b>
        {['本格画面描述', '整页总述', '本页场景正词', '角色描述'].includes(label) && (
          <button
            className={remote ? 'active' : ''}
            title="当前渠道在线补全，仅发送输入中的词段"
            aria-pressed={remote}
            onClick={() => {
              localStorage.setItem('nai-complete', remote ? 'no' : 'yes')
              window.dispatchEvent(new Event('completion-setting'))
            }}
          >
            NAI
          </button>
        )}
        <div className="grow" />
        {failed && <small>补译暂不可用</small>}
        <button title="复制" onClick={() => navigator.clipboard.writeText(value)}>
          <Copy />
        </button>
        <button
          title="清空"
          disabled={!value}
          onClick={() => {
            change('')
            pick(-1)
          }}
        >
          <Trash2 />
        </button>
      </div>
      <textarea
        aria-label={label}
        spellCheck={false}
        ref={input}
        rows={3}
        value={value}
        onCompositionStart={() => {
          project.composition(true)
          at(-1)
        }}
        onCompositionEnd={(e) => {
          project.composition(false)
          at(e.currentTarget.selectionStart)
        }}
        onBlur={() => {
          at(-1)
          project.composition(false)
        }}
        onChange={(e) => {
          change(e.target.value)
          pick(-1)
          mark(0)
          at((e.nativeEvent as InputEvent).isComposing ? -1 : e.target.selectionStart)
        }}
        onClick={(e) => at(e.currentTarget.selectionStart)}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing || !hits.length || pos < 0) return
          if (['ArrowUp', 'ArrowDown', 'Enter', 'Tab', 'Escape'].includes(e.key)) {
            e.preventDefault()
            if (e.key === 'Escape') at(-1)
            else if (e.key === 'Enter' || e.key === 'Tab')
              complete(hits[highlight % hits.length][0])
            else mark((highlight + (e.key === 'ArrowDown' ? 1 : -1) + hits.length) % hits.length)
          }
        }}
      />
      {pos >= 0 &&
        hits.length > 0 &&
        createPortal(
          <div ref={popup} className="matches promptPopup">
            {hits.map(([word, zh, , nai], i) => (
              <button
                key={i}
                className={i === highlight % hits.length ? 'active' : ''}
                onMouseDown={(e) => {
                  e.preventDefault()
                  complete(word)
                }}
              >
                {word}
                <small>
                  {nai ? 'NAI　' : ''}
                  {zh}
                </small>
              </button>
            ))}
          </div>,
          document.body,
        )}
      {tags.length > 0 && (
        <div className="tags">
          {tags.map((t, i) => (
            <button
              key={t.id}
              className={i === selected ? 'active' : ''}
              onClick={() => {
                pick(i === selected ? -1 : i)
                input.current?.setSelectionRange(t.start!, t.end!)
              }}
            >
              <span>{t.displayTag}</span>
              <small>{dict[t.lookupTag] || (t.artistPrefix ? '画师' : '未收录')}</small>
            </button>
          ))}
        </div>
      )}
      {token && (
        <div className="line weights">
          <small>{token.groupId ? '整组' : '词权重'}</small>
          {(['brace', 'numeric'] as const).map((kind) => (
            <span key={kind}>
              {kind === 'brace' ? '{}' : '数值'}
              {[-1, 1].map((n) => (
                <button
                  key={n}
                  title={kind === 'numeric' ? 'Shift 微调 0.01' : '调整括号层数'}
                  onClick={(e) =>
                    change(
                      weighted(
                        value,
                        token,
                        kind,
                        n * (kind === 'brace' ? 1 : e.shiftKey ? 0.01 : 0.1),
                      ),
                    )
                  }
                >
                  {n < 0 ? '−' : '+'}
                </button>
              ))}
            </span>
          ))}
          <button onClick={() => change(weighted(value, token, 'normal'))}>复位</button>
          <button
            onClick={() => {
              change(weighted(value, token, 'remove'))
              pick(-1)
            }}
          >
            删除
          </button>
        </div>
      )}
    </div>
  )
}
export function Library({
  type,
  current,
  choose,
  expanded = false,
}: {
  expanded?: boolean
  type: 'artists' | 'roles'
  current: Recipe
  choose: (r: Recipe) => void
}) {
  const [list, set] = useState(() => library(type))
  const [query, search] = useState('')
  const [preferred, prefer] = useState(() => localStorage.getItem('defaultArtist'))
  const hits = useHits(type === 'roles' ? query.trim() : '', 4)
  const update = (items: Recipe[]) => {
    localStorage.setItem(type, JSON.stringify(items))
    set(items)
  }
  function star(name: string) {
    localStorage.setItem('defaultArtist', name)
    prefer(name)
  }
  const [opened, open] = useState(false)
  const shelf = useRef<HTMLDivElement>(null)
  const [popup, position] = useState<React.CSSProperties>({})
  const [cursor, highlight] = useState(-1)
  useLayoutEffect(() => {
    if (!opened || !shelf.current) return
    function align() {
      const rect = shelf.current!.getBoundingClientRect()
      const top = rect.bottom + 5
      const below = innerHeight - top - 14
      const above = rect.top - 18
      const up = below < 255 && above > below
      position({
        left: rect.left,
        width: rect.width,
        top: up ? undefined : top,
        bottom: up ? innerHeight - rect.top + 5 : undefined,
        maxHeight: Math.min(498, up ? above : below),
      })
    }
    align()
    window.addEventListener('resize', align)
    return () => window.removeEventListener('resize', align)
  }, [opened])
  useLayoutEffect(() => {
    if (opened)
      document.querySelector('.chainDrop [data-hover=true]')?.scrollIntoView({ block: 'nearest' })
  }, [cursor, opened])
  useEffect(() => {
    if (!opened) return
    const esc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation()
        open(false)
      }
    }
    window.addEventListener('keydown', esc, true)
    return () => window.removeEventListener('keydown', esc, true)
  }, [opened])
  if (type === 'artists') {
    const exact = list.find((t) => t.name === current.name)
    const preferredStyle = list.find((t) => t.name === preferred)
    const matched = list.filter((t) =>
      [t.name, t.prompt, t.negative].join(' ').toLowerCase().includes(query.trim().toLowerCase()),
    )
    function saveStyle(makeDefault = false) {
      if (!current.name.trim()) return
      update([bindArtist(current), ...list.filter((t) => t.name !== current.name)])
      if (makeDefault) star(current.name)
      search('')
    }
    return (
      <div className="styleBank">
        {!expanded && (
          <div className="line" ref={shelf}>
            <button
              className="styleSelect"
              onClick={() => {
                search('')
                highlight(
                  Math.max(
                    0,
                    list.findIndex((t) => t.name === current.name),
                  ),
                )
                open(!opened)
              }}
              aria-expanded={opened}
            >
              <Palette />
              <b>{current.name || '选择画师串'}</b>
              <ChevronDown />
            </button>
            <button
              title="载入默认画师串"
              disabled={!preferredStyle}
              onClick={() => choose({ ...preferredStyle! })}
            >
              <FolderOpen />
            </button>
            <button
              title="解除绑定"
              disabled={!current.name && !current.prompt && !current.negative}
              onClick={() => choose({ ...blank })}
            >
              <Unlink />
            </button>
          </div>
        )}
        <div className="line styleActions">
          <button title="保存到个人库" disabled={!current.name.trim()} onClick={() => saveStyle()}>
            <Save />
            {exact ? '更新画师串' : '存入个人库'}
          </button>
          <button
            disabled={!current.name.trim()}
            className={preferred && preferred === current.name ? 'active' : ''}
            onClick={() => (preferred === current.name ? star('') : saveStyle(true))}
          >
            <Star />
            {preferred && preferred === current.name ? '已设默认' : '设为默认'}
          </button>
        </div>
        {opened &&
          createPortal(
            <div
              className="chainDismiss"
              onPointerDown={(e) => {
                if (e.target === e.currentTarget) open(false)
              }}
            >
              <div className="chainDrop" style={popup}>
                <div className="chainFind">
                  <Search />
                  <input
                    autoFocus
                    aria-label="搜索画师串"
                    placeholder="搜索画师串"
                    value={query}
                    onChange={(e) => {
                      search(e.target.value)
                      highlight(0)
                    }}
                    onKeyDown={(e) => {
                      if (e.nativeEvent.isComposing || !matched.length) return
                      if (['ArrowDown', 'ArrowUp'].includes(e.key)) {
                        e.preventDefault()
                        highlight(
                          (cursor + (e.key === 'ArrowUp' ? -1 : 1) + matched.length) %
                            matched.length,
                        )
                      } else if (e.key === 'Enter' && matched[cursor]) {
                        e.preventDefault()
                        choose({ ...matched[cursor] })
                        open(false)
                      }
                    }}
                  />
                </div>
                <div role="listbox" aria-label="画师串" className="chainList">
                  {matched.map((t, i) => (
                    <button
                      key={t.name}
                      role="option"
                      aria-selected={t.name === current.name}
                      data-hover={cursor === i}
                      onMouseMove={() => highlight(i)}
                      onClick={() => {
                        choose({ ...t })
                        open(false)
                      }}
                    >
                      <span className="chainPic">
                        <Cover name={t.name} />
                      </span>
                      <span>{t.name}</span>
                      {t.name === current.name && <Check />}
                    </button>
                  ))}
                  {!matched.length && <small>{list.length ? '无匹配画师串' : '个人库为空'}</small>}
                </div>
              </div>
            </div>,
            document.body,
          )}
      </div>
    )
  }
  return (
    <details className="library" open={expanded || undefined}>
      <summary>
        <BookOpen />
        个人角色库 · {list.length}
      </summary>
      <div className="line">
        <input
          placeholder="搜索名称或提示词"
          value={query}
          onChange={(e) => search(e.target.value)}
        />
        <button
          disabled={!current.name.trim()}
          onClick={() => update([current, ...list.filter((t) => t.name !== current.name)])}
        >
          {list.some((t) => t.name === current.name) ? '更新同名' : '存入库'}
        </button>
      </div>
      {list
        .filter((t) => (t.name + ' ' + t.prompt).toLowerCase().includes(query.toLowerCase()))
        .map((r) => (
          <div className="line" key={r.name}>
            <button title={r.prompt} onClick={() => choose({ ...r })}>
              {r.name}
            </button>
            <div className="grow" />
            <button
              title="仅移出个人库"
              onClick={() => {
                update(list.filter((t) => t !== r))
              }}
            >
              <Trash2 />
            </button>
          </div>
        ))}
      {hits.map(([word, zh]) => (
        <button key={word} onClick={() => choose({ name: zh || word, prompt: word, negative: '' })}>
          {word} {zh}
        </button>
      ))}
    </details>
  )
}
export function Artist({ p, pages, online }: { p: Page; pages: Page[]; online: boolean }) {
  const artist = p.artist ?? blank
  const set = (value: Recipe | null) =>
    project.edit({ page: p.id, id: p.id, field: 'artist', value: value ? bindArtist(value) : null })
  return (
    <>
      <Library
        type="artists"
        current={artist}
        choose={(r) => set(!r.name && !r.prompt && !r.negative ? null : bindArtist(r))}
      />
      <div className="line">
        <input
          placeholder="画师串名称"
          value={artist.name}
          onChange={(e) => set({ ...artist, name: e.target.value })}
        />
      </div>

      <Words
        label="画师串正词"
        value={artist.prompt}
        online={false}
        change={(prompt) => set({ ...artist, prompt })}
      />
      <details>
        <summary>画师串负词{artist.negative ? ' · 已填' : ''}</summary>
        <Words
          label="画师串负词"
          value={artist.negative}
          online={online}
          change={(negative) => set({ ...artist, negative })}
        />
      </details>
      <ArtistOptions recipe={artist} change={set} />
      <button
        className="save"
        onClick={() => {
          if (
            !p.artist &&
            pages.some((q) => q.artist) &&
            !confirm('当前页未绑定画师串，确定清除整话的画师串吗？')
          )
            return
          for (const q of pages)
            if (q.id !== p.id)
              project.edit({
                page: q.id,
                id: q.id,
                field: 'artist',
                value: p.artist ? bindArtist(p.artist) : null,
              })
        }}
      >
        <RefreshCw />
        同步画师串到整话 · {pages.length} 页
      </button>
    </>
  )
}
export function Scene({ p, online }: { p: Page; online: boolean }) {
  return (
    <details open>
      <summary>本页场景</summary>
      <Words
        label="本页场景正词"
        value={p.scene ?? ''}
        online={online}
        change={(scene) => project.layout({ ...p, scene })}
      />
      <details>
        <summary>本页场景负词{p.scene_negative ? ' · 已填' : ''}</summary>
        <Words
          label="本页场景负词"
          value={p.scene_negative ?? ''}
          online={online}
          change={(scene_negative) => project.layout({ ...p, scene_negative })}
        />
      </details>
    </details>
  )
}
export function PromptPanel({ p, f, online, anchor, select }: Props) {
  const anchors = f.anchors ?? []
  const current = anchors.find((t) => t.id === anchor) ?? anchors[0]
  const put = (value: Anchor[]) => project.edit({ page: p.id, id: f.id, field: 'anchors', value })
  const patch = (v: Partial<Anchor>) =>
    put(anchors.map((t) => (t === current ? { ...t, ...v } : t)))
  const role = current?.role ?? blank
  const set = (role: Recipe) => patch({ role })
  function add(role: Recipe) {
    const id = uid()
    put([
      ...anchors,
      {
        id,
        enabled: true,
        center: [
          0.25 + 0.25 * (anchors.length % 3),
          0.4 + 0.2 * (Math.floor(anchors.length / 3) % 2),
        ],
        role,
      },
    ])
    select(id)
  }
  const preview = combined(p, f)
  return (
    <>
      <div className="promptPin">
        <Words
          label="本格画面描述"
          value={f.prompt}
          online={online}
          change={(value) => project.edit({ page: p.id, id: f.id, field: 'prompt', value })}
        />
      </div>
      <details>
        <summary>本格补充负面词 · {f.negative ? '已填' : '空'}</summary>
        <Words
          label="负面词"
          value={f.negative}
          online={online}
          change={(value) => project.edit({ page: p.id, id: f.id, field: 'negative', value })}
        />
      </details>
      <div className="row">
        <b>角色锚点 · {anchors.length}</b>
        <div className="grow" />
        <button onClick={() => add({ ...blank, name: '角色 ' + (anchors.length + 1) })}>
          <Plus />
          角色
        </button>
      </div>
      <Library type="roles" current={role} choose={add} />
      {anchors.length > 0 && (
        <div className="line roles">
          {anchors.map((a, i) => (
            <button
              className={current === a ? 'active' : ''}
              key={a.id}
              onClick={() => select(a.id)}
            >
              {i + 1} {a.role.name}
              {!a.enabled && ' · 停用'}
            </button>
          ))}
        </div>
      )}
      {current && (
        <div key={current.id}>
          <div className="line">
            <input
              placeholder="角色名"
              value={role.name}
              onChange={(e) => set({ ...role, name: e.target.value })}
            />
            <button
              className={current.enabled ? 'active' : ''}
              onClick={() => patch({ enabled: !current.enabled })}
            >
              {current.enabled ? '启用' : '停用'}
            </button>
            <button title="移除本格角色" onClick={() => put(anchors.filter((t) => t !== current))}>
              <Trash2 />
            </button>
          </div>
          <Words
            label="角色描述"
            value={role.prompt}
            online={online}
            change={(prompt) => set({ ...role, prompt })}
          />
          <details>
            <summary>角色负面词 · {role.negative ? '已填' : '空'}</summary>
            <Words
              label="角色负面词"
              value={role.negative}
              online={online}
              change={(negative) => set({ ...role, negative })}
            />
          </details>
        </div>
      )}
      <details className="combined">
        <summary>查看组合结果</summary>
        <p>正词　{preview.prompt}</p>
        <p>负词　{preview.negative}</p>
        {preview.roles.map((t) => (
          <p key={t.id}>
            {t.role.name}　{t.role.prompt}
            <br />
            负词　{t.role.negative}
          </p>
        ))}
      </details>
    </>
  )
}
