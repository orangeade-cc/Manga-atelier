import { combined } from './prompts.ts'
import { DEFAULT_NAI_BILLING, estimateNaiBilling } from './naiBilling.mjs'
import { selectPreciseReferenceBucket } from './buckets.mjs'
import { art, type Generation, type Page, type Panel, type Art } from './model.ts'

export const high = 'nai-diffusion-5-full'
export const medium = 'nai-diffusion-5-full-medium'
export const modelNames: Record<string, string> = {
  [high]: 'V5 High',
  [medium]: 'V5 Medium',
  'nai-diffusion-5-curated': 'V5 Curated',
  'nai-diffusion-4-5-full': 'V4.5 Full',
  'nai-diffusion-4-5-curated': 'V4.5 Curated',
  'nai-diffusion-4-full': 'V4 Full',
  'nai-diffusion-4-curated-preview': 'V4 Curated',
}
export const defaults = {
  model: high,
  steps: 28,
  scale: 5,
  sampler: 'k_euler_ancestral',
  seed: '',
  strength: 0.6,
  opus: false,
}
export type Settings = typeof defaults
export type Job = {
  page: string
  id: string
  label: string
  spec: Generation
  guide?: Page
  agent?: number
  auto?: boolean
  manual: boolean
  cost: number
  lane?: string
  started?: number
  freeOnly?: boolean
  status: '等待' | '生成中' | '完成' | '失败' | '取消'
  error?: string
  image?: string
}
const billing = {
  billing: DEFAULT_NAI_BILLING,
  costCoefficientArea: 2.951823174884865e-6,
  costCoefficientSteps: 5.753298233447344e-7,
  freeMaxArea: 1048576,
  freeMaxSteps: 28,
  usageLimitedModels: [high, medium, 'nai-diffusion-5-curated'],
}
export function buildJob(p: Page, f: Panel, s: Settings, manual = false): Job {
  const params = p.artist?.params
  if (params) s = { ...s, ...params, seed: String(params.seed ?? ''), opus: s.opus }
  if (s.model === medium) s = { ...s, sampler: 'k_euler_ancestral', steps: 14 }
  const isFull = p.full?.id === f.id
  let { prompt, negative } = combined(p, f)
  let anchors = f.anchors ?? []
  if (isFull) {
    const shots = p.panels.map((t, i) => {
      const [x, y, w, h] = t.rect
      const loc =
        (y + h / 2 < 0.37 ? 'top' : y + h / 2 > 0.63 ? 'bottom' : 'middle') +
        ' ' +
        (x + w / 2 < 0.37 ? 'left' : x + w / 2 > 0.63 ? 'right' : 'center')
      return 'panel ' + (i + 1) + ' (' + loc + '): ' + t.prompt
    })
    prompt = [prompt, 'comic page', p.panels.length + ' panels', ...shots]
      .filter(Boolean)
      .join(', ')
    negative = [negative, ...new Set(p.panels.map((t) => t.negative).filter(Boolean))]
      .filter(Boolean)
      .join(', ')
    anchors = p.panels.flatMap((t) => {
      const [x, y, w, h] = t.rect
      const actors = (t.anchors ?? []).filter((a) => a.enabled)
      if (!actors.length && t.prompt)
        return [
          {
            id: t.id,
            enabled: true,
            center: [x + w / 2, y + h / 2] as [number, number],
            role: { name: '场景', prompt: t.prompt, negative: t.negative },
          },
        ]
      return actors.map((a, i) => ({
        ...a,
        id: t.id + '/' + a.id,
        center: [x + a.center[0] * w, y + a.center[1] * h] as [number, number],
        role: {
          ...a.role,
          prompt: [i === 0 ? t.prompt : '', a.role.prompt].filter(Boolean).join(', '),
        },
      }))
    })
  }
  const { width, height } = selectPreciseReferenceBucket(p.width * f.rect[2], p.height * f.rect[3])
  const seed = s.seed.trim() === '' ? crypto.getRandomValues(new Uint32Array(1))[0] : Number(s.seed)
  const reference = f.no_reference ? null : (f.reference ?? p.reference ?? null)
  if (s.model === medium) {
    negative =
      'lowres, artistic error, film grain, scan artifacts, worst quality, bad quality, jpeg artifacts, very displeasing, chromatic aberration, dithering, halftone, screentone, multiple views, logo, too many watermarks, negative space, blank page'
    anchors = anchors.map((a) => ({ ...a, role: { ...a.role, negative: '' } }))
  }
  const spec = {
    model: s.model,
    width,
    height,
    steps: s.steps,
    scale: s.scale,
    sampler: s.sampler,
    cfg_rescale: s.model === medium ? 0 : params?.cfg_rescale,
    quality: params?.quality,
    variety: params?.variety,
    seed,
    prompt,
    negative,
    local_prompt: f.prompt,
    local_negative: f.negative,
    anchors,
    reference,
    strength: s.model.startsWith('nai-diffusion-4-') ? Math.min(1, s.strength) : s.strength,
  }
  const cost = estimateNaiBilling(
    { width, height, steps: s.steps, referenceCount: reference ? 1 : 0 },
    s.model,
    billing,
    s.opus,
  ).cost
  return {
    page: p.id,
    id: f.id,
    guide: isFull && p.guide ? p : undefined,
    label: (p.title || p.id) + (isFull ? ' · AI 整页' : ' · 格 ' + (p.panels.indexOf(f) + 1)),
    manual,
    cost,
    spec,
    status: '等待',
  }
}
export function estimatedCost(job: Job, opus: boolean, subscribed = opus) {
  const { width, height, steps, model, reference } = job.spec
  return estimateNaiBilling(
    { width, height, steps, referenceCount: reference ? 1 : 0 },
    model,
    billing,
    billing.usageLimitedModels.includes(model) ? opus : subscribed,
  ).cost
}
export function freeIssue(
  job: Job,
  quota?: { opus: boolean; subscribed?: boolean; remaining: number | null },
) {
  if (!Object.hasOwn(modelNames, job.spec.model)) return '模型计费未知'
  const limited = billing.usageLimitedModels.includes(job.spec.model)
  if (!quota || (limited && quota.remaining == null)) return '未能确认免费额度'
  if (limited ? !quota.opus || Number(quota.remaining) <= 0 : !(quota.subscribed ?? quota.opus))
    return '没有可用的 Opus 额度'
  if (job.guide) return '引导图计费未确认'
  if (job.spec.reference) return '精准参考需要点数'
  if (job.spec.steps > billing.freeMaxSteps) return '步数超过 28'
  if (job.spec.width * job.spec.height > billing.freeMaxArea) return '尺寸超出免费范围'
  return estimatedCost(job, true) !== 0 ? '预计消耗点数' : ''
}
export function validate(j: Job) {
  const s = j.spec
  if (!Object.hasOwn(modelNames, s.model)) return '未适配的模型'
  const max = s.model.startsWith('nai-diffusion-4-') ? 6 : 24
  if (s.anchors.filter((t) => t.enabled).length > max) return '角色和场景超过 ' + max + ' 个'
  if (s.reference && ['nai-diffusion-4-full', 'nai-diffusion-4-curated-preview'].includes(s.model))
    return 'V4 不支持精准参考'
  if (!s.prompt.trim()) return '画面描述为空'
  if (!Number.isInteger(s.seed) || s.seed < 0 || s.seed > 4294967295)
    return 'Seed 应为 0 至 4294967295 的整数'
  if (!Number.isInteger(s.steps) || s.steps < 1 || s.steps > 50 || !(s.scale >= 1 && s.scale <= 10))
    return '检查步数与 CFG'
  return ''
}
export function payload(
  s: Generation,
  ref?: { data: string; key: string },
  guide?: { image: string; strength: number },
) {
  const roles = s.anchors.filter((a) => a.enabled)
  const captions = (neg: boolean) => ({
    base_caption: neg ? s.negative : s.prompt,
    char_captions: roles.map(({ center: [x, y], role }) => ({
      char_caption: neg ? role.negative : role.prompt,
      centers: s.model.startsWith('nai-diffusion-4-')
        ? [
            {
              x: (Math.min(4, Math.max(0, Math.floor(x * 5))) + 0.5) / 5,
              y: (Math.min(4, Math.max(0, Math.floor(y * 5))) + 0.5) / 5,
            },
          ]
        : [{ x, y }],
    })),
  })
  if (s.reference && !ref) throw Error('精准参考未加载')
  return {
    input: s.prompt,
    model: s.model,
    action: guide ? 'img2img' : 'generate',
    parameters: {
      ...(guide
        ? {
            image: guide.image,
            strength: guide.strength,
            noise: 0,
            extra_noise_seed: Math.max(0, s.seed - 1),
          }
        : {}),
      params_version: 4,
      width: s.width,
      height: s.height,
      scale: s.scale,
      seed: s.seed,
      steps: s.steps,
      sampler: s.sampler,
      n_samples: 1,
      noise_schedule: 'karras',
      cfg_rescale: s.cfg_rescale ?? 0,
      ucPresetId: s.model === medium ? 'heavy' : 'none',
      qualityPresetId: s.quality ? 'standard' : 'none',
      sm: false,
      sm_dyn: false,
      dynamic_thresholding: false,
      controlnet_strength: 1,
      legacy: false,
      add_original_image: true,
      uncond_scale: 1,
      skip_cfg_above_sigma: s.variety ? 58 : null,
      deliberate_euler_ancestral_bug: false,
      prefer_brownian: true,
      negative_prompt: s.negative,
      v4_prompt: { caption: captions(false), use_coords: roles.length > 0, use_order: true },
      v4_negative_prompt: { caption: captions(true), legacy_uc: false },
      ...(ref
        ? {
            director_reference_images_cached: [{ cache_secret_key: ref.key, data: ref.data }],
            director_reference_descriptions: [
              { caption: { base_caption: 'character', char_captions: [] }, legacy_uc: false },
            ],
            director_reference_information_extracted: [1],
            director_reference_strength_values: [s.strength],
            director_reference_secondary_strength_values: [0],
          }
        : {}),
    },
  }
}
export function attach(panel: Panel, image: string, generation: Generation): Art {
  const old = art(panel)
  const take = { image, generation }
  return old.selected
    ? { selected: old.selected, candidates: [take, ...old.candidates] }
    : { selected: take, candidates: [] }
}
export function pending(jobs: Job[], lane?: string) {
  const ready = (j: Job) => j.lane === lane && j.status === '等待'
  return jobs.find((j) => j.manual && ready(j)) ?? jobs.find(ready)
}
export async function run(
  jobs: Job[],
  send: (job: Job) => Promise<string>,
  emit: () => void,
  lane?: string,
) {
  for (let job = pending(jobs, lane); job; job = pending(jobs, lane)) {
    job.status = '生成中'
    job.started = Date.now()
    emit()
    try {
      job.image = await send(job)
      job.status = '完成'
    } catch (error) {
      job.error = String(error)
      job.status = '失败'
    }
    emit()
  }
}

export type PlanKind = 'manual' | 'empty' | 'select' | 'agent' | 'page'
export const planNames = {
  manual: '生成确认',
  empty: '整话补缺',
  select: '选页重画',
  agent: 'Agent 任务',
  page: '重画确认',
}
