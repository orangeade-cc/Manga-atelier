import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { X, History, BookImage } from 'lucide-react'
import { type Opened, type Page, type Take, type Bubble, type Point, targets } from './model'
import { newPage, uid, style } from './layout'
import * as project from './project'
import { generating } from './Generator'
import { Illustration } from './Paper'

type Version = { revision: number; message: string; created_utc: string }
export function Versions({ doc }: { doc: Opened }) {
  const [list, versions] = useState<Version[] | null>(null),
    [notes, keep] = useState(false),
    [name, rename] = useState(''),
    [message, set] = useState(''),
    [busy, lock] = useState(false)
  const session = doc.session
  async function task(action: (revision: number) => Promise<void>) {
    if (busy) return
    set('')
    lock(true)
    try {
      if (generating()) throw Error('请先等待生成队列完成')
      if (!(await project.save())) throw Error('请等待保存完成或处理外部冲突')
      const active = project.view().active!
      if (active.session !== session) return
      await action(active.snapshot.revision)
    } catch (e) {
      set(String(e))
    } finally {
      lock(false)
    }
  }
  async function refresh() {
    versions(await invoke<Version[]>('history', { session }))
  }
  function checkpoint(source?: number) {
    if (source !== undefined && !confirm('将旧版本的整书内容恢复为新版本？当前版本依然保留。'))
      return
    void task(async (base) => {
      await project.checkpoint(
        session,
        base,
        source ?? base,
        source ? '恢复自 v' + source : '手动 · ' + name.trim(),
      )
      rename('')
      await refresh()
    })
  }
  return (
    <>
      <button
        title="版本与精简归档"
        onClick={() => {
          versions([])
          void task(refresh)
        }}
      >
        <History />
        版本
      </button>
      {list && (
        <div className="veil">
          <article className="publish">
            <h3>
              版本与精简归档
              <div className="grow" />
              <button disabled={busy} onClick={() => versions(null)}>
                <X />
              </button>
            </h3>
            <div className="line">
              <input value={name} placeholder="版本名" onChange={(e) => rename(e.target.value)} />
              <button disabled={!name.trim() || busy} onClick={() => checkpoint()}>
                保存版本
              </button>
            </div>
            <div className="taskList">
              {list.map((v) => (
                <div key={v.revision} className="line">
                  v{v.revision}　{v.message}
                  <div className="grow" />
                  <small>{new Date(v.created_utc.replace(' ', 'T') + 'Z').toLocaleString()}</small>
                  <button
                    disabled={busy || v.revision === doc.snapshot.revision}
                    onClick={() => checkpoint(v.revision)}
                  >
                    恢复
                  </button>
                </div>
              ))}
            </div>

            <label>
              <input type="checkbox" checked={notes} onChange={(e) => keep(e.target.checked)} />
              另存未采用候选的生成参数
            </label>
            <button
              className="save"
              disabled={busy}
              onClick={() =>
                task(async (revision) => {
                  const r = await invoke<{
                    files: number
                    removed: number
                    metadata: number
                  } | null>('archive', { session, revision, notes })
                  if (r)
                    set(
                      '已另存 ' +
                        r.files +
                        ' 个素材，省去 ' +
                        r.removed +
                        ' 张候选，保留 ' +
                        r.metadata +
                        ' 条候选参数。',
                    )
                })
              }
            >
              精简另存
            </button>
            <p>{message}</p>
          </article>
        </div>
      )}
    </>
  )
}

export function Extras({
  pages,
  go,
  session,
}: {
  pages: Page[]
  go: (p: Page) => void
  session: number
}) {
  const [open, toggle] = useState(false)
  const [source, choose] = useState<Take>()
  const [title, rename] = useState('')
  const images = pages.flatMap((p, i) =>
    targets(p).flatMap((f) =>
      f.image
        ? [
            {
              i,
              take: { image: f.image, crop: f.crop, framing: f.framing, generation: f.generation },
            },
            ...(f.candidates ?? []).map((take) => ({ i, take })),
          ]
        : [],
    ),
  )
  async function insert(kind: string) {
    const p = newPage(pages[0])
    p.title = kind
    const line = (text: string, y: number, size: number, color = '#1e2739') => {
      const center: Point = [0.5, y]
      const b: Bubble = { id: uid(), text, center, tail: center }
      b.style = {
        ...style(b, p),
        horizontal: true,
        shape: 'text',
        size: Math.round(Math.max(6, Math.min(512, (p.width * size) / 832))),
        color,
      }
      p.bubbles.push(b)
    }
    let i = 0
    if (kind === '封面' && source) {
      p.panels = [
        {
          id: uid(),
          rect: [0, 0, 1, 1],
          prompt: '',
          negative: '',
          border: 0,
          ...source,
          framing: undefined,
        },
      ]
      line(title || '作品标题', 0.16, 76, '#ffffff')
      line('第 01 话', 0.9, 32, '#ffffff')
    } else if (kind === '警告') {
      i = pages[0]?.title === '封面' ? 1 : 0
      line('阅前提示', 0.28, 55, '#9f3639')
      line('本作含敏感内容。\n请酌情阅读。', 0.5, 32)
    } else {
      i = pages.length
      line('感谢阅读', 0.34, 60)
      line('关注作者\n获取下期更新', 0.6, 34, '#315fda')
    }
    const next = pages.slice()
    next.splice(i, 0, p)
    if (await project.arrange({ op: 'insert_page', page: p, before: pages[i]?.id }, next)) {
      toggle(false)
      go(p)
    }
  }
  return (
    <>
      <button
        onClick={() => {
          toggle(true)
          choose(undefined)
        }}
      >
        <BookImage />
        附加页
      </button>
      {open && (
        <div className="veil">
          <article className="publish">
            <h3>
              封面与附加页
              <div className="grow" />
              <button onClick={() => toggle(false)}>
                <X />
              </button>
            </h3>

            <div className="coverGrid">
              {images.map(({ i, take }, index) => (
                <button
                  key={index}
                  className={
                    source?.image === take.image &&
                    JSON.stringify(source.crop) === JSON.stringify(take.crop)
                      ? 'active'
                      : ''
                  }
                  onClick={() => choose(take)}
                >
                  <Illustration session={session} name={take.image} crop={take.crop} />
                  <small>P{i + 1}</small>
                </button>
              ))}
            </div>
            <div className="line">
              <input
                value={title}
                onChange={(e) => rename(e.target.value)}
                placeholder="封面标题"
              />
              <button className="save" disabled={!source} onClick={() => insert('封面')}>
                插到首页
              </button>
            </div>
            <button onClick={() => insert('警告')}>添加警告页</button>
            <button onClick={() => insert('篇末关注')}>添加篇末关注页</button>
          </article>
        </div>
      )}
    </>
  )
}
