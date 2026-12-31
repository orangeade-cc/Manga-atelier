import { useState, type CSSProperties } from 'react'
import {
  Check,
  Minus,
  Search,
  ChevronDown,
  ChevronUp,
  Grid2X2,
  Layers,
  Images,
  LoaderCircle,
  CheckCircle2,
  CircleAlert,
  Clock3,
  X,
  ArrowUpRight,
  Ban,
  Inbox,
  RefreshCw,
  Play,
} from 'lucide-react'
import { type Job, estimatedCost, freeIssue, validate } from './generation'
import { type Page, target } from './model'
import { Thumbnail } from './Thumbnail'
import { Illustration } from './Paper'

import type { PlanKind } from './generation'
const number = (i: number) => String(i + 1).padStart(2, '0')
type BatchProps = {
  session: number
  pages: Page[]
  batch: Job[]
  checked: Set<Job>
  check: (s: Set<Job>) => void
  current: string
  kind: PlanKind
  freeOnly: boolean
  account?: { subscribed?: boolean; opus: boolean; remaining: number | null }
  cost: number
  blocked: boolean
  start: () => void
  error: string
  guideImage: (j: Job) => string
  refresh: () => void
  syncing: boolean
  channel: string
  extra: boolean
}
function inRange(query: string, i: number) {
  return query.split(/[,，]/).some((part) => {
    const [a, b] = part.trim().split('-').map(Number)
    return i >= a && i <= (b ?? a)
  })
}
export default function BatchView({
  pages,
  session,
  batch,
  checked,
  check,
  current,
  kind,
  freeOnly,
  account,
  cost,
  blocked,
  start,
  error,
  guideImage,
  refresh,
  syncing,
  channel,
  extra,
}: BatchProps) {
  const [query, search] = useState(''),
    [tile, size] = useState(162),
    [expanded, expand] = useState<Set<string>>(new Set())
  const compact = kind === 'manual' || kind === 'page'
  const groups = pages
    .map((page, i) => ({ page, i, items: batch.filter((j) => j.page === page.id) }))
    .filter((g) => g.items.length)
  const few = groups.length <= 4 && !compact
  const solo = groups.length === 1
  const visible = groups.filter(
    ({ page, i }) =>
      !query.trim() ||
      inRange(query, i + 1) ||
      page.title.toLowerCase().includes(query.trim().toLowerCase()),
  )
  const shown = visible.flatMap((g) => g.items)
  const selected = batch.filter((j) => checked.has(j))
  const count = new Set(selected.map((t) => t.page)).size
  const invalid = selected.map(validate).find(Boolean)
  function toggle(items: Job[]) {
    const next = new Set(checked),
      on = !items.every((t) => checked.has(t))
    items.forEach((t) => (on ? next.add(t) : next.delete(t)))
    check(next)
  }
  const issue = (j: Job) => validate(j) || (freeOnly && freeIssue(j, account)) || ''
  const format = (j: Job) =>
    issue(j) ||
    (freeOnly ? '免费' : estimatedCost(j, !!account?.opus, account?.subscribed) + ' Anlas')
  const note = invalid || selected.map(issue).find(Boolean) || error
  return (
    <>
      {!compact && groups.length > 0 && (
        <div className="batchTools">
          {!solo && (
            <label className="find9">
              <Search />
              <input
                value={query}
                onChange={(e) => search(e.target.value)}
                placeholder="标题或页码 1-4,7"
              />
            </label>
          )}
          <div className="seg9">
            <button onClick={() => check(new Set(shown))}>{query ? '选中结果' : '全选'}</button>
            <button
              disabled={!batch.some((j) => j.page === current)}
              onClick={() => check(new Set(batch.filter((j) => j.page === current)))}
            >
              本页
            </button>
            <button
              onClick={() =>
                check(new Set(shown.filter((j) => !freeIssue(j, account) && !validate(j))))
              }
            >
              仅免费
            </button>
            <button onClick={() => check(new Set())}>清空</button>
          </div>
          <div className="grow" />
          {!solo && (
            <>
              <Grid2X2 />
              <input
                type="range"
                min={124}
                max={260}
                value={tile}
                onChange={(e) => size(+e.target.value)}
                aria-label="预览尺寸"
              />
            </>
          )}
        </div>
      )}
      <div
        className={'scroll batchGrid ' + (compact || solo ? 'compact9' : '') + (few ? ' few9' : '')}
        style={
          {
            '--thumb': (few ? Math.max(140, tile) : tile) + 'px',
            '--pages': groups.length,
          } as CSSProperties
        }
      >
        {!visible.length && (
          <div className="empty9">
            <Inbox />
            {!batch.length
              ? kind === 'empty'
                ? '全书画格均已有图或已在队列中'
                : '暂无生成目标'
              : '未找到页面'}
          </div>
        )}
        {visible.map(({ page, i, items }) => {
          const n = items.filter((t) => checked.has(t)).length
          const all = n === items.length
          const hasIssues = items.some(issue)
          const detail = expanded.has(page.id) || compact || solo
          const multi = items.length > 1
          return (
            <div key={page.id} className={'pick9 ' + (n ? 'picked9' : '')}>
              <button
                className="pageShot"
                onClick={() => toggle(items)}
                aria-pressed={all ? 'true' : n ? 'mixed' : 'false'}
                title={page.title}
              >
                <Thumbnail page={page} session={session} />
                {!page.whole &&
                  items.map((job, k) => {
                    const f = target(page, job.id)
                    if (!f || (!detail && f.image)) return null
                    const [x, y, w, h] = f.rect
                    return (
                      <span
                        key={k}
                        onClick={
                          detail && multi && kind !== 'manual'
                            ? (e) => {
                                e.stopPropagation()
                                toggle([job])
                              }
                            : undefined
                        }
                        data-toggle={detail && multi && kind !== 'manual'}
                        className={'region9 ' + (checked.has(job) ? 'on' : '')}
                        style={{
                          left: x * 100 + '%',
                          top: y * 100 + '%',
                          width: w * 100 + '%',
                          height: h * 100 + '%',
                        }}
                      >
                        {!f.image && <Images />}
                        {detail && <b>{page.panels.indexOf(f) + 1}</b>}
                      </span>
                    )
                  })}
                <span className="check9">{all ? <Check /> : n ? <Minus /> : null}</span>
              </button>
              <div className="pickInfo">
                <button className="pickName" onClick={() => toggle(items)}>
                  <small>P{number(i)}</small>
                  <b>{page.title}</b>
                </button>
                <button
                  className={'pickCount ' + (hasIssues ? 'amber9' : '')}
                  onClick={() => {
                    const next = new Set(expanded)
                    if (next.has(page.id)) next.delete(page.id)
                    else next.add(page.id)
                    expand(next)
                  }}
                  disabled={compact || solo}
                  aria-expanded={detail}
                >
                  {page.whole
                    ? 'AI 整页'
                    : kind === 'empty'
                      ? '待补 ' + items.length + ' 格'
                      : kind === 'manual'
                        ? items.length + ' 张'
                        : n + ' / ' + items.length + ' 格'}
                  <span>{!multi ? format(items[0]) : hasIssues ? '检查费用' : ''}</span>
                  {!compact && !solo && (detail ? <ChevronUp /> : <ChevronDown />)}
                </button>
                {detail && (
                  <div className="parts9">
                    {items.map((j, k) => {
                      const f = target(page, j.id)
                      return (
                        <button
                          key={k}
                          className={checked.has(j) ? 'partOn' : ''}
                          onClick={() => toggle([j])}
                          aria-pressed={checked.has(j)}
                          title={j.label}
                        >
                          <span className="partImg">
                            {j.guide ? (
                              <img src={'data:image/png;base64,' + guideImage(j)} alt="构图引导" />
                            ) : f?.image ? (
                              <Illustration session={session} name={f.image} crop={f.crop} mini />
                            ) : (
                              <Images />
                            )}
                          </span>
                          <span>
                            <b>
                              {kind === 'manual' && multi
                                ? '第 ' + (k + 1) + ' 张'
                                : page.whole
                                  ? '整页'
                                  : '格 ' + (f ? page.panels.indexOf(f) + 1 : k + 1)}
                            </b>
                            <small>
                              {j.spec.width} × {j.spec.height}
                            </small>
                            <small className={issue(j) ? 'amber9' : ''}>{format(j)}</small>
                          </span>
                          <span className="check9">{checked.has(j) && <Check />}</span>
                        </button>
                      )
                    })}
                  </div>
                )}
              </div>
            </div>
          )
        })}
      </div>
      <div className="batchSummary">
        <div>
          <strong>
            {compact ? selected.length + ' 张' : count + ' 页 · ' + selected.length + ' 张'}
          </strong>
          <small className={note ? 'amber9' : ''}>
            {note ||
              [channel, extra ? '双渠道' : '', freeOnly ? '仅免费' : '预计 ' + cost + ' Anlas']
                .filter(Boolean)
                .join(' · ')}
          </small>
        </div>
        {freeOnly && !(account?.subscribed ?? account?.opus) && (
          <button disabled={syncing} onClick={refresh}>
            <RefreshCw />
            刷新额度
          </button>
        )}
        <button
          className="save"
          disabled={blocked || !selected.length || !!invalid}
          onClick={start}
        >
          <Play />
          {blocked
            ? '待确认费用'
            : '生成 ' + selected.length + ' 张 · ' + (freeOnly ? '免费' : cost + ' Anlas')}
        </button>
      </div>
    </>
  )
}

const states = ['全部', '进行中', '完成', '失败', '取消']
export function QueueView({
  all,
  pages,
  session,
  emit,
  jump,
}: {
  all: Job[]
  pages: Page[]
  session: number
  emit: () => void
  jump: (page: Page, id: string) => void
}) {
  const [filter, select] = useState(0)
  const active = (t: Job) => t.status === '生成中' || t.status === '等待'
  const match = (t: Job, i: number) => !i || (i === 1 ? active(t) : t.status === states[i])
  const list = all
    .filter((t) => match(t, filter))
    .reverse()
    .sort((a, b) => Number(active(b)) - Number(active(a)))
  const waiting = all.filter((t) => t.status === '等待')
  return (
    <>
      <div className="batchTools">
        <div className="seg9">
          {states.map((s, i) => (
            <button key={s} className={i === filter ? 'active' : ''} onClick={() => select(i)}>
              {s} <small>{all.filter((t) => match(t, i)).length}</small>
            </button>
          ))}
        </div>
      </div>
      <div className="scroll queueRows">
        {!list.length && (
          <div className="empty9">
            <Layers />
            暂无任务
          </div>
        )}
        {list.map((job, i) => {
          const n = pages.findIndex((p) => p.id === job.page),
            page = pages[n]
          const f = page && target(page, job.id),
            img = job.image || f?.image
          const Icon = {
            完成: CheckCircle2,
            等待: Clock3,
            生成中: LoaderCircle,
            失败: CircleAlert,
            取消: Ban,
          }[job.status]
          return (
            <div key={all.indexOf(job)} className="task9" data-state={job.status}>
              <button
                className="taskJump"
                disabled={!f}
                title="定位画格"
                onClick={() => jump(page, job.id)}
              >
                <span className="taskPic">
                  {img ? (
                    <Illustration
                      name={img}
                      crop={job.image ? undefined : f?.crop}
                      mini
                      session={session}
                    />
                  ) : (
                    <Images />
                  )}
                </span>
                <span className="taskText">
                  <b>
                    {page && <small>P{number(n)}</small>}
                    {job.label}
                  </b>
                  <small>
                    {job.spec.width} × {job.spec.height}　·　{job.spec.steps} 步　·　Seed{' '}
                    {job.spec.seed}
                    {job.lane ? ' · 第二渠道' : ''}
                  </small>
                  {job.error && <small className="amber9">{job.error}</small>}
                </span>
              </button>
              <span className="state9">
                <Icon className={job.status === '生成中' ? 'spinning' : ''} />
                {job.status}
              </span>
              {job.status === '等待' ? (
                <button
                  title="取消任务"
                  onClick={() => {
                    job.status = '取消'
                    emit()
                  }}
                >
                  <X />
                </button>
              ) : (
                <button disabled={!f} title="定位画格" onClick={() => jump(page, job.id)}>
                  <ArrowUpRight />
                </button>
              )}
            </div>
          )
        })}
      </div>
      {!!waiting.length && (
        <div className="batchSummary">
          <strong>等待 {waiting.length} 张</strong>
          <button
            className="danger"
            onClick={() => {
              waiting.forEach((t) => (t.status = '取消'))
              emit()
            }}
          >
            停止后续任务
          </button>
        </div>
      )}
    </>
  )
}
