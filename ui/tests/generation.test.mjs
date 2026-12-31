import { test } from 'node:test'
import assert from 'node:assert/strict'
import { run, buildJob, payload, attach, defaults, validate } from '../src/generation.ts'
import { art, adopt, withDraft } from '../src/model.ts'
const role = { name: 'A', prompt: 'red scarf', negative: 'hat' }
const f = {
  id: 'A',
  prompt: 'train',
  negative: 'blur',
  rect: [0, 0, 1, 1],
  anchors: [
    { id: 'a', center: [0.3, 0.4], enabled: true, role },
    { id: 'b', center: [0.7, 0.4], enabled: false, role },
  ],
}
const page = {
  id: 'p',
  title: '雪',
  width: 832,
  height: 1216,
  panels: [f],
  scene: 'winter',
}
test('逐格参数、角色坐标、精准参考与费用分离', () => {
  const base = buildJob(page, f, { ...defaults, opus: true, seed: '42' })
  assert.equal(base.cost, 0)
  assert.equal(base.spec.seed, 42)
  assert.equal(validate(base), '')
  assert.ok(validate(buildJob(page, f, { ...defaults, seed: '-2' })))
  const paid = buildJob(page, { ...f, reference: 'ref.png' }, { ...defaults, opus: true })
  assert.equal(paid.cost, 5)
  assert.throws(() => payload(paid.spec))
  const { parameters: p } = payload(paid.spec, {
    data: 'example',
    key: 'test',
  })
  assert.deepEqual(p.director_reference_images_cached, [
    { cache_secret_key: 'test', data: 'example' },
  ])
  assert.equal(p.v4_prompt.caption.base_caption, 'winter, train')
  assert.deepEqual(p.v4_negative_prompt.caption.char_captions, [
    { char_caption: 'hat', centers: [{ x: 0.3, y: 0.4 }] },
  ])
  assert.ok(buildJob(page, f, defaults).cost > 0)
})
test('单并发、手动优先、超时不重试、取消后跳过', async () => {
  const jobs = [1, 2, 3, 4].map((n) => ({
    ...buildJob(page, f, defaults),
    label: n,
  }))
  jobs[3].status = '取消'
  const order = []
  await run(
    jobs,
    async (j) => {
      order.push(j.label)
      if (j.label === 1) jobs.push({ ...buildJob(page, f, defaults, true), label: 5 })
      if (j.label === 2) throw Error('超时')
      return 'ok.png'
    },
    () => {},
  )
  assert.deepEqual(order, [1, 5, 2, 3])
  assert.equal(jobs[1].status, '失败')
  assert.equal(jobs[2].status, '完成')
})
test('空格首图采用、后续进候选、换稿不改草稿、每张保留 Seed', () => {
  const spec = buildJob(page, f, { ...defaults, seed: '42' }).spec
  const edit = (value) => ({ page: page.id, id: f.id, field: 'art', value })
  const first = withDraft(page, [edit(attach(f, '1.png', spec))])
  const second = withDraft(first, [edit(attach(first.panels[0], '2.png', { ...spec, seed: 7 }))])
  const a = art(second.panels[0])
  assert.equal(a.selected.image, '1.png')
  const next = withDraft(second, [edit(adopt(a, 0))]).panels[0]
  assert.equal(next.generation.seed, 7)
  assert.equal(next.candidates[0].generation.seed, 42)
  assert.equal(next.prompt, 'train')
})

test('整页请求合并分镜，将锚点转到纸面，构图引导仅在指定时发送', () => {
  const full = { ...f, id: 'sheet', prompt: 'comic', anchors: [] }
  const panel = { ...f, rect: [0.5, 0, 0.5, 0.5] }
  const p = { ...page, whole: true, full, panels: [panel], guide: 0.68 }
  const j = buildJob(p, full, defaults)
  const body = payload(j.spec, undefined, { image: 'guide', strength: 0.68 })
  assert.equal(body.action, 'img2img')
  assert.equal(body.parameters.image, 'guide')
  assert.deepEqual(body.parameters.v4_prompt.caption.char_captions[0].centers, [
    { x: 0.65, y: 0.2 },
  ])
  assert.match(body.input, /train/)
  assert.equal(payload(j.spec).action, 'generate')
  const next = withDraft(p, [
    {
      field: 'art',
      id: full.id,
      page: p.id,
      value: attach(full, 'sheet.png', j.spec),
    },
  ])
  assert.equal(next.full.image, 'sheet.png')
  assert.deepEqual(next.panels, p.panels)
})
test('本页精准参考可覆盖或关闭，估价与请求同步', () => {
  const p = { ...page, reference: 'page.png' }
  for (const [overrides, expected] of [
    [{}, 'page.png'],
    [{ reference: 'local.png' }, 'local.png'],
    [{ no_reference: true }, null],
  ]) {
    const job = buildJob(p, { ...f, ...overrides }, { ...defaults, opus: true })
    assert.equal(job.spec.reference, expected)
    assert.equal(job.cost, expected ? 5 : 0)
  }
})
test('双渠道并发只领取本渠道任务，超时不重试', async () => {
  const jobs = Array.from({ length: 12 }, (_, i) => ({
    id: i,
    status: '等待',
    lane: i % 2 ? 'gateway' : undefined,
  }))
  const calls = []
  const worker = (lane) =>
    run(
      jobs,
      async (j) => {
        assert.equal(j.lane, lane)
        calls.push(j.id)
        await new Promise((r) => setTimeout(r, 2))
        if (j.id === 5) throw Error('timeout')
        return 'ok'
      },
      () => {},
      lane,
    )
  await Promise.all([worker(), worker(), worker('gateway')])
  assert.equal(calls.length, 12)
  assert.equal(new Set(calls).size, 12)
  assert.equal(jobs.filter((j) => j.status === '完成').length, 11)
  assert.equal(jobs[5].status, '失败')
})
test('免费模式只接受实时额度有效的普通 V5 请求', async () => {
  const { freeIssue, estimatedCost } = await import('../src/generation.ts')
  const j = buildJob(page, f, { ...defaults, seed: '22' })
  const quota = { opus: true, remaining: 50 }
  assert.equal(estimatedCost(j, true), 0)
  assert.ok(j.cost > 0)
  assert.equal(freeIssue(j, quota), '')
  for (const state of [
    undefined,
    { opus: false, remaining: 50 },
    { opus: true, remaining: 0 },
    { opus: true, remaining: null },
  ])
    assert.ok(freeIssue(j, state))
  for (const change of [
    { reference: 'test.png' },
    { steps: 29 },
    { width: 2048 },
    { model: 'unknown' },
  ])
    assert.ok(freeIssue({ ...j, spec: { ...j.spec, ...change } }, quota))
  assert.ok(freeIssue({ ...j, guide: page }, quota))
})

test('整话逐页读取画师串，随机与固定种子互不影响', () => {
  const s = { ...defaults, seed: '35', opus: true }
  const params = {
    model: 'nai-diffusion-5-curated',
    steps: 34,
    scale: 4.5,
    sampler: 'k_euler',
    seed: 0,
    strength: 0.4,
  }
  const j = buildJob({ ...page, artist: { ...role, params } }, f, s)
  for (const key in params) assert.equal(j.spec[key], params[key])
  assert.ok(j.cost > 0)
  assert.equal(buildJob(page, f, s).spec.seed, 35)
  assert.equal(buildJob(page, f, s).cost, 0)
})

test('V4.5 的参考强度、锚点、订阅与 V5 限额独立', async () => {
  const { freeIssue, estimatedCost } = await import('../src/generation.ts')
  const old = { ...defaults, model: 'nai-diffusion-4-5-full', strength: 4 }
  const job = buildJob(page, f, old)
  const quota = { subscribed: true, opus: false, remaining: 0 }
  assert.equal(freeIssue(job, quota), '')
  assert.equal(estimatedCost(job, false, true), 0)
  assert.ok(freeIssue(buildJob(page, f, defaults), quota))
  assert.equal(job.spec.strength, 1)
  assert.ok(
    validate(
      buildJob(page, { ...f, reference: 'test.png' }, { ...old, model: 'nai-diffusion-4-full' }),
    ),
  )
  assert.ok(validate(buildJob(page, { ...f, anchors: Array(7).fill(f.anchors[0]) }, old)))
  assert.equal(payload(job.spec).parameters.v4_prompt.caption.char_captions[0].centers[0].y, 0.5)
})
test('画师串 CFG Rescale、质量预设、Variety+ 与 Medium 固定参数', () => {
  const params = {
    model: 'nai-diffusion-5-full',
    sampler: 'k_dpmpp_2s_ancestral',
    quality: true,
    steps: 23,
    scale: 6.5,
    seed: 10,
    strength: 0.6,
    cfg_rescale: 0.25,
    variety: true,
  }
  const make = () => buildJob({ ...page, artist: { ...role, params } }, f, defaults)
  const a = payload(make().spec)
  assert.equal(a.parameters.cfg_rescale, 0.25)
  assert.equal(a.parameters.skip_cfg_above_sigma, 58)
  assert.match(a.input, /masterpiece/)
  params.model = 'nai-diffusion-5-full-medium'
  const b = payload(make().spec)
  assert.equal(b.parameters.steps, 14)
  assert.equal(b.parameters.sampler, 'k_euler_ancestral')
  assert.equal(b.parameters.cfg_rescale, 0)
  assert.equal(params.steps, 23)
})
