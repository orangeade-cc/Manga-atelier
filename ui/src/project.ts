import { invoke } from '@tauri-apps/api/core'
import {
  art,
  type Art,
  type Take,
  target as getPanel,
  serialized,
  pageEdit,
  type Page,
  change,
  conflicts,
  operations,
  read,
  same,
  withDraft,
  type Edit,
  type Opened,
  type Snapshot,
  type Draft,
} from './model.ts'

let active: Opened | undefined
let draft: Draft = []
let incoming: Snapshot | undefined
let busy = false,
  opening = false,
  polling = false,
  dirtyTime = 0
let failure = '',
  onlineError = '',
  notice = ''
let composing = false,
  dragging = false
const listeners = new Set<() => void>()
const state = () => ({ active, draft, incoming, busy, opening, failure, onlineError, notice })
let current = state()
function emit() {
  if (!draft.length) dirtyTime = 0
  else if (!dirtyTime) dirtyTime = Date.now()
  current = state()
  listeners.forEach((fn) => fn())
}
export const view = () => current
export function subscribe(fn: () => void) {
  listeners.add(fn)
  return () => {
    listeners.delete(fn)
  }
}
export function composition(v: boolean) {
  composing = v
}
export function draggingBubble(v: boolean) {
  if (v)
    for (const h of history.values()) {
      const last = h.past.at(-1)
      if (last) last.time = 0
    }
  dragging = v
}

type Step = { before: Edit; after: Edit; time: number }
const history = new Map<string, { past: Step[]; future: Step[] }>()
const masks: typeof history = new Map()
export function available(page: string, mask = false) {
  const h = (mask ? masks : history).get(page)
  return { undo: !!h?.past.length, redo: !!h?.future.length }
}
export function undo(page: string, redo = false, mask = false) {
  const h = (mask ? masks : history).get(page)
  if (!h || opening || incoming || dragging || composing) return
  const step = (redo ? h.future : h.past).pop()
  if (!step) return
  step.time = 0
  const target = redo ? h.past : h.future
  target.push(step)
  const action = redo ? step.after : step.before
  if (active && action.field === 'page') {
    const now = withLocal(active.snapshot, draft, page).book.pages[0]
    edit(pageEdit({ ...action.value, mask: now.mask, grid: now.grid }), true)
  } else edit(action, true)
}
// 回图不属于编辑命令，已存在的撤销快照也要能看到新的候选。
export function receive(page: string, id: string, take: Take) {
  if (!active || opening || incoming) throw Error('工程正在切换')
  const slot = getPanel(withLocal(active.snapshot, draft, page).book.pages[0], id)
  if (!slot) throw Error('画格已移除')
  const add = (before: Art): Art =>
    before.selected
      ? { selected: before.selected, candidates: [take, ...before.candidates] }
      : { selected: take, candidates: [] }
  function amend(e: Edit): Edit {
    if (e.field === 'art' && e.id === id) return { ...e, value: add(e.value) }
    if (e.field === 'page') {
      const old = getPanel(e.value, id)
      if (old)
        return pageEdit(withDraft(e.value, [{ field: 'art', id, page, value: add(art(old)) }]))
    }
    return e
  }
  const h = history.get(page)
  if (h)
    for (const step of [...h.past, ...h.future]) {
      step.before = amend(step.before)
      step.after = amend(step.after)
    }
  edit({ field: 'art', page, id, value: add(art(slot)) }, true)
}
export function edit(e: Edit, replay = false) {
  if (!active || opening || incoming) return
  const value = read(withLocal(active.snapshot, draft, e.page), e)
  if (value === undefined || JSON.stringify(value) === JSON.stringify(e.value)) return
  if (!replay) {
    const stack = e.field === 'mask' ? masks : history
    const h = stack.get(e.page) ?? { past: [], future: [] }
    stack.set(e.page, h)
    const last = h.past.at(-1),
      time = Date.now()
    if (
      last &&
      same(last.after, e) &&
      last.time &&
      (dragging ||
        (e.field !== 'mask' &&
          e.field !== 'art' &&
          e.field !== 'page' &&
          e.field !== 'anchors' &&
          e.field !== 'artist' &&
          time - last.time < 650))
    ) {
      last.after = e
      last.time = time
    } else h.past.push({ before: { ...e, value } as Edit, after: e, time })
    h.future = []
  }
  draft = change(active.snapshot, draft, e)
  notice = ''
  if (!draft.length) failure = ''
  emit()
}

function accept(snapshot: Snapshot, local: Draft) {
  if (!active) return
  for (const [id, h] of masks) {
    const step = h.past.at(-1) ?? h.future.at(-1)
    if (
      step &&
      serialized(read(active.snapshot, step.after)) !== serialized(read(snapshot, step.after))
    )
      masks.delete(id)
  }
  for (const [id, h] of history) {
    if (
      [...h.past, ...h.future].some((step) => step.after.field === 'page') &&
      serialized(active.snapshot.book.pages.find((p) => p.id === id)) !==
        serialized(snapshot.book.pages.find((p) => p.id === id))
    ) {
      history.delete(id)
      continue
    }
    const safe = (step: Step) =>
      serialized(read(active!.snapshot, step.after)) === serialized(read(snapshot, step.after))
    h.past = h.past.filter(safe)
    h.future = h.future.filter(safe)
  }
  active = { ...active, snapshot }
  draft = local.reduce((d, e) => change(snapshot, d, e), [] as Draft)
  incoming = undefined
  failure = ''
  onlineError = ''
  notice = '已同步外部更新'
  emit()
}
export function resolve(useMine: boolean) {
  if (!active || !incoming) return
  const clash = conflicts(active.snapshot, incoming, draft)
  const keep = draft.filter(
    (e) => !clash.includes(e) || (useMine && read(incoming!, e) !== undefined),
  )
  accept(incoming, keep)
}
export async function refresh() {
  if (!active || opening || busy || polling || dragging || composing || incoming) return
  const base = active
  polling = true
  try {
    const next = await invoke<Snapshot | null>('updates', {
      session: base.session,
      since: base.snapshot.revision,
    })
    if (active !== base || opening || busy || dragging || composing) return
    if (onlineError) {
      onlineError = ''
      emit()
    }
    if (next) {
      if (conflicts(base.snapshot, next, draft).length) {
        incoming = next
        emit()
      } else accept(next, draft)
    }
  } catch (e) {
    if (base === active) {
      onlineError = String(e)
      emit()
    }
  } finally {
    polling = false
  }
}

export async function save() {
  if (!active || busy || incoming || composing || dragging || opening) return false
  if (!draft.length) return true
  busy = true
  failure = ''
  emit()
  const { session, snapshot } = active
  const submitted = draft
  try {
    const receipt = await invoke<{ revision: number }>('submit', {
      session,
      patch: {
        base_revision: snapshot.revision,
        message: '工作台编辑',
        operations: operations(submitted),
      },
    })
    const next = {
      revision: receipt.revision,
      book: { ...snapshot.book, pages: snapshot.book.pages.map((p) => withDraft(p, submitted)) },
    }
    // 写入期间允许继续输入。包含刚才撤回到原值的字段。
    const latest = draft
    draft = []
    const edits = [...submitted, ...latest]
    const entire = new Set(edits.filter((e) => e.field === 'page').map((e) => e.page))
    for (const id of entire)
      draft = change(next, draft, pageEdit(withLocal(snapshot, latest, id).book.pages[0]))
    for (const e of edits) {
      if (entire.has(e.page)) continue
      const value = read(withLocal(snapshot, latest, e.page), e)
      draft = change(next, draft, { ...e, value } as Edit)
    }
    active = { ...active, snapshot: next }
    dirtyTime = 0
    notice = ''
    return !draft.length
  } catch (e) {
    failure = String(e)
    return false
  } finally {
    busy = false
    emit()
    if (failure) await refresh()
  }
}
function withLocal(s: Snapshot, d: Draft, id: string): Snapshot {
  const page = s.book.pages.find((p) => p.id === id)!
  return { ...s, book: { ...s.book, pages: [withDraft(page, d)] } }
}

export function layout(page: Page) {
  edit(pageEdit(page))
}
export async function arrange(op: object, pages: Page[]) {
  if (!active || busy || opening || incoming || dragging || composing) return false
  const { session, snapshot } = active
  busy = true
  opening = true
  emit()
  try {
    const { revision } = await invoke<{ revision: number }>('submit', {
      session,
      patch: {
        base_revision: snapshot.revision,
        message: '调整页面',
        operations: [...operations(draft), op],
      },
    })
    active = { ...active, snapshot: { revision, book: { ...snapshot.book, pages } } }
    draft = []
    failure = ''
    notice = ''
    return true
  } catch (e) {
    failure = String(e)
    return false
  } finally {
    busy = false
    opening = false
    emit()
    void refresh()
  }
}
export async function leave() {
  if (!active || opening || busy || incoming || !(await save()) || draft.length || !active) return
  opening = true
  emit()
  try {
    await invoke('close_project', { session: active.session })
    active = undefined
    history.clear()
    masks.clear()
    failure = onlineError = notice = ''
  } catch (e) {
    failure = String(e)
  } finally {
    opening = false
    emit()
  }
}

export async function open(startup = false, title?: string, recent?: string) {
  if (opening || busy || incoming) return
  if (draft.length && !(await save())) return
  opening = true
  failure = ''
  emit()
  try {
    const result = await invoke<Opened | null>(title ? 'create_project' : 'open_project', {
      startup,
      recent,
      title,
    })
    if (result) {
      masks.clear()
      history.clear()
      active = result
      draft = []
      incoming = undefined
      onlineError = ''
      notice = ''
    }
  } catch (e) {
    failure = String(e)
  } finally {
    opening = false
    emit()
  }
}
export function saveInterval() {
  const delay = JSON.parse(localStorage.getItem('ui6') ?? '{}').delay
  return !delay || delay === 950 ? 300000 : delay
}
export function start() {
  void open(true)
  return window.setInterval(() => {
    if (
      draft.length &&
      !failure &&
      Date.now() - dirtyTime >= saveInterval()
    )
      void save()
    else void refresh()
  }, 700)
}

export async function checkpoint(session: number, base: number, source: number, message: string) {
  if (!active || opening || busy || incoming || draft.length || active.session !== session)
    throw Error('工程正忙')
  opening = true
  emit()
  try {
    const snapshot = await invoke<Snapshot>('checkpoint', { session, base, source, message })
    if (base !== source) {
      masks.clear()
      history.clear()
    }
    active = { ...active, snapshot }
    notice = message
  } finally {
    opening = false
    emit()
  }
}
