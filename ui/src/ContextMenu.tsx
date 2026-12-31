import { stack, place, top } from './layers'
import { useEffect, useRef, useState } from 'react'
import {
  Copy,
  Trash2,
  ChevronUp,
  ChevronDown,
  Lock,
  Unlock,
  RotateCcw,
  Images,
  Eye,
  EyeOff,
  MessageCircle,
  Type,
  ArrowUpToLine,
  ArrowDownToLine,
} from 'lucide-react'
import * as project from './project'
import { fire } from './Commands'
import { newPage, style, uid } from './layout'
import type { Page } from './model'
import { generating } from './Generator'
import { addBubble } from './Controls'

type Target = { x: number; y: number; object?: string; page?: string }
export function ContextMenu({
  p,
  pages,
  pick,
  go,
  view,
}: {
  p: Page
  pages: Page[]
  pick: (id: string) => void
  go: (p: Page) => void
  view: (id: string) => void
}) {
  const [target, show] = useState<Target>()
  const [rename, setName] = useState<Page>()
  const menu = useRef<HTMLDivElement>(null)
  useEffect(() => {
    function open(e: MouseEvent) {
      const el = e.target as Element
      if (el.closest('textarea,input,select,.veil') || document.querySelector('.veil')) return
      const page = el.closest<HTMLElement>('[data-page]')?.dataset.page
      const object = el.closest<HTMLElement>('[data-object]')?.dataset.object
      if (!page && !el.closest('main:not(.painting,.preview) .board') && !object) return
      e.preventDefault()
      if (object) pick(object)
      show({ page, object, x: e.clientX, y: e.clientY })
    }
    function dismiss(e: Event) {
      if (!(e.target instanceof Node) || !menu.current?.contains(e.target)) show(undefined)
    }
    function key(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.stopPropagation()
        show(undefined)
      }
    }
    document.addEventListener('contextmenu', open)
    document.addEventListener('pointerdown', dismiss)
    window.addEventListener('blur', dismiss)
    if (target) window.addEventListener('keydown', key, true)
    return () => {
      document.removeEventListener('contextmenu', open)
      document.removeEventListener('pointerdown', dismiss)
      window.removeEventListener('blur', dismiss)
      window.removeEventListener('keydown', key, true)
    }
  })
  if (rename)
    return (
      <div className="veil">
        <article className="publish">
          <form
            onSubmit={(e) => {
              e.preventDefault()
              const title = String(new FormData(e.currentTarget).get('title')).trim()
              const latest = pages.find((t) => t.id === rename.id)
              if (latest && title) project.layout({ ...latest, title })
              setName(undefined)
            }}
          >
            <h3>重命名页面</h3>
            <input
              name="title"
              required
              autoFocus
              defaultValue={rename.title}
              onFocus={(e) => e.target.select()}
            />
            <button type="button" onClick={() => setName(undefined)}>
              取消
            </button>
            <button className="save">确定</button>
          </form>
        </article>
      </div>
    )
  if (!target) return null
  const i = pages.findIndex((t) => t.id === target.page)
  const page = pages[i]
  const b = p.bubbles.find((t) => t.id === target.object)
  const f = p.panels.find((t) => t.id === target.object)
  const which = b ? 'bubbles' : 'panels'
  const list = stack(p)
  const j = list.indexOf(target.object ?? '')
  function order(n: number) {
    project.layout(place(p, list[j], n))
  }
  function copy() {
    const id = uid()
    if (f) {
      const [x, y, w, h] = f.rect
      project.layout(
        top(
          {
            ...p,
            panels: [
              ...p.panels,
              {
                ...f,
                id,
                candidates: [],
                rect: [
                  Math.max(0, Math.min(1 - w, x + (x + w + 0.03 <= 1 ? 0.03 : -0.03))),
                  Math.max(0, Math.min(1 - h, y + (y + h + 0.03 <= 1 ? 0.03 : -0.03))),
                  w,
                  h,
                ],
              },
            ],
          },
          id,
        ),
      )
    }
    if (b)
      project.layout({
        ...p,
        bubbles: [...p.bubbles, { ...b, id, center: [0.5, 0.5], tail: [0.64, 0.63] }],
      })
    pick(id)
  }
  function remove() {
    project.layout({ ...p, [which]: p[which].filter((t) => t.id !== target?.object) })
    pick('')
  }
  async function insert(n: number) {
    const item = { ...newPage(page), artist: page.artist }
    const next = pages.slice()
    next.splice(n, 0, item)
    if (await project.arrange({ op: 'insert_page', page: item, before: pages[n]?.id }, next))
      go(item)
  }
  function plan(page: string, id?: string) {
    window.dispatchEvent(new CustomEvent('generate-plan', { detail: { page, id } }))
  }
  async function duplicate() {
    const q = { ...page, id: uid(), review: undefined, title: page.title + ' 副本' }
    const next = pages.slice()
    next.splice(i + 1, 0, q)
    if (await project.arrange({ op: 'insert_page', page: q, before: pages[i + 1]?.id }, next)) go(q)
  }
  async function deletePage() {
    if (generating() || !confirm('移除「' + page.title + '」？')) return
    const next = pages.filter((t) => t !== page)
    if (
      (await project.arrange({ op: 'remove_page', page_id: page.id }, next)) &&
      p.id === page.id &&
      next.length
    )
      go(next[Math.min(next.length - 1, i)])
  }
  function change(patch: Partial<NonNullable<typeof b>>) {
    project.layout({ ...p, bubbles: p.bubbles.map((t) => (t === b ? { ...t, ...patch } : t)) })
  }
  return (
    <div
      className="context"
      role="menu"
      ref={menu}
      style={{
        left: Math.min(target.x, innerWidth - 192),
        top: Math.max(6, Math.min(target.y, innerHeight - 410)),
      }}
      onClick={() => show(undefined)}
    >
      {page ? (
        <>
          <button onClick={() => insert(i)}>在前面插页</button>
          <button onClick={() => insert(i + 1)}>在后面新建一页</button>
          <button onClick={() => setName(page)}>重命名</button>
          <button
            onClick={() => window.dispatchEvent(new CustomEvent('publish', { detail: page.id }))}
          >
            导出此页
          </button>
          <button onClick={() => plan(page.id)} disabled={!page.whole && !page.panels.length}>
            重新生成此页
          </button>
          <button onClick={() => view(page.id)}>
            <Images />
            在看图器中打开
          </button>
          <button onClick={duplicate}>
            <Copy />
            复制页面
          </button>
          <button className="danger" disabled={generating()} onClick={deletePage}>
            <Trash2 />
            删除页面
          </button>
        </>
      ) : b || f ? (
        <>
          {f && (
            <>
              <button onClick={() => plan(p.id, p.whole ? p.full?.id : f.id)}>重抽</button>
              <button onClick={() => fire('replace')}>替换图片</button>
              <button onClick={() => fire('pasteFrame')}>粘贴到画格</button>
              <button disabled={!(p.whole ? p.full : f)?.image} onClick={() => fire('copyImage')}>
                复制原图
              </button>
            </>
          )}
          <button onClick={copy}>
            <Copy />
            复制{b?.sticker ? '贴图' : b?.style?.shape === 'text' ? '文字' : b ? '气泡' : '画格'}
          </button>
          <button disabled={j === list.length - 1} onClick={() => order(j + 1)}>
            <ChevronUp />
            上移一层
          </button>
          <button disabled={!j} onClick={() => order(j - 1)}>
            <ChevronDown />
            下移一层
          </button>
          <button disabled={j === list.length - 1} onClick={() => order(list.length - 1)}>
            <ArrowUpToLine />
            置顶
          </button>
          <button disabled={!j} onClick={() => order(0)}>
            <ArrowDownToLine />
            置底
          </button>
          {b && (
            <>
              <button onClick={() => change({ locked: !b.locked })}>
                {b.locked ? <Unlock /> : <Lock />}
                {b.locked ? '解锁' : '锁定位置'}
              </button>
              <button onClick={() => change({ hidden: !b.hidden })}>
                {b.hidden ? <Eye /> : <EyeOff />}
                {b.hidden ? '显示' : '隐藏'}
              </button>
              <button onClick={() => change({ style: { ...style(b, p), rotation: 0 } })}>
                <RotateCcw />
                旋转归零
              </button>
            </>
          )}
          <button className="danger" disabled={b?.locked} onClick={remove}>
            <Trash2 />
            删除
          </button>
        </>
      ) : (
        <>
          <button onClick={() => addBubble({ p, pick })}>
            <MessageCircle />
            添加气泡
          </button>
          <button onClick={() => addBubble({ p, pick }, true)}>
            <Type />
            添加文字
          </button>
          <button onClick={() => view(p.id)}>
            <Images />
            在看图器中打开
          </button>
        </>
      )}
    </div>
  )
}
