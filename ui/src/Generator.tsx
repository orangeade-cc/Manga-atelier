import { ModelSelect, ModelSync } from './ArtistOptions'
import { modelNames, medium } from './generation'
import { useNavigation, SystemSide, SystemHeading, channels } from './SystemSide'
import { planNames, type PlanKind } from './generation'
import { lazy, Suspense } from 'react'
const BatchView = lazy(() => import('./BatchView'))
const QueueView = lazy(() => import('./BatchView').then((m) => ({ default: m.QueueView })))
import { FloatBar } from './FloatBar'
import { Layers3, ListOrdered } from 'lucide-react'
import { createPortal } from 'react-dom'
import { RefreshCw, CircleCheck, CircleAlert, LoaderCircle } from 'lucide-react'
import './quota.css'
import { Slider } from './Slider'
import { useRef, useState, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  FolderOpen,
  History,
  Layers,
  ListFilter,
  SlidersHorizontal,
  ListChecks,
  X,
  Play,
  ImagePlus,
} from 'lucide-react'
import {
  buildJob,
  estimatedCost,
  freeIssue,
  defaults,
  high,
  run,
  payload,
  validate,
  type Job,
  type Settings,
} from './generation'
import { selectPreciseReferenceBucket } from './buckets.mjs'
import { target, targets, withDraft, type Page, type Panel, type Take } from './model'
import * as project from './project'
import { Illustration } from './Paper'

const guides = new WeakMap<Job, string>()
function guideImage(job: Job) {
  const cached = guides.get(job)
  if (cached) return cached
  const { width, height } = job.spec
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = height
  const ctx = canvas.getContext('2d')!
  ctx.fillStyle = 'white'
  ctx.fillRect(0, 0, width, height)
  for (const f of job.guide!.panels) {
    const [x, y, w, h] = f.rect
    ctx.beginPath()
    for (const [u, v] of f.polygon?.length
      ? f.polygon
      : [
          [0, 0],
          [1, 0],
          [1, 1],
          [0, 1],
        ])
      ctx.lineTo((x + w * u) * width, (y + h * v) * height)
    ctx.closePath()
    ctx.fillStyle = '#c4c6cb'
    ctx.fill()
    if (f.border !== 0) {
      ctx.strokeStyle = '#15161a'
      ctx.lineWidth = f.border ?? 3
      ctx.stroke()
    }
  }
  const data = canvas.toDataURL('image/png').split(',')[1]
  guides.set(job, data)
  return data
}
type Ticket = { id: number; revision: number; page: string; panel: string }
type Subscription = {
  subscribed?: boolean
  opus: boolean
  remaining: number | null
  balance: number | null
  wallet: boolean
  capacity?: number
}
let running = false
export const generating = () => running
type Gateway = { name: string; address: string }
function validGateway(address: string) {
  try {
    const u = new URL(address)
    return (
      !u.username &&
      !u.password &&
      !u.search &&
      !u.hash &&
      (u.protocol === 'https:' ||
        (u.protocol === 'http:' && ['localhost', '127.0.0.1', '[::1]'].includes(u.hostname)))
    )
  } catch {
    return false
  }
}
const keys = { official: '', gateway: '' }
let pageModel: string | undefined
export async function completeNai(query: string) {
  const route = localStorage.getItem('route') === 'official' ? 'official' : 'gateway'
  const gateway = route === 'gateway' ? localStorage.getItem('gateway') : null
  if (route === 'gateway' && !gateway) return []
  const model = pageModel ?? JSON.parse(localStorage.getItem('nai-settings') ?? '{}').model ?? high
  return invoke<string[]>('suggest_nai', {
    gateway,
    key: keys[route],
    model,
    query,
  })
}
async function reference(session: number, name: string, model: string) {
  const bytes = await invoke<ArrayBuffer>('image_bytes', { session, name })
  const image = await createImageBitmap(new Blob([bytes]))
  try {
    const b = selectPreciseReferenceBucket(image.width, image.height)
    const canvas = document.createElement('canvas')
    if (model.startsWith('nai-diffusion-4-5-')) {
      const ratio = image.width / image.height
      const [w, h] =
        ratio < Math.sqrt(2 / 3)
          ? [1024, 1536]
          : ratio > Math.sqrt(3 / 2)
            ? [1536, 1024]
            : [1472, 1472]
      canvas.width = w
      canvas.height = h
      const ctx = canvas.getContext('2d')!
      ctx.fillRect(0, 0, w, h)
      const scale = Math.min(w / image.width, h / image.height)
      ctx.drawImage(
        image,
        (w - image.width * scale) / 2,
        (h - image.height * scale) / 2,
        image.width * scale,
        image.height * scale,
      )
    } else {
      canvas.width = b.width
      canvas.height = b.height
      canvas.getContext('2d')!.drawImage(image, -b.left, -b.top, b.resizeWidth, b.resizeHeight)
    }
    const data = canvas.toDataURL('image/png').split(',')[1]
    if (!data) throw Error('参考图转换失败')
    const key = Array.from(crypto.getRandomValues(new Uint8Array(32)), (n) =>
      n.toString(16).padStart(2, '0'),
    ).join('')
    return { data, key }
  } finally {
    image.close()
  }
}
type Props = {
  showMedia: () => void
  session: number
  p: Page
  pages: Page[]
  f?: Panel
  take?: Take
  status: (map: Map<string, string>) => void
  locate: (page: Page, id: string) => void
}
export function Generator({ showMedia, session, p, pages, f, take, locate, status }: Props) {
  useEffect(() => {
    pageModel = p.artist?.params?.model
    return () => {
      pageModel = undefined
    }
  }, [p.artist?.params?.model])
  const jobs = useRef<Job[]>([])
  const [, render] = useState(0)
  const [dialog, open] = useState('')
  const [s, settings] = useState<Settings>(() => ({
    ...defaults,
    ...JSON.parse(localStorage.getItem('nai-settings') ?? '{}'),
  }))
  useEffect(() => {
    function sync() {
      settings((prev) => ({
        ...defaults,
        ...JSON.parse(localStorage.getItem('nai-settings') ?? '{}'),
        opus: prev.opus,
      }))
    }
    window.addEventListener('generation-preset', sync)
    return () => window.removeEventListener('generation-preset', sync)
  }, [])
  const [parallel, concurrency] = useState(1)
  const [extra, enableExtra] = useState(false)
  const [secondary, second] = useState(1)
  const [route, channel] = useState<'official' | 'gateway'>(() =>
    localStorage.getItem('route') === 'official' ? 'official' : 'gateway',
  )
  const other = route === 'official' ? 'gateway' : 'official'
  const [gateway, url] = useState(() => localStorage.getItem('gateway') ?? '')
  const [gateways, setGateways] = useState<Gateway[]>(() => {
    const list: Gateway[] = JSON.parse(localStorage.getItem('gateways') ?? '[]')
    if (validGateway(gateway) && !list.some((t) => t.address === gateway))
      list.push({ address: gateway, name: new URL(gateway).host })
    return list
  })
  const [gatewayName, rename] = useState(
    () => gateways.find((t) => t.address === gateway)?.name ?? '',
  )
  function persistGateways(list: Gateway[]) {
    localStorage.setItem('gateways', JSON.stringify(list))
    setGateways(list)
  }
  function saveGateway() {
    const address = gateway.trim()
    if (!validGateway(address)) return
    const name = gatewayName.trim() || new URL(address).host
    persistGateways([{ name, address }, ...gateways.filter((t) => t.address !== address)])
    rename(name)
  }
  function switchGateway(address: string, name: string) {
    resetAccount()
    remember(false)
    stamp('')
    keys.gateway = ''
    enableExtra(false)
    concurrency(1)
    url(address)
    rename(name)
    if (!localStorage.getItem('gateways')) persistGateways(gateways)
    if (validGateway(address)) localStorage.setItem('gateway', address)
    else localStorage.removeItem('gateway')
  }
  const [saved, remember] = useState(false)
  const origin = route === 'official' ? null : gateway.trim()
  const preference = 'auto:' + JSON.stringify([project.view().active?.dir, origin])
  async function vault(action: 'check' | 'save' | 'forget') {
    if (origin === '') return false
    return invoke<boolean>('credential', {
      action,
      gateway: origin,
      key: action === 'save' ? keys[route] : '',
    })
  }
  const [freeOnly, restrict] = useState(() => localStorage.getItem('free-only') !== 'no')
  const [lastSync, stamp] = useState('')
  const [syncing, sync] = useState(false)
  const [quotaError, quotaFail] = useState('')
  const requests = useRef(0)
  const [rail, setRail] = useState<HTMLElement | null>(null),
    [hud, setHud] = useState<HTMLElement | null>(null)
  const [now, clock] = useState(Date.now)
  const [dismissed, dismiss] = useState(false)
  const first = useRef(0)
  useEffect(() => {
    setRail(document.getElementById('quota-slot'))
    setHud(document.getElementById('run-slot'))
  }, [])
  useEffect(() => {
    let live = true
    remember(false)
    resetAccount()
    const timer = setTimeout(async () => {
      try {
        const exists = await vault('check')
        if (!live) return
        remember(exists)
        if (exists || keys[route]) {
          const data = await refreshAccount()
          if (
            live &&
            exists &&
            !keys[route] &&
            (data?.subscribed ?? data?.opus) &&
            localStorage.getItem(preference) === 'yes'
          )
            enableAuto(true)
        }
      } catch {
        if (live) quotaFail('凭据读取失败')
      }
    }, 350)
    return () => {
      live = false
      requests.current++
      clearTimeout(timer)
    }
  }, [preference])
  useEffect(() => {
    const timer = setInterval(() => {
      if (
        document.visibilityState === 'visible' &&
        !running &&
        !dialog &&
        !syncing &&
        (saved || keys[route])
      )
        void refreshAccount()
    }, 60000)
    return () => clearInterval(timer)
  }, [saved, route, gateway, dialog, syncing])
  const [savingKey, setSavingKey] = useState(false)
  async function storeCredential(action: 'save' | 'forget') {
    try {
      setSavingKey(true)
      const ok = await vault(action)
      if (ok && route === 'gateway') saveGateway()
      remember(ok)
      localStorage.removeItem(preference)
      enableAuto(false)
      if (!ok) {
        keys[route] = ''
        resetAccount()
      } else void refreshAccount()
      report(ok ? '已存入 Windows 凭据管理器' : '已移除本机凭据')
    } catch (e) {
      report(String(e))
    } finally {
      setSavingKey(false)
    }
  }
  const [account, accountData] = useState<Subscription>()
  const [auto, enableAuto] = useState(false)
  const [kind, setKind] = useState<PlanKind>('manual')
  const navigation = useNavigation(0)
  const gatewayTab = navigation.current
  const [inbox, notify] = useState<Ticket[]>([])
  const taking = useRef(false)
  const timerState = useRef({ read: async () => {} })
  function resetAccount() {
    requests.current++
    sync(false)
    quotaFail('')
    accountData(undefined)
    enableAuto(false)
    settings((prev) => ({ ...prev, opus: false }))
  }
  async function balance() {
    if (route === 'gateway' && !gateway.trim()) throw Error('网关地址为空')
    return invoke<Subscription>('subscription', {
      gateway: route === 'official' ? null : gateway.trim(),
      key: keys[route],
    })
  }
  async function refreshAccount() {
    const token = ++requests.current
    sync(true)
    try {
      const data = await balance()
      if (token !== requests.current) return data
      stamp(new Date().toLocaleTimeString())
      accountData(data)
      settings((prev) => ({ ...prev, opus: data.opus }))
      if (!(data.subscribed ?? data.opus)) enableAuto(false)
      quotaFail('')
      return data
    } catch (e) {
      if (token === requests.current) {
        resetAccount()
        quotaFail(String(e))
      }
    } finally {
      if (token === requests.current) sync(false)
    }
  }
  const [count, amount] = useState(1)
  const [batch, plan] = useState<Job[]>([])
  const [error, report] = useState('')
  const [checked, check] = useState<Set<Job>>(new Set())
  const input = useRef<HTMLInputElement>(null)
  function emit() {
    render((n) => n + 1)
    const map = new Map<string, string>()
    for (const task of jobs.current.slice(first.current)) {
      if (task.status === '取消') continue
      if (
        !map.has(task.page) ||
        map.get(task.page) === '完成' ||
        task.status === '生成中' ||
        (map.get(task.page) !== '生成中' && task.status === '失败')
      )
        map.set(task.page, task.status)
    }
    status(map)
    window.dispatchEvent(new Event('queue-update'))
  }
  function update(patch: Partial<Settings>) {
    const next = { ...s, ...patch }
    settings(next)
    const { opus, seed, ...persist } = next
    localStorage.setItem('nai-settings', JSON.stringify(persist))
  }
  const all = jobs.current
  const waiting = all.filter((j) => j.status === '等待')
  const active = all.find((j) => j.status === '生成中')
  const quoted = f && buildJob(p, f, s, true)
  const selected = batch.filter((j) => checked.has(j))
  const cost = selected.reduce(
    (a, j) => a + estimatedCost(j, !!account?.opus, account?.subscribed),
    0,
  )
  const blocked = freeOnly && selected.some((j) => freeIssue(j, account))
  const runJobs = all.slice(first.current).filter((j) => j.status !== '取消')
  const errors = runJobs.filter((j) => j.status === '失败')
  const done = runJobs.filter((j) => j.status === '完成').length
  const progress = done + errors.length
  useEffect(() => {
    if (!active) return
    clock(Date.now())
    const t = setInterval(() => clock(Date.now()), 1000)
    return () => clearInterval(t)
  }, [active])
  function setup() {
    navigation.go(0)

    report('')
    open('settings')
  }
  function prepare(mode: 'manual' | 'empty' | 'select') {
    report('')
    const list =
      mode === 'manual' && f
        ? Array.from({ length: count }, () => buildJob(p, f, s, true))
        : pages.flatMap((page) =>
            targets(page)
              .filter(
                (panel) =>
                  mode !== 'empty' ||
                  (!panel.image &&
                    !all.some(
                      (j) =>
                        j.page === page.id &&
                        j.id === panel.id &&
                        (j.status === '生成中' || j.status === '等待'),
                    )),
              )
              .map((panel) => buildJob(page, panel, s)),
          )
    setKind(mode)
    plan(list)
    check(new Set(mode === 'select' ? [] : list))
    open('plan')
  }
  useEffect(() => {
    function request(e: Event) {
      const { page, id, mode } = (e as CustomEvent).detail
      if (mode === 'settings') {
        setup()
        return
      }
      if (mode === 'jobs') {
        open('jobs')
        return
      }
      const q = pages.find((t) => t.id === page)
      if (!q) return
      const list = targets(q)
        .filter((t) => !id || t.id === id)
        .map((t) => buildJob(q, t, s, !!id))
      if (!list.length) return
      report('')
      setKind(id ? 'manual' : 'page')
      plan(list)
      check(new Set(list))
      open('plan')
    }
    window.addEventListener('generate-plan', request)
    return () => window.removeEventListener('generate-plan', request)
  })
  const elapsed = useRef({ count: 0, ms: 0 })
  async function send(job: Job) {
    const initial = project.view()
    const before = initial.active?.snapshot.book.pages.find((t) => t.id === job.page)
    if (
      initial.active?.session !== session ||
      !before ||
      !target(withDraft(before, initial.draft), job.id) ||
      initial.incoming
    )
      throw Error('画格已移除或工程待合并，未提交')
    if (job.freeOnly || job.auto || job.lane || job.cost === 0) {
      const data = job.lane
        ? await invoke<Subscription>('subscription', {
            gateway: job.lane === 'official' ? null : gateway.trim(),
            key: '',
          })
        : await refreshAccount()
      if (!data) throw Error('额度查询失败，未提交')
      const issue = freeIssue(job, data)
      if (issue) throw Error(issue + '，未提交')
    }
    const spec = job.spec
    const ref = spec.reference ? await reference(session, spec.reference, spec.model) : undefined
    const image = await invoke<string>('generate', {
      session,
      gateway: (job.lane ?? route) === 'official' ? null : gateway.trim(),
      key: job.lane ? '' : keys[route],
      payload: payload(
        spec,
        ref,
        job.guide ? { image: guideImage(job), strength: job.guide.guide! } : undefined,
      ),
    })
    const state = project.view()
    const base = state.active?.snapshot.book.pages.find((t) => t.id === job.page)
    const panel = base && target(withDraft(base, state.draft), job.id)
    if (!panel || state.active?.session !== session || state.incoming || state.opening)
      throw Error('画格有变更，原图已存 assets/' + image)
    project.receive(job.page, job.id, { image, generation: spec })
    return image
  }
  async function start() {
    if (
      !selected.length ||
      selected.some(validate) ||
      project.view().opening ||
      project.view().incoming
    )
      return
    if ((!keys[route].trim() && !saved) || (route === 'gateway' && !gateway.trim())) {
      setup()
      report('请先配置当前渠道，再提交生成')
      return
    }
    if (extra && !running && selected.length > parallel) {
      try {
        if (
          !gateway.trim() ||
          !(await invoke<boolean>('credential', {
            action: 'check',
            key: '',
            gateway: other === 'official' ? null : gateway.trim(),
          }))
        )
          throw Error('请先在另一渠道保存凭据')
        const account = await invoke<Subscription>('subscription', {
          gateway: other === 'official' ? null : gateway.trim(),
          key: '',
        })
        if (!account.opus || !account.remaining || Number(account.remaining) < 1)
          throw Error('另一渠道免费额度不足或不明')
      } catch (e) {
        report(String(e))
        return
      }
    }
    if (blocked) return
    await dispatch(
      selected.map((j) => ({ ...j, cost: estimatedCost(j, !!account?.opus, account?.subscribed) })),
      false,
    )
  }
  async function dispatch(list: Job[], automatic: boolean) {
    if (taking.current) return
    taking.current = true
    const accepted: Job[] = []
    try {
      for (const j of list) {
        if (
          j.agent &&
          !(await invoke<boolean>('claim', {
            session,
            id: j.agent,
            cancel: false,
          }))
        )
          continue
        accepted.push({
          ...j,
          auto: automatic,
          freeOnly: automatic || freeOnly,
        })
      }
    } catch (e) {
      report(String(e))
    } finally {
      taking.current = false
    }
    if (!accepted.length) return
    notify((old) => old.filter((t) => !accepted.some((j) => j.agent === t.id)))
    if (extra && !running && !automatic) {
      accepted.forEach((job, i) => {
        if (
          !job.cost &&
          !job.guide &&
          !job.spec.reference &&
          !job.agent &&
          i % (parallel + secondary) >= parallel
        )
          job.lane = other
      })
    }
    if (!running) {
      first.current = all.length
      elapsed.current = { count: 0, ms: 0 }
    }
    dismiss(false)
    all.push(...accepted)
    if (!automatic) open('')
    emit()
    if (running) return
    running = true
    emit()
    try {
      const worker = (lane?: string) =>
        run(
          all,
          async (job) => {
            const start = performance.now()
            const result = await send(job)
            elapsed.current.count++
            elapsed.current.ms += performance.now() - start
            return result
          },
          emit,
          lane,
        )
      const lanes: (string | undefined)[] = Array.from(
        { length: automatic ? 1 : parallel },
        () => undefined,
      )
      if (accepted.some((j) => j.lane))
        lanes.push(...Array.from({ length: secondary }, () => other))
      do {
        await Promise.all(lanes.map((lane) => worker(lane)))
      } while (all.some((j) => j.status === '等待'))
    } finally {
      running = false
      void refreshAccount()
      emit()
      void project.save()
    }
  }
  function agentJobs(items: Ticket[]) {
    return items.flatMap((t) => {
      const page = pages.find((q) => q.id === t.page)
      const panel = page && targets(page).find((f) => f.id === t.panel)
      if (!page || !panel) return []
      const j = buildJob(page, panel, s)
      j.agent = t.id
      j.label = 'Agent · ' + j.label
      return [j]
    })
  }
  timerState.current.read = async () => {
    if (taking.current || project.view().opening || project.view().incoming) return
    const data = await invoke<Ticket[]>('requests', { session })
    if (project.view().active?.session !== session) return
    notify((prev) =>
      prev.length === data.length && prev.every((t, i) => t.id === data[i].id) ? prev : data,
    )
    if (
      !auto ||
      !(account?.subscribed ?? s.opus) ||
      (!keys[route] && !saved) ||
      project.view().draft.length ||
      dialog
    )
      return
    const free = agentJobs(
      data.filter((t) => t.revision === project.view().active?.snapshot.revision),
    ).filter((j) => !validate(j) && !freeIssue(j, account))
    if (free.length) await dispatch(free, true)
  }
  useEffect(() => {
    const timer = setInterval(() => {
      void timerState.current.read().catch(() => {})
    }, 1300)
    return () => clearInterval(timer)
  }, [])
  function changeRef(
    name: string | undefined,
    mode: 'off' | 'inherit' | 'panel' | 'page' | 'clear',
    current = p,
  ) {
    if (!f) return
    function change(t: Panel) {
      if (t.id !== f!.id || mode === 'clear') return t
      return {
        ...t,
        reference: mode === 'panel' ? name : undefined,
        no_reference: mode === 'off' || undefined,
      }
    }
    project.layout({
      ...current,
      reference: mode === 'page' ? name : mode === 'clear' ? undefined : current.reference,
      full: current.full && change(current.full),
      panels: current.panels.map(change),
    })
  }
  async function upload(file?: File) {
    if (!file || !f) return
    try {
      const bitmap = await createImageBitmap(file)
      bitmap.close()
      const name = await invoke<string>('store_image', await file.arrayBuffer(), {
        headers: { 'x-session': String(session) },
      })
      const state = project.view()
      const page = state.active?.snapshot.book.pages.find((t) => t.id === p.id)
      if (!page || session !== state.active?.session) return
      const next = withDraft(page, state.draft)
      changeRef(name, 'panel', next)
    } catch (e) {
      report(String(e))
    }
  }
  const dirty = waiting.filter(
    (j) =>
      j.page === p.id &&
      j.id === f?.id &&
      quoted &&
      (quoted.spec.prompt !== j.spec.prompt ||
        quoted.spec.negative !== j.spec.negative ||
        JSON.stringify(quoted.spec.anchors) !== JSON.stringify(j.spec.anchors)),
  )
  useEffect(() => {
    if (!dialog) return
    function escape(e: KeyboardEvent) {
      if (e.key === 'Escape') open('')
    }
    window.addEventListener('keydown', escape)
    return () => window.removeEventListener('keydown', escape)
  }, [dialog])
  const remaining = account?.remaining
  const pct = remaining == null ? 0 : Math.min(100, (100 * remaining) / (account?.capacity || 100))
  const color =
    remaining == null
      ? '#9198a4'
      : !account?.opus || pct <= 10
        ? '#d64b44'
        : pct <= 25
          ? '#da8916'
          : '#0b9b70'
  const label =
    remaining == null
      ? quotaError
        ? '!'
        : syncing
          ? '…'
          : '—'
      : remaining > 0 && remaining < 1
        ? '<1'
        : String(Math.round(remaining))
  return (
    <div className="generator">
      {rail &&
        createPortal(
          <div className="quotaRing" style={{ '--quota': color } as React.CSSProperties}>
            <button
              className="quotaFace"
              aria-label={
                'Opus 免费额度 ' + (remaining == null ? '未知' : remaining.toFixed(1) + '%')
              }
              aria-describedby="quota-info"
              aria-busy={syncing}
              onClick={() => {
                if (syncing) return
                if (!saved && !keys[route]) setup()
                else void refreshAccount()
              }}
            >
              <svg viewBox="0 0 36 36" aria-hidden="true">
                <circle
                  cx="18"
                  cy="18"
                  r="16"
                  fill="none"
                  stroke="currentColor"
                  strokeOpacity=".15"
                  strokeWidth="3"
                />
                <circle
                  cx="18"
                  cy="18"
                  r="16"
                  fill="none"
                  stroke="var(--quota)"
                  strokeWidth="3"
                  strokeLinecap="round"
                  pathLength="100"
                  strokeDasharray={pct + ' 100'}
                  transform="rotate(-90 18 18)"
                />
              </svg>
              <span>{label}</span>
            </button>
            <div id="quota-info" role="tooltip">
              <div>
                <strong>Opus 免费额度</strong>
                <RefreshCw className={syncing ? 'spinning' : ''} />
              </div>
              <div>
                <strong className="percent">
                  {remaining == null ? '未同步' : remaining.toFixed(1) + '%'}
                </strong>
                <span>
                  {account?.opus
                    ? '约 ' + Math.round((remaining ?? 0) * 17.3) + ' 张'
                    : account
                      ? '不可用'
                      : '—'}
                </span>
              </div>
              <div>
                <span>{account?.wallet ? '成员钱包' : 'Anlas'}</span>
                <strong>{account?.balance?.toLocaleString() ?? '—'}</strong>
              </div>
              <div className="syncNote">
                {syncing
                  ? '同步中…'
                  : quotaError ||
                    (!saved && !keys[route]
                      ? '点击配置渠道'
                      : lastSync
                        ? '上次同步 ' + lastSync + ' · 点击刷新'
                        : '点击刷新')}
              </div>
            </div>
          </div>,
          rail,
        )}
      {hud &&
        !!runJobs.length &&
        (!dismissed || active) &&
        createPortal(
          <div
            role="status"
            className={'runHud ' + (active ? 'running' : errors.length ? 'failed' : 'finished')}
          >
            <button onClick={() => open('jobs')}>
              {active ? (
                <LoaderCircle className="spinning" />
              ) : errors.length ? (
                <CircleAlert />
              ) : (
                <CircleCheck />
              )}
              <span>
                <b>
                  {active
                    ? '生成中 · ' + active.label
                    : errors.length
                      ? '生成结束 · ' + errors.length + ' 张失败'
                      : '生成完成 · ' + done + ' 张'}
                </b>
                <small>
                  {active
                    ? '已完成 ' +
                      done +
                      ' / ' +
                      runJobs.length +
                      ' · 当前 ' +
                      Math.max(0, Math.floor((now - (active.started ?? now)) / 1000)) +
                      ' 秒' +
                      (errors.length ? ' · 失败 ' + errors.length : '') +
                      (elapsed.current.count
                        ? ' · 剩余约 ' +
                          Math.ceil(
                            ((waiting.length + 1) * elapsed.current.ms) /
                              elapsed.current.count /
                              1000,
                          ) +
                          ' 秒'
                        : '')
                    : errors.length
                      ? errors.at(-1)?.error
                      : '查看任务记录'}
                </small>
              </span>
            </button>
            {!active && (
              <button title="关闭生成提示" onClick={() => dismiss(true)}>
                <X />
              </button>
            )}
            {active && <progress max={runJobs.length} value={progress} />}
          </div>,
          hud,
        )}

      <div className="line">
        <button onClick={setup}>
          <SlidersHorizontal />
          {route === 'official' ? '官方' : gatewayName || '网关'} ·{' '}
          {modelNames[p.artist?.params?.model ?? s.model]}
        </button>
        <div className="grow" />
        <button title="查看任务" onClick={() => open('jobs')}>
          <ListChecks />
          队列 {waiting.length + all.filter((t) => t.status === '生成中').length}
          {errors.length ? ' · 失败 ' + errors.length : ''}
        </button>
      </div>
      {inbox.length > 0 && (
        <div className="line">
          <button
            className="active"
            onClick={() => {
              const tasks = agentJobs(inbox)
              setKind('agent')
              plan(tasks)
              check(new Set(tasks))
              open('plan')
            }}
          >
            Agent 待确认 · {inbox.length}
          </button>
          <button
            onClick={async () => {
              for (const t of inbox) await invoke('claim', { session, id: t.id, cancel: true })
              notify([])
            }}
          >
            取消请求
          </button>
        </div>
      )}
      {quotaError && <small className="error">{quotaError}</small>}
      {dirty.length > 0 && (
        <button
          onClick={() => {
            for (const j of dirty) {
              const t = quoted!.spec
              Object.assign(j.spec, {
                prompt: t.prompt,
                negative: t.negative,
                local_prompt: t.local_prompt,
                anchors: t.anchors,
                local_negative: t.local_negative,
              })
            }
            emit()
          }}
        >
          同步改词到 {dirty.length} 个待生成任务
        </button>
      )}
      {f && quoted && (
        <>
          <details className="reference">
            <summary>精准参考{quoted.spec.reference ? ' · 已设置' : ''}与原图信息</summary>
            <div className="line">
              <input
                hidden
                type="file"
                accept="image/png,image/jpeg,image/webp"
                ref={input}
                onChange={(e) => {
                  void upload(e.target.files?.[0])
                  e.target.value = ''
                }}
              />
              {quoted.spec.reference && (
                <div className="refThumb">
                  <Illustration
                    mini
                    key={quoted.spec.reference}
                    name={quoted.spec.reference}
                    session={session}
                  />
                </div>
              )}
              <button onClick={() => input.current?.click()} title="选择一张角色参考图">
                <ImagePlus />
                {f.reference
                  ? '本格参考'
                  : quoted.spec.reference
                    ? '继承本页'
                    : f.no_reference
                      ? '已关闭'
                      : '精准参考'}
              </button>
              <button title="从看图器选取参考图" onClick={showMedia}>
                <FolderOpen />
              </button>
              {(p.reference || f.reference || f.no_reference) && (
                <select
                  aria-label="参考图范围"
                  value=""
                  onChange={(e) =>
                    changeRef(f.reference, e.target.value as 'page' | 'off' | 'inherit' | 'clear')
                  }
                >
                  <option value="" disabled>
                    范围
                  </option>
                  {f.reference && <option value="page">本页共用</option>}
                  {p.reference && <option value="inherit">恢复继承</option>}
                  <option value="off">本格关闭</option>
                  {p.reference && <option value="clear">移除页级参考</option>}
                </select>
              )}
              <div className="grow" />
              {take && (
                <button
                  title="在资源管理器中定位原图"
                  onClick={() =>
                    invoke('reveal', { session, name: take.image }).catch((e) => report(String(e)))
                  }
                >
                  <FolderOpen />
                  原图
                </button>
              )}
              {take?.generation && (
                <button onClick={() => open('record')}>
                  <History />
                  生成记录
                </button>
              )}
              <small>
                {quoted.spec.width}×{quoted.spec.height}
              </small>
            </div>
          </details>
          <div className="line">
            <select aria-label="张数" value={count} onChange={(e) => amount(+e.target.value)}>
              {[1, 2, 3, 4].map((n) => (
                <option value={n} key={n}>
                  {n} 张
                </option>
              ))}
            </select>
            <button className="save grow" onClick={() => prepare('manual')}>
              <Play />
              {p.whole ? '生成整页' : f.image ? '重抽本格' : '生成本格'} ·{' '}
              {syncing && !account
                ? '同步额度中'
                : !account
                  ? '额度未确认'
                  : !freeIssue(quoted, account)
                    ? 'Opus 免费'
                    : freeOnly
                      ? '不符合免费条件'
                      : '估 ' +
                        count * estimatedCost(quoted, account.opus, account.subscribed) +
                        ' Anlas'}
            </button>
          </div>
        </>
      )}
      <div className="line batchButtons">
        <button className="grow" onClick={() => prepare('empty')}>
          <Layers />
          整话补缺
        </button>
        <button className="grow" onClick={() => prepare('select')}>
          <ListFilter />
          选页 / 选格重画
        </button>
      </div>
      {error && !dialog && <small className="error">{error}</small>}
      {dialog &&
        createPortal(
          <div className="veil genVeil9">
            <article
              className={
                'queueDialog window9 ' +
                dialog +
                '9 ' +
                (dialog === 'plan' && (kind === 'page' || kind === 'manual') ? 'single9' : '')
              }
            >
              {dialog !== 'settings' && (
                <FloatBar name={dialog + (dialog === 'plan' ? kind : '')}>
                  {dialog === 'jobs' ? <ListOrdered /> : <Layers3 />}
                  <b>
                    {
                      {
                        settings: '生成设置',
                        plan: planNames[kind],
                        jobs: '生成队列',
                        record: '候选生成记录',
                      }[dialog]
                    }
                  </b>
                  <div className="grow" />
                  <button title="关闭" onClick={() => open('')}>
                    <X />
                  </button>
                </FloatBar>
              )}
              {dialog === 'settings' && (
                <>
                  <div className="settingsBody9">
                    <SystemSide
                      nav={navigation}
                      gen
                      close={() => open('')}
                      clear={() => report('')}
                    />
                    <div className="settingsContent9">
                      <SystemHeading entry={channels[gatewayTab]} />
                      <fieldset disabled={running || savingKey} hidden={gatewayTab !== 0}>
                        <h4>生图渠道</h4>
                        <div className="line">
                          {(['gateway', 'official'] as const).map((k) => (
                            <button
                              key={k}
                              className={k === route ? 'active' : ''}
                              onClick={() => {
                                if (k === route) return
                                resetAccount()
                                enableExtra(false)
                                concurrency(1)
                                channel(k)
                                localStorage.setItem('route', k)
                              }}
                            >
                              {k === 'gateway' ? '自定义网关' : 'NovelAI 官方'}
                            </button>
                          ))}
                        </div>
                        {route === 'gateway' && (
                          <>
                            <label>
                              已存渠道
                              <select
                                value={gateways.find((t) => t.address === gateway)?.address ?? ''}
                                onChange={(e) => {
                                  const v = e.target.value
                                  switchGateway(
                                    v,
                                    gateways.find((t) => t.address === v)?.name ?? '',
                                  )
                                }}
                              >
                                <option value="">新渠道</option>
                                {gateways.map((t) => (
                                  <option key={t.address} value={t.address}>
                                    {t.name}
                                  </option>
                                ))}
                              </select>
                            </label>
                            <label>
                              名称
                              <input
                                placeholder="渠道名称"
                                value={gatewayName}
                                onChange={(e) => rename(e.target.value)}
                              />
                            </label>
                            <label>
                              网关根地址
                              <input
                                placeholder="https://…"
                                value={gateway}
                                onChange={(e) => switchGateway(e.target.value, gatewayName)}
                              />
                            </label>
                            <div className="credentialActions">
                              <button
                                onClick={() => {
                                  persistGateways(gateways)
                                  switchGateway('', '')
                                }}
                              >
                                ＋ 添加渠道
                              </button>
                              <button disabled={!validGateway(gateway)} onClick={saveGateway}>
                                保存渠道
                              </button>
                              <button
                                disabled={!gateways.some((t) => t.address === gateway)}
                                title="仅从列表移除，保留本机凭据"
                                onClick={() => {
                                  const list = gateways.filter((t) => t.address !== gateway)
                                  persistGateways(list)
                                  switchGateway(list[0]?.address ?? '', list[0]?.name ?? '')
                                }}
                              >
                                移出列表
                              </button>
                            </div>
                          </>
                        )}
                        <label>
                          <span>
                            API Key
                            <small>{saved ? '已在本机保存' : '仅本次会话'}</small>
                          </span>
                          <input
                            type="password"
                            autoComplete="off"
                            key={route + gateway + saved}
                            placeholder={saved ? '留空使用本机凭据' : '当前渠道 Key'}
                            defaultValue={keys[route]}
                            onChange={(e) => {
                              keys[route] = e.target.value
                              resetAccount()
                            }}
                          />
                        </label>
                        <div className="credentialActions">
                          {' '}
                          <button onClick={() => storeCredential('save')}>保存至本机</button>
                          {saved && (
                            <button onClick={() => storeCredential('forget')}>忘记凭据</button>
                          )}
                          <button onClick={refreshAccount}>刷新额度</button>
                        </div>
                        {quotaError && <small className="error">{quotaError}</small>}
                        {account && (
                          <span className="balance9">
                            {account.wallet ? '成员钱包' : '账户'} {account.balance ?? '未知'} Anlas
                            · Opus {account.remaining?.toFixed(1) ?? '未知'}%
                          </span>
                        )}
                      </fieldset>
                      <fieldset hidden={gatewayTab !== 2} disabled={running}>
                        <h4>额度与并发</h4>{' '}
                        <div className="line">
                          <input
                            type="checkbox"
                            aria-label="仅使用免费额度"
                            checked={freeOnly}
                            onChange={(e) => {
                              restrict(e.target.checked)
                              localStorage.setItem('free-only', e.target.checked ? 'yes' : 'no')
                            }}
                          />
                          仅使用 Opus 免费额度
                        </div>
                        <details>
                          <summary>并发与第二渠道</summary>
                          <label>
                            当前渠道并发
                            <select value={parallel} onChange={(e) => concurrency(+e.target.value)}>
                              {[1, 2, 3, 4].map((n) => (
                                <option key={n}>{n}</option>
                              ))}
                            </select>
                          </label>
                          <label>
                            <input
                              type="checkbox"
                              checked={extra}
                              onChange={(e) => enableExtra(e.target.checked)}
                            />
                            手动批量任务同时使用
                            {other === 'official' ? '官方' : '网关'} · 仅预计免费部分
                          </label>
                          {extra && (
                            <label>
                              第二渠道并发
                              <select value={secondary} onChange={(e) => second(+e.target.value)}>
                                {[1, 2, 3, 4].map((n) => (
                                  <option key={n}>{n}</option>
                                ))}
                              </select>
                            </label>
                          )}
                        </details>
                        <div className="line">
                          <input
                            type="checkbox"
                            aria-label="自动执行免费 Agent 任务"
                            checked={auto}
                            disabled={!account?.opus}
                            onChange={(e) => {
                              enableAuto(e.target.checked)
                              localStorage.setItem(
                                preference,
                                e.target.checked && saved ? 'yes' : 'no',
                              )
                            }}
                          />
                          {saved ? '此工程在此渠道' : '本次打开期间'}
                          自动执行已核实的免费 Agent 任务
                        </div>
                      </fieldset>
                      <div hidden={gatewayTab !== 1} className="params">
                        <h4>未绑定画师串时的默认参数</h4>
                        <label>
                          模型
                          <ModelSelect model={s.model} change={(model) => update({ model })} />
                        </label>
                        <ModelSync />
                        <label>
                          采样器
                          <select
                            disabled={s.model === medium}
                            value={s.model === medium ? 'k_euler_ancestral' : s.sampler}
                            onChange={(e) => update({ sampler: e.target.value })}
                          >
                            {[
                              'k_euler_ancestral',
                              'k_euler',
                              'k_dpmpp_2m',
                              'k_dpmpp_2s_ancestral',
                            ].map((k) => (
                              <option key={k}>{k}</option>
                            ))}
                          </select>
                        </label>
                        <label>
                          步数
                          <input
                            type="number"
                            min={1}
                            max={50}
                            disabled={s.model === medium}
                            value={s.model === medium ? 14 : s.steps}
                            onChange={(e) => update({ steps: +e.target.value })}
                          />
                        </label>
                        <label>
                          CFG
                          <input
                            type="number"
                            step=".1"
                            min={1}
                            max={10}
                            value={s.scale}
                            onChange={(e) => update({ scale: +e.target.value })}
                          />
                        </label>
                        <label>
                          Seed
                          <input
                            placeholder="随机"
                            value={s.seed}
                            onChange={(e) => update({ seed: e.target.value })}
                          />
                        </label>
                        <Slider
                          label="精准参考强度"
                          min={0}
                          max={5}
                          step={0.05}
                          value={s.strength}
                          change={(strength) => update({ strength })}
                        />
                      </div>

                      {error && <p className="error">{error}</p>}
                    </div>
                  </div>
                </>
              )}
              <Suspense fallback={null}>
                {dialog === 'plan' && (
                  <BatchView
                    pages={pages}
                    session={session}
                    batch={batch}
                    checked={checked}
                    check={check}
                    current={p.id}
                    kind={kind}
                    freeOnly={freeOnly}
                    account={account}
                    cost={cost}
                    blocked={blocked}
                    start={start}
                    error={error}
                    guideImage={guideImage}
                    syncing={syncing}
                    refresh={refreshAccount}
                    channel={route === 'official' ? 'NovelAI 官方' : gatewayName || '自定义网关'}
                    extra={extra && !running}
                  />
                )}
                {dialog === 'jobs' && (
                  <QueueView
                    all={all}
                    pages={pages}
                    session={session}
                    emit={emit}
                    jump={(page, id) => {
                      open('')
                      locate(page, id)
                    }}
                  />
                )}
              </Suspense>
              {dialog === 'record' && take?.generation && f && (
                <>
                  <pre>{JSON.stringify(take.generation, null, 2)}</pre>
                  <button
                    onClick={() => {
                      const g = take.generation!
                      project.layout({
                        ...p,
                        full:
                          p.full === f
                            ? {
                                ...f,
                                prompt: g.local_prompt,
                                negative: g.local_negative,
                              }
                            : p.full,
                        panels: p.panels.map((t) =>
                          t === f
                            ? {
                                ...t,
                                prompt: g.local_prompt,
                                negative: g.local_negative,
                                anchors: g.anchors,
                              }
                            : t,
                        ),
                      })
                      open('')
                    }}
                  >
                    恢复本格词与锚点
                  </button>
                </>
              )}
            </article>
          </div>,
          document.body,
        )}
    </div>
  )
}
